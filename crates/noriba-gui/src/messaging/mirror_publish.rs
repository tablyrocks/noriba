//! Publishing side of terminal mirroring (#87): long-lived subscribers on the
//! messaging port that receive the terminal list and screen frames.
//!
//! Per subscriber two threads run: a reader (`noriba-mirror-pub-rx`) that takes
//! the peer's `Hello`, registers the subscriber and then follows its `Wants`,
//! and a writer (`noriba-mirror-pub-tx`) that turns queued `PublishCmd`s into
//! frames (screens as diffs against what that subscriber already got) and
//! sends a `Heartbeat` when idle. Nothing here blocks the UI thread: the
//! `MirrorPublishers` API only checks and `try_send`s.

use std::collections::{HashMap, HashSet};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use noriba_messaging::mirror::{
    FrameReader, FrameWriter, HostOs, MIRROR_VERSION, MirrorFrame, TerminalState, TerminalUuid,
    WireCursor, derive_direction_keys, diff_rows,
};
use noriba_terminal::Row;

/// Mirror subscribers served at the same time (message peers are counted apart).
pub const MAX_MIRROR_PEERS: usize = 8;
/// A writer with nothing to send says so this often.
pub const MIRROR_HEARTBEAT: Duration = Duration::from_secs(5);
/// A subscriber silent for this long is dropped.
pub const MIRROR_STALE: Duration = Duration::from_secs(15);
/// The peer's `Hello` must arrive this soon after ours.
const HELLO_WAIT: Duration = Duration::from_secs(5);
/// A write that cannot finish in this time drops the subscriber.
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
/// Queued commands per subscriber; beyond it a frame is dropped.
const QUEUE_DEPTH: usize = 64;
/// Upper bound of one writer turn, so `shutdown` and `closed` are noticed.
const WRITER_TURN: Duration = Duration::from_millis(200);

/// One terminal's screen at a moment, as the UI thread captured it.
#[derive(Debug, Clone)]
pub struct ScreenSnapshot {
    pub id: TerminalUuid,
    pub generation: u64,
    pub cols: u16,
    pub lines: u16,
    pub rows: Vec<Row>,
    pub cursor: WireCursor,
}

pub(crate) enum PublishCmd {
    Terminals(Vec<TerminalState>),
    Gone(TerminalUuid),
    Screen(Arc<ScreenSnapshot>),
    Close,
}

/// Counts one mirror subscriber; released when its last thread ends.
pub(crate) struct MirrorSlot(Arc<AtomicUsize>);

impl MirrorSlot {
    /// Takes a slot unless `max` are held; the check and the increment are one
    /// atomic step, so concurrent accepts cannot pass the cap.
    pub(crate) fn try_take(counter: &Arc<AtomicUsize>, max: usize) -> Option<Self> {
        counter
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < max).then_some(n + 1)
            })
            .ok()?;
        Some(Self(counter.clone()))
    }
}

impl Drop for MirrorSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// What both threads of a subscriber share. `signal_close` is idempotent.
struct Shared {
    closed: AtomicBool,
    ctl: TcpStream,
    tx: SyncSender<PublishCmd>,
    _slot: MirrorSlot,
}

impl Shared {
    /// Ends the connection: the other thread's blocked read / wait wakes at once.
    fn signal_close(&self) {
        self.closed.store(true, Ordering::Release);
        let _ = self.ctl.shutdown(Shutdown::Both);
        let _ = self.tx.try_send(PublishCmd::Close);
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }
}

type Wants = Arc<Mutex<HashSet<TerminalUuid>>>;

struct Subscriber {
    id: u64,
    instance: [u8; 16],
    shared: Arc<Shared>,
    wants: Arc<Mutex<HashSet<TerminalUuid>>>,
}

#[derive(Default)]
struct Registry {
    subs: Vec<Subscriber>,
    /// The latest terminal list, so a new subscriber starts from it.
    terminals: Option<Vec<TerminalState>>,
    /// Bumped whenever `terminals` changes.
    version: u64,
}

