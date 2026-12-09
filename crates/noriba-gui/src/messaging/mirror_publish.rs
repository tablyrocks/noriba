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
use std::sync::mpsc::{SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use noriba_messaging::handshake::Session;
use noriba_messaging::mirror::{
    HostOs, InputOutcome, MIRROR_VERSION, MirrorFrame, TerminalState, TerminalUuid, WaitKinds,
    WireCursor,
};
use noriba_pty::WakeFn;
use noriba_terminal::Row;

use super::remote_input::{IncomingInput, IncomingSeen, MAX_PENDING_INPUTS};

#[path = "mirror_publish_serve.rs"]
mod mirror_publish_serve;
#[cfg(test)]
use mirror_publish_serve::coalesce_screens;
use mirror_publish_serve::serve_subscriber;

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

/// Our `Hello`: who this host is and the port its listener answers on (`listen_port`, the dial hint of Task 21b).
pub(crate) fn hello_frame(instance: [u8; 16], host: String, listen_port: u16) -> MirrorFrame {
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
        listen_port,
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
    pub(crate) fn accept(&self, stream: TcpStream, session: Session) {
        if self.shutdown.load(Ordering::Relaxed) {
            return;
        }
        let Some(slot) = MirrorSlot::try_take(&self.count, MAX_MIRROR_PEERS) else {
            tracing::debug!("mirror: peer refused, {MAX_MIRROR_PEERS} subscribers already");
            return;
        };
        serve_subscriber(
            stream,
            session,
            self.publishers.clone(),
            self.instance,
            self.hello.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            self.shutdown.clone(),
            slot,
        );
    }
}

#[cfg(test)]
#[path = "mirror_publish_tests.rs"]
mod tests;
