//! Watching side of terminal mirroring (#87): one thread follows the peer table
//! and runs a `MirrorClient` per noriba process found there; clients fill a
//! `RemoteInbox` that the UI thread drains. Nothing here blocks the UI thread:
//! every push is a short lock plus a `wake()`.
//!
//! Per connected peer two threads run: the client thread reads frames, and a
//! writer thread sends heartbeats and `Wants`. Every thread polls the stop
//! flags, so a host shutdown, `stop()` or a vanished record ends them within
//! one turn (a read blocked on the socket is woken by shutting the socket down).

use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::discovery::DiscoveredPeer;
use noriba_messaging::mirror::{
    FrameReader, FrameWriter, HostOs, InputAction, InputOutcome, MIRROR_VERSION, MirrorFrame,
    TerminalState, TerminalUuid, WaitKinds, WireCursor, apply_screen, derive_direction_keys,
    supports_input,
};
use noriba_messaging::net::{
    DEFAULT_CONNECT_TIMEOUT, DeadlineStream, HandshakeKind, client_handshake_kind,
};
use noriba_messaging::peers::PeerTable;
use noriba_pty::WakeFn;
use noriba_terminal::Row;

use super::host::candidate_addrs;
use super::mirror_outbox::{Conn, Outbox, QueuedInput};
use super::mirror_publish::{MIRROR_HEARTBEAT, MIRROR_STALE, hello_frame};

/// Waits before the next attempt at an endpoint that could not be reached.
pub const BACKOFF: [Duration; 4] = [
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(20),
    Duration::from_secs(60),
];
/// Waits before the next attempt at a peer that rejected the mirror handshake
/// (it predates mirroring, or holds another passcode).
pub const OLD_PEER_BACKOFF: Duration = Duration::from_secs(60);
/// A session that had reached `Hello` reconnects after this short pause.
const RECONNECT_DELAY: Duration = Duration::from_secs(1);
/// How often the watcher re-reads the peer table when nothing changed.
const WATCH_TURN: Duration = Duration::from_millis(500);
/// Connect excluded: the handshake must finish within this.
const HANDSHAKE_BUDGET: Duration = Duration::from_secs(3);
/// The peer's `Hello` must arrive this soon after ours.
const HELLO_WAIT: Duration = Duration::from_secs(5);
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
/// Upper bound of one writer turn, so stop flags and `Wants` are noticed.
const WRITER_TURN: Duration = Duration::from_millis(100);
/// Mirror clients running at the same time.
const MAX_CLIENTS: usize = 16;
/// Screens kept per peer; a frame for a further terminal is ignored.
const MAX_SCREENS_PER_PEER: usize = 64;
/// Terminals taken from one peer's list.
const MAX_TERMINALS_PER_PEER: usize = 256;
/// Events held for the UI thread; beyond it the oldest is dropped.
const MAX_INBOX_EVENTS: usize = 1024;
/// Peers the UI may name in `set_wants`.
const MAX_WANT_PEERS: usize = 256;
/// Longest host name taken from a peer's `Hello`.
const MAX_HOST_CHARS: usize = 64;
/// Longest app version taken from a peer's `Hello`.
const MAX_VERSION_CHARS: usize = 32;

/// A peer noriba process, known by the instance id in its `Hello`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PeerKey {
    pub instance: [u8; 16],
}

#[derive(Clone, Debug)]
pub enum InboxEvent {
    Hello {
        peer: PeerKey,
        host: String,
        os: HostOs,
        app_version: String,
    },
    Terminals {
        peer: PeerKey,
        all: Vec<TerminalState>,
        /// OSC 7501 kinds of the waits in `all` (empty for a plain `Terminals` frame).
        kinds: WaitKinds,
    },
    Gone {
        peer: PeerKey,
        terminal: TerminalUuid,
    },
    /// The connection broke (or never came back): the peer may only be unreachable.
    PeerLost {
        peer: PeerKey,
    },
    /// The peer's records left the table (mDNS Goodbye or TTL): it is gone.
    PeerGone {
        peer: PeerKey,
    },
    PeerStale {
        peer: PeerKey,
        stale: bool,
    },
    /// The peer's answer to the `Input` with this `seq`.
    InputResult {
        peer: PeerKey,
        seq: u64,
        outcome: InputOutcome,
    },
    /// The connection ended while these inputs had not gone out.
    InputDropped {
        peer: PeerKey,
        seqs: Vec<u64>,
    },
}