/// The subscribers of one `MessagingHost`.
#[derive(Default)]
pub(crate) struct MirrorPublishers {
    inner: Mutex<Registry>,
    next_id: AtomicU64,
    /// The newest screen published per terminal, replayed to a subscriber
    /// whose `Wants` adds that terminal.
    latest: Mutex<HashMap<TerminalUuid, Arc<ScreenSnapshot>>>,
    /// The joined terminals that opted to share their screen (`msg join`
    /// without `--no-screen`). Enforced here, not only by the caller: a screen
    /// of any other terminal is never wanted, cached or sent.
    sharing: Mutex<HashSet<TerminalUuid>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl MirrorPublishers {
    pub(crate) fn viewers(&self) -> usize {
        lock(&self.inner).subs.len()
    }

    /// Marks `id` as sharing its screen or not (join / leave / host rebuild).
    /// A terminal that stops sharing loses its cached screen at once.
    pub(crate) fn set_sharing(&self, id: TerminalUuid, share: bool) {
        if share {
            lock(&self.sharing).insert(id);
        } else {
            lock(&self.sharing).remove(&id);
            lock(&self.latest).remove(&id);
        }
    }

    fn is_sharing(&self, id: &TerminalUuid) -> bool {
        lock(&self.sharing).contains(id)
    }

    /// The sharing terminals any subscriber asked screens for.
    pub(crate) fn wants(&self) -> HashSet<TerminalUuid> {
        let mut all = HashSet::new();
        {
            let reg = lock(&self.inner);
            for s in &reg.subs {
                all.extend(lock(&s.wants).iter().copied());
            }
        }
        let sharing = lock(&self.sharing);
        all.retain(|id| sharing.contains(id));
        all
    }

    /// The queues of every subscriber, cloned so no send happens under the
    /// registry lock.
    fn targets(reg: &Registry) -> Vec<(SyncSender<PublishCmd>, Wants)> {
        reg.subs
            .iter()
            .map(|s| (s.shared.tx.clone(), s.wants.clone()))
            .collect()
    }

    pub(crate) fn publish_terminals(&self, all: Vec<TerminalState>) {
        let targets = {
            let mut reg = lock(&self.inner);
            reg.terminals = Some(all.clone());
            reg.version += 1;
            Self::targets(&reg)
        };
        for (tx, _) in targets {
            send_or_warn(&tx, PublishCmd::Terminals(all.clone()));
        }
    }

    pub(crate) fn publish_gone(&self, id: TerminalUuid) {
        lock(&self.latest).remove(&id);
        let targets = {
            let mut reg = lock(&self.inner);
            if let Some(t) = reg.terminals.as_mut() {
                t.retain(|s| s.id != id);
            }
            reg.version += 1;
            Self::targets(&reg)
        };
        for (tx, _) in targets {
            send_or_warn(&tx, PublishCmd::Gone(id));
        }
    }

    /// Only subscribers that want the terminal get it; a full queue drops the
    /// frame (the next snapshot supersedes it).
    pub(crate) fn publish_screen(&self, snapshot: Arc<ScreenSnapshot>) {
        if !self.is_sharing(&snapshot.id) {
            tracing::trace!("mirror: screen dropped, the terminal does not share it");
            return;
        }
        lock(&self.latest).insert(snapshot.id, snapshot.clone());
        let targets = Self::targets(&lock(&self.inner));
        for (tx, wants) in targets {
            let wanted = lock(&wants).contains(&snapshot.id);
            if !wanted {
                continue;
            }
            if let Err(TrySendError::Full(_)) = tx.try_send(PublishCmd::Screen(snapshot.clone())) {
                tracing::trace!("mirror: screen frame dropped, subscriber queue full");
            }
        }
    }

    /// Registers a subscriber, replacing and closing an older one of the same
    /// instance. Its queue (still private) gets the current terminal list
    /// first; if the list changed before the subscriber became visible, the
    /// newer one is queued too, so the last frame is always the latest.
    fn register(
        &self,
        instance: [u8; 16],
        shared: Arc<Shared>,
        wants: Arc<Mutex<HashSet<TerminalUuid>>>,
    ) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut seen = None;
        let replaced = loop {
            let (version, terminals) = {
                let reg = lock(&self.inner);
                (reg.version, reg.terminals.clone())
            };
            if seen != Some(version)
                && let Some(t) = terminals
                && let Err(TrySendError::Full(_)) = shared.tx.try_send(PublishCmd::Terminals(t))
            {
                tracing::warn!("mirror: the terminal list was dropped, subscriber queue full");
            }
            seen = Some(version);
            let mut reg = lock(&self.inner);
            if reg.version != version {
                continue;
            }
            let (old, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut reg.subs)
                .into_iter()
                .partition(|s| s.instance == instance);
            reg.subs = keep;
            reg.subs.push(Subscriber {
                id,
                instance,
                shared: shared.clone(),
                wants: wants.clone(),
            });
            break old;
        };
        for old in replaced {
            old.shared.signal_close();
        }
        id
    }

