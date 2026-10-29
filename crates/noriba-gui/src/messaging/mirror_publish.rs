//! Publishing side of terminal mirroring (#87): long-lived subscribers on the
//! messaging port that receive the terminal list and screen frames.
//!
//! Per subscriber two threads run: a reader (`noriba-mirror-pub-rx`) that takes
//! the peer's `Hello`, registers the subscriber and then follows its `Wants`,
//! and a writer (`noriba-mirror-pub-tx`) that turns queued `PublishCmd`s into
//! frames (screens as diffs against what that subscriber already got) and
//! sends a `Heartbeat` when idle. Nothing here blocks the UI thread: the
//! `MirrorPublishers` API only checks and `try_send`s.
//!
//! Backpressure (spec D15, latest wins): at most `SCREEN_QUEUE_DEPTH` screens
//! wait in a subscriber's queue and the writer keeps only the newest of each
//! terminal from what it drains in one go. The queue holds `CONTROL_RESERVE`
//! more slots, so a `Terminals` / `Gone` / `Close` always finds room behind
//! the screens; should even that fill (a subscriber stuck for its whole write
//! timeout), the subscriber is closed rather than left with a wrong list, and
//! it starts over from the current list when it reconnects.

use std::collections::{HashMap, HashSet};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use noriba_messaging::mirror::{
    FrameReader, FrameWriter, HostOs, MIRROR_VERSION, MirrorFrame, TerminalState, TerminalUuid,
    WaitKinds, WireCursor, derive_direction_keys, diff_rows, supports_wait_kind,
};
use noriba_messaging::mirror::{InputAction, InputOutcome};
use noriba_pty::WakeFn;
use noriba_terminal::Row;

use super::mirror_watch::clean_host;
use super::remote_input::{IncomingInput, IncomingSeen, InputRateLimit, MAX_PENDING_INPUTS};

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
/// Screens queued per subscriber; beyond it a screen is dropped (a newer one follows).
const SCREEN_QUEUE_DEPTH: usize = 64;
/// Queue slots only `Terminals` / `Gone` / `Close` can take.
const CONTROL_RESERVE: usize = 64;
const QUEUE_DEPTH: usize = SCREEN_QUEUE_DEPTH + CONTROL_RESERVE;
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
    Terminals {
        all: Vec<TerminalState>,
        kinds: WaitKinds,
    },
    Gone(TerminalUuid),
    Screen(Arc<ScreenSnapshot>),
    /// The answer to one `Input` (a control frame: it never competes with the screen budget).
    InputResult {
        seq: u64,
        outcome: InputOutcome,
    },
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
    /// `Screen` commands in `tx` not yet taken by the writer.
    screens_queued: AtomicUsize,
    /// Whether the peer's `Hello` says it reads `TerminalsV2`; set at the top of `register`, before the replay is queued.
    wait_kinds: AtomicBool,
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

    /// Queues a screen unless `SCREEN_QUEUE_DEPTH` already wait; answers whether it did.
    fn queue_screen(&self, snap: Arc<ScreenSnapshot>) -> bool {
        let took = self
            .screens_queued
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < SCREEN_QUEUE_DEPTH).then_some(n + 1)
            })
            .is_ok();
        if !took {
            return false;
        }
        if self.tx.try_send(PublishCmd::Screen(snap)).is_err() {
            self.screens_queued.fetch_sub(1, Ordering::AcqRel);
            return false;
        }
        true
    }

    /// Queues a list change. These are never dropped: with no room even in
    /// the reserve the subscriber is closed, and it resyncs on reconnect.
    fn queue_control(&self, cmd: PublishCmd) {
        if let Err(TrySendError::Full(_)) = self.tx.try_send(cmd) {
            tracing::warn!("mirror: subscriber queue full, closing it to resync");
            self.signal_close();
        }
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
    terminals: Option<(Vec<TerminalState>, WaitKinds)>,
    /// Bumped whenever `terminals` changes.
    version: u64,
}

/// The subscribers of one `MessagingHost`.
pub(crate) struct MirrorPublishers {
    /// Called after an `Input` is queued for the UI thread.
    wake: WakeFn,
    /// `Input` frames waiting for the UI thread, in arrival order.
    inputs: Mutex<Vec<IncomingInput>>,
    /// #155: `Seen` frames waiting for the UI thread, in arrival order.
    seens: Mutex<Vec<IncomingSeen>>,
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
    pub(crate) fn new(wake: WakeFn) -> Self {
        Self {
            wake,
            inputs: Mutex::default(),
            seens: Mutex::default(),
            inner: Mutex::default(),
            next_id: AtomicU64::default(),
            latest: Mutex::default(),
            sharing: Mutex::default(),
        }
    }