/// One terminal's whole screen after a frame was applied.
#[derive(Clone, Debug)]
pub struct ScreenUpdate {
    pub rows: Vec<Row>,
    pub cols: u16,
    pub lines: u16,
    pub cursor: WireCursor,
    pub generation: u64,
}

/// What the watcher hands the UI thread. `screens` keeps only the newest
/// update of each terminal; a `Terminals` event replaces an older undrained
/// one of the same peer (it is the whole list).
#[derive(Default, Debug)]
pub struct RemoteInbox {
    pub events: Vec<InboxEvent>,
    pub screens: HashMap<(PeerKey, TerminalUuid), ScreenUpdate>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// State every client shares with the watcher and the UI-facing methods.
struct Shared {
    inbox: Arc<Mutex<RemoteInbox>>,
    /// What the UI wants per peer; a connection (and a reconnection) sends it.
    desired: Mutex<HashMap<PeerKey, Vec<TerminalUuid>>>,
    /// When each connected peer last sent any frame, `Heartbeat` included
    /// (no wake: the UI reads it on its own once a second while it matters).
    last_heard: Mutex<HashMap<PeerKey, Instant>>,
    /// `Input` queues, one per live connection.
    outbox: Outbox,
    wake: WakeFn,
}

impl Shared {
    fn push(&self, event: InboxEvent) {
        {
            let mut inbox = lock(&self.inbox);
            if let InboxEvent::Terminals { peer, .. } = &event {
                inbox
                    .events
                    .retain(|e| !matches!(e, InboxEvent::Terminals { peer: p, .. } if p == peer));
            }
            if inbox.events.len() >= MAX_INBOX_EVENTS {
                inbox.events.remove(0);
            }
            inbox.events.push(event);
        }
        (self.wake)();
    }

    fn put_screen(&self, peer: &PeerKey, terminal: TerminalUuid, update: ScreenUpdate) {
        lock(&self.inbox)
            .screens
            .insert((peer.clone(), terminal), update);
        (self.wake)();
    }

    fn heard(&self, peer: &PeerKey) {
        lock(&self.last_heard).insert(peer.clone(), Instant::now());
    }

    fn drop_screens(&self, peer: &PeerKey, only: Option<TerminalUuid>) {
        lock(&self.inbox)
            .screens
            .retain(|(p, t), _| !(p == peer && only.is_none_or(|o| o == *t)));
    }
}

/// The ways a watcher thread learns it must end.
#[derive(Clone)]
struct Flags {
    shutdown: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    close: Arc<AtomicBool>,
}

impl Flags {
    fn raised(&self) -> bool {
        self.shutdown.load(Ordering::Relaxed)
            || self.stop.load(Ordering::Relaxed)
            || self.close.load(Ordering::Relaxed)
    }
}

/// How one client run ended; the watcher turns it into the next attempt time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClientEnd {
    /// No address answered, or the handshake timed out.
    Unreachable,
    /// The peer refused the mirror handshake or speaks another version.
    Rejected,
    /// The peer is this very host.
    SelfPeer,
    /// A session that ended; `hello` tells whether it had got going.
    Ended { hello: bool },
}

/// How long to wait before trying an endpoint again after `end`;
/// `failures` counts the consecutive failed runs including this one.
fn retry_delay(end: ClientEnd, failures: usize) -> Duration {
    match end {
        ClientEnd::Rejected => OLD_PEER_BACKOFF,
        ClientEnd::Ended { hello: true } => RECONNECT_DELAY,
        _ => BACKOFF[failures.saturating_sub(1).min(BACKOFF.len() - 1)],
    }
}

struct ClientCtx {
    shared: Arc<Shared>,
    key: MasterKey,
    own_instance: [u8; 16],
    hostname: String,
    addrs: Vec<SocketAddr>,
    flags: Flags,
    /// The peer that said `Hello` on this run, for the endpoint's bookkeeping.
    seen: Arc<Mutex<Option<PeerKey>>>,
}

