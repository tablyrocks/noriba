//! Watching side of terminal mirroring (#87): one thread follows the peer table
//! and runs a `MirrorClient` per noriba process found there; clients fill a
//! `RemoteInbox` that the UI thread drains. Nothing here blocks the UI thread:
//! every push is a short lock plus a `wake()`.
//!
//! Per connected peer two threads run: the client thread reads frames, and a
//! writer thread sends heartbeats and `Wants`. Every thread polls the stop
//! flags, so a host shutdown, `stop()` or a vanished record ends them within
//! one turn (a read blocked on the socket is woken by shutting the socket down).

use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::discovery::DiscoveredPeer;
use noriba_messaging::mirror::{
    FrameReader, HostOs, InputAction, InputOutcome, MirrorFrame, TerminalState, TerminalUuid,
    WaitKinds, WireCursor,
};
use noriba_messaging::net::DEFAULT_CONNECT_TIMEOUT;
use noriba_messaging::peers::PeerTable;
use noriba_pty::WakeFn;
use noriba_terminal::Row;

use super::guard::ProjectGuard;
use super::host::candidate_addrs;
use super::mirror_outbox::{Conn, Outbox, QueuedInput};

#[path = "mirror_watch_client.rs"]
mod mirror_watch_client;
#[cfg(test)]
use mirror_watch_client::next_frame;
use mirror_watch_client::run_client;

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
pub(crate) const MAX_TERMINALS_PER_PEER: usize = 256;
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
    guard: ProjectGuard,
    key: MasterKey,
    own_instance: [u8; 16],
    hostname: String,
    /// Our own host's listener port, announced in our `Hello`.
    listen_port: u16,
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

fn is_timeout_kind(kind: ErrorKind) -> bool {
    matches!(kind, ErrorKind::TimedOut | ErrorKind::WouldBlock)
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

fn report_peer_gone(shared: &Shared, peer: PeerKey) {
    shared.outbox.if_none(&peer, || {
        shared.push(InboxEvent::PeerGone { peer: peer.clone() })
    });
}

/// A session's read timed out: the UI marks the peer stale, but only while
/// this session's connection is still the peer's (#249 review). A replaced
/// session on a dead old path times out up to `MIRROR_STALE` after the peer
/// said `Hello` on its new endpoint, and the peer is live there.
fn report_stale(shared: &Shared, peer: &PeerKey, conn: &Arc<Conn>) {
    shared.outbox.if_current(peer, conn, || {
        shared.push(InboxEvent::PeerStale {
            peer: peer.clone(),
            stale: true,
        });
    });
}

/// A session that had said `Hello` ended: its screens and receipt time go,
/// and the UI hears `PeerLost` (Stale until the record leaves or comes back).
/// Inputs that never went out are dropped with the connection and reported.
///
/// #249: when the same peer process said `Hello` on another endpoint, that
/// connection's `open` replaced this one (the publisher then closes this
/// subscriber, or this endpoint is closed when it leaves the table), so this
/// session ends while the peer is live elsewhere. Then only this connection's
/// own inputs are ours: the screens, receipt time and link belong to the
/// newer session.
fn end_session(shared: &Shared, peer: PeerKey, conn: &Arc<Conn>) {
    let seqs = shared.outbox.close(&peer, conn, || {
        shared.drop_screens(&peer, None);
        lock(&shared.last_heard).remove(&peer);
        shared.push(InboxEvent::PeerLost { peer: peer.clone() });
    });
    if !seqs.is_empty() {
        shared.push(InboxEvent::InputDropped { peer, seqs });
    }
}

/// A peer's whole terminal list (with the kinds of its OSC 7501 waits): the
/// ids it names become the screens this side accepts, the rest are dropped.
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
    guard: ProjectGuard,
    key: MasterKey,
    own_instance: [u8; 16],
    hostname: String,
    listen_port: u16,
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
            guard: self.guard.clone(),
            key: self.key.clone(),
            own_instance: self.own_instance,
            hostname: self.hostname.clone(),
            listen_port: self.listen_port,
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
                    report_peer_gone(&self.shared, peer);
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

/// Who the watching host is, as it announces itself in its `Hello`.
pub struct OwnHost {
    pub instance: [u8; 16],
    pub hostname: String,
    /// The port its own messaging listener answers on.
    pub listen_port: u16,
}

impl MirrorWatcher {
    pub fn start(
        peers: Arc<PeerTable>,
        key: MasterKey,
        own: OwnHost,
        wake: WakeFn,
        shutdown: Arc<AtomicBool>,
        guard: ProjectGuard,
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
            guard,
            key,
            own_instance: own.instance,
            hostname: own.hostname,
            listen_port: own.listen_port,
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

    /// #155: queues a `Seen` for `peer`'s live connection; false (nothing queued)
    /// when there is none or its `Hello` shows it predates `Seen`.
    pub fn send_seen(&self, peer: &PeerKey, terminal: TerminalUuid, epoch: u64) -> bool {
        self.shared.outbox.send_seen(peer, terminal, epoch)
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
#[path = "mirror_watch_tests.rs"]
mod tests;