    /// Queues an `Input` for the UI thread and wakes it; `false` when
    /// `MAX_PENDING_INPUTS` already wait.
    pub(crate) fn push_input(&self, input: IncomingInput) -> bool {
        {
            let mut q = lock(&self.inputs);
            if q.len() >= MAX_PENDING_INPUTS {
                return false;
            }
            q.push(input);
        }
        (self.wake)();
        true
    }

    pub(crate) fn take_inputs(&self) -> Vec<IncomingInput> {
        std::mem::take(&mut *lock(&self.inputs))
    }

    /// #155: queues a `Seen` for the UI thread and wakes it; `false` when
    /// `MAX_PENDING_INPUTS` already wait.
    pub(crate) fn push_seen(&self, seen: IncomingSeen) -> bool {
        {
            let mut q = lock(&self.seens);
            if q.len() >= MAX_PENDING_INPUTS {
                return false;
            }
            q.push(seen);
        }
        (self.wake)();
        true
    }

    pub(crate) fn take_seens(&self) -> Vec<IncomingSeen> {
        std::mem::take(&mut *lock(&self.seens))
    }

    /// Queues the `InputResult` for one subscriber; nothing when it is gone.
    pub(crate) fn reply_input(&self, subscriber: u64, seq: u64, outcome: InputOutcome) {
        let shared = lock(&self.inner)
            .subs
            .iter()
            .find(|s| s.id == subscriber)
            .map(|s| s.shared.clone());
        if let Some(shared) = shared {
            shared.queue_control(PublishCmd::InputResult { seq, outcome });
        }
    }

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

    /// Every subscriber, cloned so no send happens under the registry lock.
    fn targets(reg: &Registry) -> Vec<(Arc<Shared>, Wants)> {
        reg.subs
            .iter()
            .map(|s| (s.shared.clone(), s.wants.clone()))
            .collect()
    }

    pub(crate) fn publish_terminals(&self, all: Vec<TerminalState>, kinds: WaitKinds) {
        let targets = {
            let mut reg = lock(&self.inner);
            reg.terminals = Some((all.clone(), kinds.clone()));
            reg.version += 1;
            Self::targets(&reg)
        };
        for (sub, _) in targets {
            sub.queue_control(PublishCmd::Terminals {
                all: all.clone(),
                kinds: kinds.clone(),
            });
        }
    }

    pub(crate) fn publish_gone(&self, id: TerminalUuid) {
        lock(&self.latest).remove(&id);
        let targets = {
            let mut reg = lock(&self.inner);
            if let Some((all, kinds)) = reg.terminals.as_mut() {
                all.retain(|s| s.id != id);
                kinds.retain(|(k, _)| *k != id);
            }
            reg.version += 1;
            Self::targets(&reg)
        };
        for (sub, _) in targets {
            sub.queue_control(PublishCmd::Gone(id));
        }
    }