enum ReadFail {
    Timeout,
    Closed,
    Invalid,
}

fn read_frame(reader: &mut FrameReader, stream: &mut TcpStream) -> Result<MirrorFrame, ReadFail> {
    match reader.read(stream) {
        Ok(bytes) => MirrorFrame::decode(&bytes).map_err(|_| ReadFail::Invalid),
        Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {
            Err(ReadFail::Timeout)
        }
        Err(_) => Err(ReadFail::Closed),
    }
}

fn connect_any(addrs: &[SocketAddr], flags: &Flags) -> Option<TcpStream> {
    addrs.iter().find_map(|addr| {
        if flags.raised() {
            return None;
        }
        TcpStream::connect_timeout(addr, DEFAULT_CONNECT_TIMEOUT).ok()
    })
}

fn is_timeout(e: &(dyn std::error::Error + 'static)) -> bool {
    e.downcast_ref::<std::io::Error>()
        .is_some_and(|e| matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock))
}

/// A peer's host name is shown to the user: no control characters, capped.
pub(crate) fn clean_host(host: &str) -> String {
    host.chars()
        .filter(|c| !c.is_control())
        .take(MAX_HOST_CHARS)
        .collect()
}

/// The peer's app version is shown and compared: no control characters, capped.
fn clean_version(v: &str) -> String {
    v.chars()
        .filter(|c| !c.is_control())
        .take(MAX_VERSION_CHARS)
        .collect()
}

/// Cursor inside the screen, so a hostile value cannot index outside it.
fn clamp_cursor(mut cursor: WireCursor, cols: u16, lines: u16) -> WireCursor {
    cursor.col = cursor.col.min(cols.saturating_sub(1));
    cursor.row = cursor.row.min(lines.saturating_sub(1));
    cursor
}

fn run_client(ctx: ClientCtx) -> ClientEnd {
    let Some(stream) = connect_any(&ctx.addrs, &ctx.flags) else {
        return ClientEnd::Unreachable;
    };
    let mut deadline = DeadlineStream::new(stream, Instant::now() + HANDSHAKE_BUDGET);
    let session = match client_handshake_kind(&mut deadline, &ctx.key, HandshakeKind::Mirror) {
        Ok(s) => s,
        Err(e) if is_timeout(&*e) => return ClientEnd::Unreachable,
        Err(_) => return ClientEnd::Rejected,
    };
    let stream = deadline.into_inner();
    let setup = (|| -> std::io::Result<_> {
        stream.set_nodelay(true).ok();
        stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
        stream.set_read_timeout(Some(HELLO_WAIT))?;
        Ok((stream.try_clone()?, stream.try_clone()?))
    })();
    let Ok((mut write_stream, ctl)) = setup else {
        return ClientEnd::Unreachable;
    };
    let mut read_stream = stream;
    let keys = derive_direction_keys(&session);
    let mut writer = FrameWriter::new(&keys.c2s);
    let mut reader = FrameReader::new(&keys.s2c);

    let hello = hello_frame(ctx.own_instance, ctx.hostname.clone());
    if writer.write(&mut write_stream, &hello.encode()).is_err() {
        return ClientEnd::Unreachable;
    }
    let (peer, host, os, app_version) = match read_frame(&mut reader, &mut read_stream) {
        Ok(MirrorFrame::Hello {
            v,
            instance,
            host,
            os,
            app_version,
        }) if v == MIRROR_VERSION => (
            PeerKey { instance },
            clean_host(&host),
            os,
            clean_version(&app_version),
        ),
        Err(ReadFail::Timeout | ReadFail::Closed) => return ClientEnd::Unreachable,
        Ok(_) | Err(ReadFail::Invalid) => return ClientEnd::Rejected,
    };
    if peer.instance == ctx.own_instance {
        return ClientEnd::SelfPeer;
    }
    if read_stream.set_read_timeout(Some(MIRROR_STALE)).is_err() {
        return ClientEnd::Unreachable;
    }
    *lock(&ctx.seen) = Some(peer.clone());
    ctx.shared.heard(&peer);
    // Registered before the UI hears `Hello`, so an input sent on seeing it is queued.
    let conn = ctx.shared.outbox.open(&peer, supports_input(&app_version));
    ctx.shared.push(InboxEvent::Hello {
        peer: peer.clone(),
        host,
        os,
        app_version,
    });

    let ended = Arc::new(AtomicBool::new(false));
    let writer_thread = match ctl.try_clone().map(|ctl| {
        let shared = ctx.shared.clone();
        let peer = peer.clone();
        let flags = ctx.flags.clone();
        let ended = ended.clone();
        let conn = conn.clone();
        thread::Builder::new()
            .name("noriba-mirror-client-tx".into())
            .spawn(move || {
                let tx = TxCtx {
                    shared: &shared,
                    peer: &peer,
                    conn: &conn,
                    flags: &flags,
                    ended: &ended,
                };
                write_loop(write_stream, writer, ctl, &tx)
            })
    }) {
        Ok(Ok(handle)) => handle,
        _ => {
            let _ = ctl.shutdown(Shutdown::Both);
            end_session(&ctx.shared, peer, &conn);
            return ClientEnd::Ended { hello: true };
        }
    };

    read_loop(&mut reader, &mut read_stream, &ctx, &peer);

    ended.store(true, Ordering::Release);
    let _ = ctl.shutdown(Shutdown::Both);
    conn.shut();
    let _ = writer_thread.join();
    end_session(&ctx.shared, peer, &conn);
    ClientEnd::Ended { hello: true }
}