    fn unregister(&self, id: u64) {
        lock(&self.inner).subs.retain(|s| s.id != id);
    }

    /// Host shutdown: every connection ends, so its threads follow.
    pub(crate) fn close_all(&self) {
        lock(&self.latest).clear();
        let subs = std::mem::take(&mut lock(&self.inner).subs);
        for s in subs {
            s.shared.signal_close();
        }
    }
}

fn send_or_warn(tx: &SyncSender<PublishCmd>, cmd: PublishCmd) {
    if let Err(TrySendError::Full(_)) = tx.try_send(cmd) {
        tracing::warn!("mirror: a terminal update was dropped, subscriber queue full");
    }
}

/// Our `Hello`: who this host is.
pub(crate) fn hello_frame(instance: [u8; 16], host: String) -> MirrorFrame {
    let os = if cfg!(windows) {
        HostOs::Windows
    } else if cfg!(target_os = "macos") {
        HostOs::MacOs
    } else if cfg!(target_os = "linux") {
        HostOs::Linux
    } else {
        HostOs::Other
    };
    MirrorFrame::Hello {
        v: MIRROR_VERSION,
        instance,
        host,
        os,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

/// What the listener needs to hand an authenticated mirror peer over.
pub(crate) struct MirrorGate {
    pub(crate) publishers: Arc<MirrorPublishers>,
    pub(crate) instance: [u8; 16],
    pub(crate) hello: MirrorFrame,
    pub(crate) shutdown: Arc<AtomicBool>,
    pub(crate) count: Arc<AtomicUsize>,
}

impl MirrorGate {
    /// Serves `stream` as a subscriber unless `MAX_MIRROR_PEERS` already are.
    pub(crate) fn accept(&self, stream: TcpStream, session_key: [u8; 32]) {
        if self.shutdown.load(Ordering::Relaxed) {
            return;
        }
        let Some(slot) = MirrorSlot::try_take(&self.count, MAX_MIRROR_PEERS) else {
            tracing::debug!("mirror: peer refused, {MAX_MIRROR_PEERS} subscribers already");
            return;
        };
        serve_subscriber(
            stream,
            session_key,
            self.publishers.clone(),
            self.instance,
            self.hello.clone(),
            self.shutdown.clone(),
            slot,
        );
    }
}

/// Starts the two threads of one subscriber and returns at once.
pub(crate) fn serve_subscriber(
    stream: TcpStream,
    session_key: [u8; 32],
    publishers: Arc<MirrorPublishers>,
    our_instance: [u8; 16],
    hello: MirrorFrame,
    shutdown: Arc<AtomicBool>,
    slot: MirrorSlot,
) {
    let setup = (|| -> std::io::Result<_> {
        stream.set_nonblocking(false)?;
        stream.set_nodelay(true).ok();
        stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
        stream.set_read_timeout(Some(HELLO_WAIT))?;
        Ok((stream.try_clone()?, stream.try_clone()?, stream))
    })();
    let (rx_stream, tx_stream, ctl) = match setup {
        Ok(t) => t,
        Err(e) => {
            tracing::debug!("mirror: cannot set up a subscriber: {e}");
            return;
        }
    };
    let keys = derive_direction_keys(&session_key);
    let (tx, rx) = mpsc::sync_channel::<PublishCmd>(QUEUE_DEPTH);
    let shared = Arc::new(Shared {
        closed: AtomicBool::new(false),
        ctl,
        tx,
        _slot: slot,
    });
    let wants = Arc::new(Mutex::new(HashSet::new()));

    let writer = {
        let shared = shared.clone();
        let wants = wants.clone();
        let shutdown = shutdown.clone();
        let mut stream = tx_stream;
        let mut frames = FrameWriter::new(&keys.s2c);
        thread::Builder::new()
            .name("noriba-mirror-pub-tx".into())
            .spawn(move || {
                write_loop(
                    &mut stream,
                    &mut frames,
                    hello,
                    &rx,
                    &wants,
                    &shared,
                    &shutdown,
                );
                shared.signal_close();
            })
    };
    if let Err(e) = writer {
        tracing::warn!("mirror: cannot start a subscriber writer: {e}");
        shared.signal_close();
        return;
    }
    let reader = {
        let shared = shared.clone();
        let mut stream = rx_stream;
        let mut frames = FrameReader::new(&keys.c2s);
        let publishers = publishers.clone();
        thread::Builder::new()
            .name("noriba-mirror-pub-rx".into())
            .spawn(move || {
                let id = read_loop(
                    &mut stream,
                    &mut frames,
                    our_instance,
                    &publishers,
                    &shared,
                    &wants,
                    &shutdown,
                );
                if let Some(id) = id {
                    publishers.unregister(id);
                }
                shared.signal_close();
            })
    };
    if let Err(e) = reader {
        tracing::warn!("mirror: cannot start a subscriber reader: {e}");
        shared.signal_close();
    }
}

/// Reads the peer's `Hello`, registers, then follows `Wants` until the peer
/// goes silent for `MIRROR_STALE` or anything fails. Answers the registered id.
fn read_loop(
    stream: &mut TcpStream,
    frames: &mut FrameReader,
    our_instance: [u8; 16],
    publishers: &MirrorPublishers,
    shared: &Arc<Shared>,
    wants: &Arc<Mutex<HashSet<TerminalUuid>>>,
    shutdown: &AtomicBool,
) -> Option<u64> {
    let read = |stream: &mut TcpStream, frames: &mut FrameReader| {
        frames
            .read(stream)
            .ok()
            .and_then(|b| MirrorFrame::decode(&b).ok())
    };
    let instance = match read(stream, frames)? {
        MirrorFrame::Hello { v, instance, .. }
            if v == MIRROR_VERSION && instance != our_instance =>
        {
            instance
        }
        other => {
            tracing::debug!("mirror: peer refused, bad Hello ({other:?})");
            return None;
        }
    };
    stream.set_read_timeout(Some(MIRROR_STALE)).ok()?;
    let id = publishers.register(instance, shared.clone(), wants.clone());
    while !shared.is_closed() && !shutdown.load(Ordering::Relaxed) {
        match read(stream, frames) {
            Some(MirrorFrame::Wants { terminals }) => {
                // Only terminals that share their screen can be wanted; the
                // lock is released before anything is sent.
                let new: HashSet<TerminalUuid> = {
                    let sharing = lock(&publishers.sharing);
                    terminals
                        .into_iter()
                        .filter(|t| sharing.contains(t))
                        .collect()
                };
                let added: Vec<TerminalUuid> = {
                    let mut w = lock(wants);
                    let added = new.iter().filter(|t| !w.contains(*t)).copied().collect();
                    *w = new;
                    added
                };
                // The publisher replays what it last published for a terminal
                // this subscriber just asked for; the writer sends it in full.
                for id in added {
                    let snap = lock(&publishers.latest).get(&id).cloned();
                    if let Some(snap) = snap.filter(|s| publishers.is_sharing(&s.id)) {
                        let _ = shared.tx.try_send(PublishCmd::Screen(snap));
                    }
                }
            }
            Some(MirrorFrame::Heartbeat) => {}
            Some(other) => {
                tracing::debug!("mirror: unexpected frame from a subscriber: {other:?}");
                break;
            }
            None => break,
        }
    }
    Some(id)
}

/// Sends our `Hello`, then everything queued; a `Heartbeat` after
/// `MIRROR_HEARTBEAT` without any write.
fn write_loop(
    stream: &mut TcpStream,
    frames: &mut FrameWriter,
    hello: MirrorFrame,
    rx: &Receiver<PublishCmd>,
    wants: &Mutex<HashSet<TerminalUuid>>,
    shared: &Shared,
    shutdown: &AtomicBool,
) {
    let mut send =
        |stream: &mut TcpStream, f: &MirrorFrame| frames.write(stream, &f.encode()).is_ok();
    if !send(stream, &hello) {
        return;
    }
    let mut last_write = Instant::now();
    let mut last_sent: HashMap<TerminalUuid, Sent> = HashMap::new();
    while !shared.is_closed() && !shutdown.load(Ordering::Relaxed) {
        let idle = MIRROR_HEARTBEAT.saturating_sub(last_write.elapsed());
        let frame = match rx.recv_timeout(idle.min(WRITER_TURN)) {
            Ok(PublishCmd::Close) | Err(RecvTimeoutError::Disconnected) => return,
            Ok(PublishCmd::Terminals(all)) => Some(MirrorFrame::Terminals { all }),
            Ok(PublishCmd::Gone(terminal)) => {
                last_sent.remove(&terminal);
                Some(MirrorFrame::Gone { terminal })
            }
            Ok(PublishCmd::Screen(snap)) => screen_frame(&snap, wants, &mut last_sent),
            Err(RecvTimeoutError::Timeout) => {
                (last_write.elapsed() >= MIRROR_HEARTBEAT).then_some(MirrorFrame::Heartbeat)
            }
        };
        if let Some(f) = frame {
            if !send(stream, &f) {
                return;
            }
            last_write = Instant::now();
        }
    }
}

/// The `Screen` frame for `snap`: nothing when the subscriber does not want
/// the terminal or nothing changed; every row (`full`) on the first frame or a
/// size change, else only the changed rows.
fn screen_frame(
    snap: &ScreenSnapshot,
    wants: &Mutex<HashSet<TerminalUuid>>,
    last_sent: &mut HashMap<TerminalUuid, Sent>,
) -> Option<MirrorFrame> {
    {
        // A terminal no longer wanted starts over (full) when wanted again.
        let wants = lock(wants);
        last_sent.retain(|id, _| wants.contains(id));
        if !wants.contains(&snap.id) {
            return None;
        }
    }
    let prev = last_sent.get(&snap.id);
    let full = prev.is_none_or(|p| p.cols != snap.cols || p.rows.len() != snap.rows.len());
    let rows = diff_rows(
        prev.filter(|_| !full).map_or(&[], |p| p.rows.as_slice()),
        &snap.rows,
    );
    // A moved or restyled cursor alone is still a change worth a frame.
    if rows.is_empty() && !full && prev.is_some_and(|p| p.cursor == snap.cursor) {
        return None;
    }
    last_sent.insert(
        snap.id,
        Sent {
            cols: snap.cols,
            rows: snap.rows.clone(),
            cursor: snap.cursor,
        },
    );
    Some(MirrorFrame::Screen {
        terminal: snap.id,
        generation: snap.generation,
        cols: snap.cols,
        lines: snap.lines,
        full,
        rows,
        cursor: snap.cursor,
    })
}

/// What a subscriber last got for one terminal.
struct Sent {
    cols: u16,
    rows: Vec<Row>,
    cursor: WireCursor,
}