    /// Only subscribers that want the terminal get it; a full screen queue
    /// drops the frame (the next snapshot supersedes it).
    pub(crate) fn publish_screen(&self, snapshot: Arc<ScreenSnapshot>) {
        if !self.is_sharing(&snapshot.id) {
            tracing::trace!("mirror: screen dropped, the terminal does not share it");
            return;
        }
        lock(&self.latest).insert(snapshot.id, snapshot.clone());
        let targets = Self::targets(&lock(&self.inner));
        for (sub, wants) in targets {
            let wanted = lock(&wants).contains(&snapshot.id);
            if wanted && !sub.queue_screen(snapshot.clone()) {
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
        wait_kinds: bool,
    ) -> u64 {
        // Stored before the list is queued so the writer frames the replay for this peer.
        shared.wait_kinds.store(wait_kinds, Ordering::Release);
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut seen = None;
        let replaced = loop {
            let (version, terminals) = {
                let reg = lock(&self.inner);
                (reg.version, reg.terminals.clone())
            };
            if seen != Some(version)
                && let Some((all, kinds)) = terminals
                && let Err(TrySendError::Full(_)) =
                    shared.tx.try_send(PublishCmd::Terminals { all, kinds })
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

    /// Host shutdown (UI thread, nothing joined): every subscriber is sent an
    /// empty terminal list and then `Close`, so its viewer drops this host's
    /// rows at once instead of keeping them Stale. The writer flushes what is
    /// queued and ends the connection; a subscriber whose queue is full is
    /// closed at once (best effort).
    pub(crate) fn farewell_all(&self) {
        lock(&self.latest).clear();
        let subs = std::mem::take(&mut lock(&self.inner).subs);
        for s in subs {
            let queued = s
                .shared
                .tx
                .try_send(PublishCmd::Terminals {
                    all: Vec::new(),
                    kinds: Vec::new(),
                })
                .and_then(|()| s.shared.tx.try_send(PublishCmd::Close));
            if queued.is_err() {
                s.shared.signal_close();
            }
        }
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
    /// Behind a lock only so a test can change the announced version.
    pub(crate) hello: Mutex<MirrorFrame>,
    pub(crate) shutdown: Arc<AtomicBool>,
    pub(crate) count: Arc<AtomicUsize>,
}

impl MirrorGate {
    /// Test seam: the `app_version` later subscribers are told in `Hello`.
    pub(crate) fn set_app_version(&self, version: &str) {
        let mut hello = self.hello.lock().unwrap_or_else(|e| e.into_inner());
        if let MirrorFrame::Hello { app_version, .. } = &mut *hello {
            *app_version = version.to_string();
        }
    }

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
            self.hello.lock().unwrap_or_else(|e| e.into_inner()).clone(),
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
        screens_queued: AtomicUsize::new(0),
        wait_kinds: AtomicBool::new(false),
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
                // On host shutdown the writer ends the connection once it has
                // flushed the farewell; closing here could cut that short.
                if !shutdown.load(Ordering::Relaxed) {
                    shared.signal_close();
                }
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
    let (instance, peer_host, wait_kinds) = match read(stream, frames)? {
        MirrorFrame::Hello {
            v,
            instance,
            host,
            app_version,
            ..
        } if v == MIRROR_VERSION && instance != our_instance => (
            instance,
            clean_host(&host),
            supports_wait_kind(&app_version),
        ),
        other => {
            tracing::debug!("mirror: peer refused, bad Hello ({other:?})");
            return None;
        }
    };
    stream.set_read_timeout(Some(MIRROR_STALE)).ok()?;
    let id = publishers.register(instance, shared.clone(), wants.clone(), wait_kinds);
    // #154: the list `register` replayed is the one last published while anyone watched; Phase A publishes the current one.
    (publishers.wake)();
    let mut rate = InputRateLimit::new();
    let mut seen_rate = InputRateLimit::new();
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
                let any_added = !added.is_empty();
                for id in added {
                    let snap = lock(&publishers.latest).get(&id).cloned();
                    if let Some(snap) = snap.filter(|s| publishers.is_sharing(&s.id)) {
                        shared.queue_screen(snap);
                    }
                }
                // #154: the cache only holds what was published while someone wanted the terminal; Phase A publishes anything newer.
                if any_added {
                    (publishers.wake)();
                }
            }
            Some(MirrorFrame::Heartbeat) => {}
            // #155: only for a terminal this subscriber wants; the UI thread checks the rest.
            Some(MirrorFrame::Seen { terminal, epoch }) => {
                if seen_rate.allow(Instant::now()) && lock(wants).contains(&terminal) {
                    publishers.push_seen(IncomingSeen {
                        subscriber: id,
                        host: peer_host.clone(),
                        terminal,
                        epoch,
                    });
                }
            }
            Some(MirrorFrame::Input {
                seq,
                terminal,
                action,
            }) => {
                // The reply text never reaches a log, only its length.
                if let InputAction::Text(t) = &action {
                    tracing::debug!("mirror: input seq {seq}, {} bytes of text", t.len());
                }
                // Whether the terminal is alive is the UI thread's call.
                let early = if !rate.allow(Instant::now()) {
                    Some(InputOutcome::Refused)
                } else if !lock(wants).contains(&terminal) {
                    Some(InputOutcome::NotJoined)
                } else if !publishers.push_input(IncomingInput {
                    subscriber: id,
                    host: peer_host.clone(),
                    seq,
                    terminal,
                    action,
                }) {
                    Some(InputOutcome::Refused)
                } else {
                    None
                };
                if let Some(outcome) = early {
                    shared.queue_control(PublishCmd::InputResult { seq, outcome });
                }
            }
            Some(other) => {
                tracing::debug!("mirror: unexpected frame from a subscriber: {other:?}");
                break;
            }
            None => break,
        }
    }
    Some(id)
}

/// Takes `first` plus everything already queued behind it, keeping only the
/// newest `Screen` of each terminal; the other commands keep their order.
fn take_batch(first: PublishCmd, rx: &Receiver<PublishCmd>, shared: &Shared) -> Vec<PublishCmd> {
    let mut batch = vec![first];
    while batch.len() < QUEUE_DEPTH {
        match rx.try_recv() {
            Ok(cmd) => batch.push(cmd),
            Err(_) => break,
        }
    }
    let screens = batch
        .iter()
        .filter(|c| matches!(c, PublishCmd::Screen(_)))
        .count();
    shared.screens_queued.fetch_sub(screens, Ordering::AcqRel);
    coalesce_screens(batch)
}

/// Drops every `Screen` that a later `Screen` of the same terminal in `batch`
/// supersedes (snapshots are whole screens, so the newest one is enough).
fn coalesce_screens(batch: Vec<PublishCmd>) -> Vec<PublishCmd> {
    let mut newest: HashMap<TerminalUuid, usize> = HashMap::new();
    for (i, cmd) in batch.iter().enumerate() {
        if let PublishCmd::Screen(snap) = cmd {
            newest.insert(snap.id, i);
        }
    }
    batch
        .into_iter()
        .enumerate()
        .filter(|(i, cmd)| match cmd {
            PublishCmd::Screen(snap) => newest.get(&snap.id) == Some(i),
            _ => true,
        })
        .map(|(_, cmd)| cmd)
        .collect()
}

/// Sends our `Hello`, then everything queued; a `Heartbeat` after
/// `MIRROR_HEARTBEAT` without any write. On host shutdown it flushes what is
/// already queued (the farewell list) and ends.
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
    while !shared.is_closed() {
        let first = if shutdown.load(Ordering::Relaxed) {
            match rx.try_recv() {
                Ok(cmd) => cmd,
                Err(_) => return,
            }
        } else {
            let idle = MIRROR_HEARTBEAT.saturating_sub(last_write.elapsed());
            match rx.recv_timeout(idle.min(WRITER_TURN)) {
                Ok(cmd) => cmd,
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {
                    if last_write.elapsed() >= MIRROR_HEARTBEAT {
                        if !send(stream, &MirrorFrame::Heartbeat) {
                            return;
                        }
                        last_write = Instant::now();
                    }
                    continue;
                }
            }
        };
        for cmd in take_batch(first, rx, shared) {
            let frame = match cmd {
                PublishCmd::Close => return,
                PublishCmd::Terminals { all, kinds } => {
                    if shared.wait_kinds.load(Ordering::Acquire) {
                        Some(MirrorFrame::TerminalsV2 { all, kinds })
                    } else {
                        Some(MirrorFrame::Terminals { all })
                    }
                }
                PublishCmd::Gone(terminal) => {
                    last_sent.remove(&terminal);
                    Some(MirrorFrame::Gone { terminal })
                }
                PublishCmd::Screen(snap) => screen_frame(&snap, wants, &mut last_sent),
                PublishCmd::InputResult { seq, outcome } => {
                    Some(MirrorFrame::InputResult { seq, outcome })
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

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(id: u8, generation: u64) -> PublishCmd {
        PublishCmd::Screen(Arc::new(ScreenSnapshot {
            id: [id; 16],
            generation,
            cols: 1,
            lines: 1,
            rows: vec![Row::blank(1)],
            cursor: WireCursor {
                col: 0,
                row: 0,
                visible: true,
                style: 0,
            },
        }))
    }

    fn shape(batch: &[PublishCmd]) -> Vec<String> {
        batch
            .iter()
            .map(|c| match c {
                PublishCmd::Terminals { .. } => "T".to_string(),
                PublishCmd::Gone(id) => format!("G{}", id[0]),
                PublishCmd::Screen(s) => format!("S{}/{}", s.id[0], s.generation),
                PublishCmd::InputResult { seq, .. } => format!("R{seq}"),
                PublishCmd::Close => "C".to_string(),
            })
            .collect()
    }

    #[test]
    fn coalescing_keeps_the_newest_screen_per_terminal_and_the_order_of_the_rest() {
        let batch = vec![
            snap(1, 1),
            PublishCmd::Terminals {
                all: Vec::new(),
                kinds: Vec::new(),
            },
            snap(2, 1),
            snap(1, 2),
            PublishCmd::Gone([3; 16]),
            snap(1, 3),
            PublishCmd::Close,
        ];
        assert_eq!(
            shape(&coalesce_screens(batch)),
            ["T", "S2/1", "G3", "S1/3", "C"]
        );
    }
}