/// A session that had said `Hello` ended: its screens and receipt time go,
/// and the UI hears `PeerLost` (Stale until the record leaves or comes back).
/// Inputs that never went out are dropped with the connection and reported.
fn end_session(shared: &Shared, peer: PeerKey, conn: &Arc<Conn>) {
    shared.drop_screens(&peer, None);
    lock(&shared.last_heard).remove(&peer);
    let seqs = shared.outbox.close(&peer, conn);
    if !seqs.is_empty() {
        shared.push(InboxEvent::InputDropped {
            peer: peer.clone(),
            seqs,
        });
    }
    shared.push(InboxEvent::PeerLost { peer });
}

/// A peer's whole terminal list (with the kinds of its OSC 7501 waits): the
/// ids it names become the screens this side accepts, the rest are dropped.
fn apply_terminal_list(
    ctx: &ClientCtx,
    peer: &PeerKey,
    mut all: Vec<TerminalState>,
    mut kinds: WaitKinds,
    known: &mut HashSet<TerminalUuid>,
    current: &mut HashMap<TerminalUuid, Vec<Row>>,
) {
    all.truncate(MAX_TERMINALS_PER_PEER);
    kinds.truncate(MAX_TERMINALS_PER_PEER);
    *known = all.iter().map(|t| t.id).collect();
    current.retain(|id, _| known.contains(id));
    ctx.shared.push(InboxEvent::Terminals {
        peer: peer.clone(),
        all,
        kinds,
    });
}

/// Follows the peer's frames until anything fails, the peer goes silent for
/// `MIRROR_STALE` or a stop flag is raised.
///
/// A `Screen` is applied only for a terminal the peer listed (`Terminals`,
/// minus `Gone`), so a passcode holder cannot make this side build grids for
/// made-up ids.
fn read_loop(reader: &mut FrameReader, stream: &mut TcpStream, ctx: &ClientCtx, peer: &PeerKey) {
    let mut current: HashMap<TerminalUuid, Vec<Row>> = HashMap::new();
    let mut known: HashSet<TerminalUuid> = HashSet::new();
    while !ctx.flags.raised() {
        let frame = match read_frame(reader, stream) {
            Ok(f) => f,
            Err(ReadFail::Timeout) => {
                ctx.shared.push(InboxEvent::PeerStale {
                    peer: peer.clone(),
                    stale: true,
                });
                return;
            }
            Err(_) => return,
        };
        ctx.shared.heard(peer);
        match frame {
            MirrorFrame::Terminals { all } => {
                apply_terminal_list(ctx, peer, all, Vec::new(), &mut known, &mut current);
            }
            MirrorFrame::TerminalsV2 { all, kinds } => {
                apply_terminal_list(ctx, peer, all, kinds, &mut known, &mut current);
            }
            MirrorFrame::Gone { terminal } => {
                known.remove(&terminal);
                current.remove(&terminal);
                ctx.shared.drop_screens(peer, Some(terminal));
                ctx.shared.push(InboxEvent::Gone {
                    peer: peer.clone(),
                    terminal,
                });
            }
            MirrorFrame::Screen {
                terminal,
                generation,
                cols,
                lines,
                full,
                rows,
                cursor,
            } => {
                if !known.contains(&terminal) {
                    continue;
                }
                if !current.contains_key(&terminal) && current.len() >= MAX_SCREENS_PER_PEER {
                    continue;
                }
                // An empty `rows` with `full == false` is a cursor-only update:
                // the rows stay as they are and the new cursor still goes out.
                let target = current.entry(terminal).or_default();
                if !apply_screen(target, cols, lines, full, &rows) {
                    if target.is_empty() {
                        current.remove(&terminal);
                    }
                    continue;
                }
                let update = ScreenUpdate {
                    rows: target.clone(),
                    cols,
                    lines,
                    cursor: clamp_cursor(cursor, cols, lines),
                    generation,
                };
                ctx.shared.put_screen(peer, terminal, update);
            }
            MirrorFrame::InputResult { seq, outcome } => {
                ctx.shared.push(InboxEvent::InputResult {
                    peer: peer.clone(),
                    seq,
                    outcome,
                });
            }
            MirrorFrame::Heartbeat
            | MirrorFrame::Hello { .. }
            | MirrorFrame::Wants { .. }
            | MirrorFrame::Input { .. } => {}
        }
    }
}

/// What the writer thread of one connection borrows.
struct TxCtx<'a> {
    shared: &'a Shared,
    peer: &'a PeerKey,
    conn: &'a Conn,
    flags: &'a Flags,
    ended: &'a AtomicBool,
}

/// Sends queued `Input` frames first (the thread sleeps on the connection's
/// queue, so one leaves at once), then a `Wants` when the UI's list for this
/// peer differs from the last one sent, else a `Heartbeat` when idle. Ends
/// the connection on any failure.
fn write_loop(mut stream: TcpStream, mut writer: FrameWriter, ctl: TcpStream, tx: &TxCtx) {
    let TxCtx {
        shared,
        peer,
        conn,
        flags,
        ended,
    } = *tx;
    let mut last_sent: Option<Vec<TerminalUuid>> = None;
    let mut last_write = Instant::now();
    while !ended.load(Ordering::Acquire) && !flags.raised() {
        if let Some(QueuedInput {
            seq,
            terminal,
            action,
        }) = conn.pop()
        {
            let frame = MirrorFrame::Input {
                seq,
                terminal,
                action,
            };
            if writer.write(&mut stream, &frame.encode()).is_err() {
                conn.mark_lost(seq);
                break;
            }
            last_write = Instant::now();
            continue;
        }
        let wanted = lock(&shared.desired).get(peer).cloned();
        let frame = match wanted {
            Some(list) if last_sent.as_ref() != Some(&list) => {
                let frame = MirrorFrame::Wants {
                    terminals: list.clone(),
                };
                last_sent = Some(list);
                Some(frame)
            }
            _ if last_write.elapsed() >= MIRROR_HEARTBEAT => Some(MirrorFrame::Heartbeat),
            _ => None,
        };
        if let Some(frame) = frame {
            if writer.write(&mut stream, &frame.encode()).is_err() {
                break;
            }
            last_write = Instant::now();
        }
        conn.wait(WRITER_TURN);
    }
    // Wakes the reader, whichever side ended first.
    let _ = ctl.shutdown(Shutdown::Both);
}

/// One endpoint is one noriba process: its records share a host name and a port,
/// and the addresses of all of them are candidates.
type EndpointKey = (String, u16);

fn endpoints(peers: &[DiscoveredPeer], local_host: &str) -> Vec<(EndpointKey, Vec<SocketAddr>)> {
    let mut out: Vec<(EndpointKey, Vec<SocketAddr>)> = Vec::new();
    for p in peers {
        let addrs = candidate_addrs(p, local_host);
        if addrs.is_empty() {
            continue;
        }
        let key = (p.host.to_ascii_lowercase(), p.port);
        match out.iter_mut().find(|(k, _)| *k == key) {
            Some((_, known)) => {
                for a in addrs {
                    if !known.contains(&a) {
                        known.push(a);
                    }
                }
            }
            None => out.push((key, addrs)),
        }
    }
    out
}

struct Running {
    handle: JoinHandle<ClientEnd>,
    close: Arc<AtomicBool>,
    seen: Arc<Mutex<Option<PeerKey>>>,
}

struct Endpoint {
    running: Option<Running>,
    failures: usize,
    next_try: Instant,
    is_self: bool,
    /// The instance that last said `Hello` here; told `PeerGone` when the
    /// endpoint's records leave the table.
    last_peer: Option<PeerKey>,
}

struct WatchCtx {
    peers: Arc<PeerTable>,
    key: MasterKey,
    own_instance: [u8; 16],
    hostname: String,
    shared: Arc<Shared>,
    shutdown: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    exited: Arc<AtomicBool>,
}

impl WatchCtx {
    fn stopping(&self) -> bool {
        self.shutdown.load(Ordering::Relaxed) || self.stop.load(Ordering::Relaxed)
    }

    fn spawn_client(&self, addrs: Vec<SocketAddr>) -> Option<Running> {
        let close = Arc::new(AtomicBool::new(false));
        let seen = Arc::new(Mutex::new(None));
        let ctx = ClientCtx {
            shared: self.shared.clone(),
            key: self.key.clone(),
            own_instance: self.own_instance,
            hostname: self.hostname.clone(),
            addrs,
            flags: Flags {
                shutdown: self.shutdown.clone(),
                stop: self.stop.clone(),
                close: close.clone(),
            },
            seen: seen.clone(),
        };
        let handle = thread::Builder::new()
            .name("noriba-mirror-client".into())
            .spawn(move || run_client(ctx))
            .map_err(|e| tracing::warn!("mirror: cannot start a client: {e}"))
            .ok()?;
        Some(Running {
            handle,
            close,
            seen,
        })
    }

    fn reap(ep: &mut Endpoint) {
        if !ep.running.as_ref().is_some_and(|r| r.handle.is_finished()) {
            return;
        }
        let Some(run) = ep.running.take() else {
            return;
        };
        let end = run.handle.join().unwrap_or(ClientEnd::Unreachable);
        if let Some(peer) = lock(&run.seen).take() {
            ep.last_peer = Some(peer);
        }
        match end {
            ClientEnd::SelfPeer => ep.is_self = true,
            ClientEnd::Ended { hello: true } => ep.failures = 0,
            _ => ep.failures += 1,
        }
        ep.next_try = Instant::now() + retry_delay(end, ep.failures);
    }

    fn run(self) {
        let mut table: HashMap<EndpointKey, Endpoint> = HashMap::new();
        while !self.stopping() {
            let seen = self.peers.generation();
            let found = endpoints(&self.peers.snapshot(), &self.hostname);
            for ep in table.values_mut() {
                Self::reap(ep);
            }
            // An endpoint that left the table: close its client; once it ended,
            // forget the endpoint and tell the UI its peer is gone (not just lost).
            table.retain(|key, ep| {
                if found.iter().any(|(k, _)| k == key) {
                    return true;
                }
                if let Some(run) = &ep.running {
                    run.close.store(true, Ordering::Relaxed);
                    return true;
                }
                if let Some(peer) = ep.last_peer.take() {
                    self.shared.push(InboxEvent::PeerGone { peer });
                }
                false
            });
            let now = Instant::now();
            for (key, addrs) in found {
                let running = table.values().filter(|e| e.running.is_some()).count();
                let ep = table.entry(key).or_insert_with(|| Endpoint {
                    running: None,
                    failures: 0,
                    next_try: now,
                    is_self: false,
                    last_peer: None,
                });
                if ep.running.is_some() || ep.is_self || now < ep.next_try || running >= MAX_CLIENTS
                {
                    continue;
                }
                match self.spawn_client(addrs) {
                    Some(run) => ep.running = Some(run),
                    None => {
                        ep.failures += 1;
                        ep.next_try = now + retry_delay(ClientEnd::Unreachable, ep.failures);
                    }
                }
            }
            self.peers.wait_past(seen, WATCH_TURN);
        }
        self.exited.store(true, Ordering::Release);
    }
}

/// Follows the peer table and mirrors every peer noriba process in it.
pub struct MirrorWatcher {
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    /// Set by the watch thread as it ends (a test seam).
    #[cfg(test)]
    exited: Arc<AtomicBool>,
}

impl MirrorWatcher {
    pub fn start(
        peers: Arc<PeerTable>,
        key: MasterKey,
        own_instance: [u8; 16],
        hostname: String,
        wake: WakeFn,
        shutdown: Arc<AtomicBool>,
    ) -> Self {
        let shared = Arc::new(Shared {
            inbox: Arc::new(Mutex::new(RemoteInbox::default())),
            desired: Mutex::new(HashMap::new()),
            last_heard: Mutex::new(HashMap::new()),
            outbox: Outbox::default(),
            wake,
        });
        let stop = Arc::new(AtomicBool::new(false));
        let exited = Arc::new(AtomicBool::new(false));
        let ctx = WatchCtx {
            peers,
            key,
            own_instance,
            hostname,
            shared: shared.clone(),
            shutdown,
            stop: stop.clone(),
            exited: exited.clone(),
        };
        if let Err(e) = thread::Builder::new()
            .name("noriba-mirror-watch".into())
            .spawn(move || ctx.run())
        {
            tracing::warn!("mirror: cannot start the watcher: {e}");
        }
        Self {
            shared,
            stop,
            #[cfg(test)]
            exited,
        }
    }

    pub fn inbox(&self) -> Arc<Mutex<RemoteInbox>> {
        self.shared.inbox.clone()
    }

    /// What the UI wants from `peer`; a `Wants` goes out only when the list changed,
    /// and again after a reconnect.
    pub fn set_wants(&self, peer: &PeerKey, terminals: Vec<TerminalUuid>) {
        let mut desired = lock(&self.shared.desired);
        if desired.len() >= MAX_WANT_PEERS && !desired.contains_key(peer) {
            tracing::warn!("mirror: Wants refused, {MAX_WANT_PEERS} peers already named");
            return;
        }
        desired.insert(peer.clone(), terminals);
    }

    /// The UI forgot `peer` (gone, expired or replaced by a new instance):
    /// drop what is kept for it, so the per-process instance keys of
    /// restarted peers never pile up against `MAX_WANT_PEERS`.
    pub fn forget_peer(&self, peer: &PeerKey) {
        lock(&self.shared.desired).remove(peer);
        lock(&self.shared.last_heard).remove(peer);
        self.shared.drop_screens(peer, None);
    }

    /// When `peer` last sent any frame on a live connection (heartbeats included).
    pub fn peer_last_heard(&self, peer: &PeerKey) -> Option<Instant> {
        lock(&self.shared.last_heard).get(peer).copied()
    }

    /// Queues a reply for `terminal` on `peer`'s live connection; the writer
    /// sends it at once. False (and nothing queued) when there is no live
    /// connection to `peer` or its `Hello` shows it predates remote input:
    /// the last gate before a peer that would drop the connection on an
    /// unknown frame.
    pub fn send_remote_input(
        &self,
        peer: &PeerKey,
        seq: u64,
        terminal: TerminalUuid,
        action: InputAction,
    ) -> bool {
        self.shared.outbox.send(
            peer,
            QueuedInput {
                seq,
                terminal,
                action,
            },
        )
    }

    /// While set, writers take no queued input (a test seam).
    #[doc(hidden)]
    pub fn test_hold_input_writers(&self, hold: bool) {
        self.shared.outbox.hold_writers(hold);
    }

    /// Peers with a `Wants` entry (a test seam).
    #[doc(hidden)]
    pub fn test_desired_len(&self) -> usize {
        lock(&self.shared.desired).len()
    }

    /// Raises the stop flag; the threads end on their own (nothing is joined).
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for MirrorWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr};

    fn peer(name: &str, host: &str, port: u16, ip: [u8; 4]) -> DiscoveredPeer {
        DiscoveredPeer {
            instance_name: name.into(),
            project_hash: "h".into(),
            terminal_id: "t".into(),
            role: "r".into(),
            host: host.into(),
            desc: None,
            port,
            addresses: vec![IpAddr::V4(Ipv4Addr::from(ip))],
        }
    }

    #[test]
    fn records_of_one_process_merge_into_one_endpoint() {
        let list = [
            peer("a", "Box", 4000, [192, 168, 0, 5]),
            peer("b", "box", 4000, [10, 0, 0, 9]),
            peer("c", "box", 4001, [10, 0, 0, 9]),
            peer("d", "other", 4000, [10, 0, 0, 9]),
        ];
        let eps = endpoints(&list, "me");
        assert_eq!(eps.len(), 3);
        assert_eq!(eps[0].1.len(), 2);
    }

    #[test]
    fn a_rejected_peer_waits_the_old_peer_backoff_and_failures_climb_the_steps() {
        assert_eq!(retry_delay(ClientEnd::Rejected, 1), OLD_PEER_BACKOFF);
        assert_eq!(retry_delay(ClientEnd::Unreachable, 1), BACKOFF[0]);
        assert_eq!(retry_delay(ClientEnd::Unreachable, 3), BACKOFF[2]);
        assert_eq!(retry_delay(ClientEnd::Unreachable, 40), BACKOFF[3]);
        assert_eq!(
            retry_delay(ClientEnd::Ended { hello: true }, 0),
            RECONNECT_DELAY
        );
    }

    #[test]
    fn dropping_the_watcher_stops_its_thread() {
        let watcher = MirrorWatcher::start(
            PeerTable::new(),
            MasterKey::derive("p", "c"),
            [1; 16],
            "h".into(),
            Arc::new(|| {}),
            Arc::new(AtomicBool::new(false)),
        );
        let exited = watcher.exited.clone();
        assert!(!exited.load(Ordering::Acquire));
        drop(watcher);
        let end = Instant::now() + Duration::from_secs(2);
        while !exited.load(Ordering::Acquire) {
            assert!(
                Instant::now() < end,
                "the watch thread outlived its watcher"
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn forgotten_peers_free_their_wants_entry_so_new_peers_always_get_one() {
        let watcher = MirrorWatcher::start(
            PeerTable::new(),
            MasterKey::derive("p", "c"),
            [1; 16],
            "h".into(),
            Arc::new(|| {}),
            Arc::new(AtomicBool::new(false)),
        );
        for n in 0..300u16 {
            let mut instance = [0u8; 16];
            instance[..2].copy_from_slice(&n.to_be_bytes());
            let peer = PeerKey { instance };
            watcher.set_wants(&peer, vec![[7; 16]]);
            assert_eq!(
                lock(&watcher.shared.desired).get(&peer),
                Some(&vec![[7; 16]]),
                "peer {n} got no Wants"
            );
            watcher.forget_peer(&peer);
            assert_eq!(watcher.test_desired_len(), 0);
        }
    }

    #[test]
    fn the_cursor_is_clamped_into_the_screen() {
        let c = WireCursor {
            col: 500,
            row: 900,
            visible: true,
            style: 0,
        };
        let c = clamp_cursor(c, 80, 24);
        assert_eq!((c.col, c.row), (79, 23));
    }

    #[test]
    fn a_newer_terminal_list_replaces_an_undrained_one_of_the_same_peer() {
        let shared = Shared {
            inbox: Arc::new(Mutex::new(RemoteInbox::default())),
            desired: Mutex::new(HashMap::new()),
            last_heard: Mutex::new(HashMap::new()),
            outbox: Outbox::default(),
            wake: Arc::new(|| {}),
        };
        let p = PeerKey { instance: [1; 16] };
        let q = PeerKey { instance: [2; 16] };
        for peer in [&p, &q, &p] {
            shared.push(InboxEvent::Terminals {
                peer: peer.clone(),
                all: Vec::new(),
                kinds: Vec::new(),
            });
        }
        assert_eq!(lock(&shared.inbox).events.len(), 2);
    }
}
