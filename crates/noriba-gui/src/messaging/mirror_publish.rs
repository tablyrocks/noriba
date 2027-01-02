//! Publishing side of terminal mirroring (#87): long-lived subscribers on the
//! messaging port that receive the terminal list and screen frames.
//!
//! A connection holds a slot of the subscriber table per authenticated instance from before its `Hello` is read.
//! Per subscriber two threads run: a reader (`noriba-mirror-pub-rx`) that takes
//! the peer's `Hello` first (our own is not said before it) and, once the writer
//! has committed the subscriber, follows its `Wants`; and a writer
//! (`noriba-mirror-pub-tx`) that says our `Hello` and the first terminal list,
//! commits the slot together with them and then turns queued `PublishCmd`s into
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
use std::net::{Ipv4Addr, Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use noriba_messaging::handshake::{InstanceId, PendingTicket, Session};
use noriba_messaging::mirror::{
    HostOs, InputOutcome, MIRROR_VERSION, MirrorFrame, TerminalState, TerminalUuid, WaitKinds,
    WireCursor, WireList,
};
use noriba_messaging::route::NetView;
use noriba_pty::WakeFn;
use noriba_terminal::Row;

use super::guard::ProjectGuard;
use super::mirror_fits::FitSlots;
use super::mirror_lists::ListRecords;
use super::registry::{RegistrationGuard, Registry as EpochRegistry};
use super::remote_input::{IncomingInput, IncomingSeen, MAX_PENDING_INPUTS};

#[path = "mirror_publish_serve.rs"]
mod mirror_publish_serve;
#[cfg(test)]
use mirror_publish_serve::coalesce_screens;
use mirror_publish_serve::{Serve, serve_subscriber};

/// Authenticated instances that hold a mirror slot at the same time, committed or pending (message peers are
/// counted apart). One slot per instance: a reconnect of an instance that holds one needs no further slot.
pub const MAX_MIRROR_PEERS: usize = 32;
/// Connections between the reservation of a slot and its commit (waiting for the peer's `Hello`, or writing ours and
/// the first list), counted apart from the subscribers; a connection of an instance that already has a pending one
/// replaces it and does not add to this.
pub const MAX_PENDING_MIRROR: usize = 8;
/// A writer with nothing to send says so this often.
pub const MIRROR_HEARTBEAT: Duration = Duration::from_secs(5);
/// A subscriber silent for this long is dropped.
pub const MIRROR_STALE: Duration = Duration::from_secs(15);
/// The peer's `Hello` must arrive this soon after the subscriber is set up (ours is said only after it).
const HELLO_WAIT: Duration = Duration::from_secs(5);
/// A write that cannot finish in this time drops the subscriber.
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
/// Screens queued per subscriber; beyond it a screen is dropped (a newer one follows).
const SCREEN_QUEUE_DEPTH: usize = 64;
/// Queue slots a `Screen` cannot take (`Terminals`, `Gone`, `InputResult`, `Lists`, `Close`).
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
    /// "Look at `dirty`": carries nothing (#474).
    Lists,
    Close,
}

/// What both threads of a subscriber share. `signal_close` is idempotent.
struct Shared {
    closed: AtomicBool,
    ctl: TcpStream,
    tx: SyncSender<PublishCmd>,
    /// `Screen` commands in `tx` not yet taken by the writer.
    screens_queued: AtomicUsize,
    /// Whether the peer's `Hello` says it reads `TerminalsV2`; set before the first list is framed.
    wait_kinds: AtomicBool,
    /// Whether the peer's `Hello` says it reads `List` (`supports_list`); set before the commit.
    lists_ok: AtomicBool,
    /// Terminals whose list this subscriber must be sent again. The content is never queued: the writer reads the
    /// record. Lock order: never taken under the table lock; the only lock it is ever taken under is the subscriber's
    /// `wants` (by the writer), and nothing is sent under it.
    dirty: Mutex<HashSet<TerminalUuid>>,
    /// A `PublishCmd::Lists` is in the queue (at most one at a time).
    lists_queued: AtomicBool,
    /// Counts this connection in the guard's mirror-alive table from its commit until the last thread lets go.
    alive: Mutex<Option<AliveMark>>,
    /// The connection's entry in its epoch's registry, handed over by the accepted peer: it stays until the last
    /// thread lets go, so a cutover reaches this stream.
    _registration: RegistrationGuard,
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

    /// Marks `id` for a resend and wakes the writer; nothing for a peer that does not read `List`. A full queue
    /// only delays: the mark stays, and the subscriber is never closed for a list.
    fn mark_list(&self, id: TerminalUuid) {
        if !self.lists_ok.load(Ordering::Acquire) {
            return;
        }
        lock(&self.dirty).insert(id);
        let claimed = self
            .lists_queued
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok();
        if claimed && self.tx.try_send(PublishCmd::Lists).is_err() {
            self.lists_queued.store(false, Ordering::Release);
        }
    }
}

type Wants = Arc<Mutex<HashSet<TerminalUuid>>>;

struct Subscriber {
    id: u64,
    instance: [u8; 16],
    shared: Arc<Shared>,
    wants: Wants,
}

/// A connection that holds a slot but is not a subscriber yet: it is waiting for the peer's `Hello`, or writing ours
/// and the first list. `id` is also the reservation's token.
struct Pending {
    id: u64,
    shared: Arc<Shared>,
}

/// The subscriber table, one lock for everything that decides who holds a slot: a reservation, a commit and the
/// replacement it makes are each one critical section.
#[derive(Default)]
struct Table {
    subs: Vec<Subscriber>,
    /// At most one pending connection per instance (a newer one closes and replaces the older).
    pending: HashMap<[u8; 16], Pending>,
    /// The latest terminal list, so a new subscriber starts from it, and the instant it was published at (the age of a
    /// wait in it was measured then, so a list sent later is aged by the time since). Kept whether or not anyone
    /// watches.
    terminals: Option<(Vec<TerminalState>, WaitKinds, Instant)>,
    /// Bumped whenever `terminals` changes.
    version: u64,
    /// Set by `farewell_all`: no slot is reserved or committed after it.
    closed: bool,
}

impl Table {
    /// The kept list as of now: every wait's `age_ms` grows by the time since the list was published, so a viewer
    /// that registers (or a list replayed to it) after a wait began sees how long it has really lasted.
    fn aged_terminals(&self) -> (Vec<TerminalState>, WaitKinds) {
        let Some((all, kinds, at)) = self.terminals.clone() else {
            return Default::default();
        };
        let elapsed = at.elapsed().as_millis() as u64;
        let all = all
            .into_iter()
            .map(|mut s| {
                if let Some(w) = s.waiting.as_mut() {
                    w.age_ms = w.age_ms.saturating_add(elapsed);
                }
                s
            })
            .collect();
        (all, kinds)
    }
}

/// The subscribers of one `MessagingHost`.
pub(crate) struct MirrorPublishers {
    /// Called after an `Input` is queued for the UI thread.
    wake: WakeFn,
    /// `Input` frames waiting for the UI thread, in arrival order.
    inputs: Mutex<Vec<IncomingInput>>,
    /// #155: `Seen` frames waiting for the UI thread, in arrival order.
    seens: Mutex<Vec<IncomingSeen>>,
    inner: Mutex<Table>,
    /// Subscriber writer threads running (the cleanup of a dropped host waits for them to flush the farewell).
    writers: AtomicUsize,
    /// Test seam: runs inside `commit`, under the table lock, once the reservation is known to be current.
    #[cfg(test)]
    commit_hook: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// Test seam: runs inside `reserve`, under the table lock, once the caps allowed the reservation and before it is
    /// recorded.
    #[cfg(test)]
    reserve_hook: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// Test seam: runs once, at the start of the next `unregister`, under no lock.
    #[cfg(test)]
    unregister_hook: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    /// The newest screen published per terminal, replayed to a subscriber
    /// whose `Wants` adds that terminal.
    latest: Mutex<HashMap<TerminalUuid, Arc<ScreenSnapshot>>>,
    /// The joined terminals that opted to share their screen (`msg join`
    /// without `--no-screen`). Enforced here, not only by the caller: a screen
    /// of any other terminal is never wanted, cached or sent.
    sharing: Mutex<HashSet<TerminalUuid>>,
    /// #474: the list of each sharing terminal. Lock order: `lists`, `sharing`, `inner` and a subscriber's `dirty`
    /// are each taken on their own here; neither `lists` nor `sharing` is held together with `inner`.
    lists: Mutex<ListRecords>,
    /// #479: the newest fit of each viewing machine. Lock order: `fits` is never held together with `inner`,
    /// `sharing` or a subscriber's `wants`.
    fits: Mutex<FitSlots>,
}

/// Subscriber ids are unique in the process, not per host: a terminal's input ledger outlives a host rebuild and
/// must not take a later viewer for an earlier one (#438).
static NEXT_SUBSCRIBER_ID: AtomicU64 = AtomicU64::new(0);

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
            writers: AtomicUsize::new(0),
            #[cfg(test)]
            commit_hook: Mutex::default(),
            #[cfg(test)]
            reserve_hook: Mutex::default(),
            #[cfg(test)]
            unregister_hook: Mutex::default(),
            latest: Mutex::default(),
            sharing: Mutex::default(),
            lists: Mutex::default(),
            fits: Mutex::default(),
        }
    }

    /// Queues an `Input` for the UI thread and wakes it; `false` when
    /// `MAX_PENDING_INPUTS` already wait, or (counted as an epoch discard, after the lock is released) when the
    /// connection's credential epoch is over. The stale check and the insert are one critical section under the
    /// `inputs` lock and the cutover takes the same lock to drain after the guard advanced, so a racing input is
    /// drained and counted or refused and counted. Lock order: `inputs`, then the guard; nothing takes them the
    /// other way.
    pub(crate) fn push_input(&self, input: IncomingInput, guard: &ProjectGuard) -> bool {
        {
            let mut q = lock(&self.inputs);
            if guard.is_stale() {
                drop(q);
                guard.add_epoch_discards(1);
                return false;
            }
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
    /// A terminal that stops sharing loses its cached screen and its list record at once.
    pub(crate) fn set_sharing(&self, id: TerminalUuid, share: bool) {
        if share {
            lock(&self.sharing).insert(id);
        } else {
            lock(&self.sharing).remove(&id);
            lock(&self.latest).remove(&id);
            lock(&self.lists).put(id, None);
            self.clear_fits(|fits| fits.drop_terminal(&id));
            self.mark_list_everywhere(id);
        }
    }

    /// The revision of the list last handed over for `id` (`None`: none, or the terminal does not share).
    pub(crate) fn list_rev(&self, id: &TerminalUuid) -> Option<u64> {
        lock(&self.lists).rev(id)
    }

    /// Replaces the record of `id` (`None`: no list) and marks it for every subscriber. Dropped for a terminal that
    /// does not share its screen.
    pub(crate) fn publish_list(&self, id: TerminalUuid, list: Option<(u64, WireList)>) {
        if !self.is_sharing(&id) {
            tracing::trace!("mirror: list dropped, the terminal does not share its screen");
            return;
        }
        let changed = lock(&self.lists).put(id, list);
        if changed {
            self.mark_list_everywhere(id);
        }
    }

    fn mark_list_everywhere(&self, id: TerminalUuid) {
        let targets = Self::targets(&lock(&self.inner));
        for (sub, _) in targets {
            sub.mark_list(id);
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
    fn targets(reg: &Table) -> Vec<(Arc<Shared>, Wants)> {
        reg.subs
            .iter()
            .map(|s| (s.shared.clone(), s.wants.clone()))
            .collect()
    }

    pub(crate) fn publish_terminals(&self, all: Vec<TerminalState>, kinds: WaitKinds) {
        let targets = {
            let mut reg = lock(&self.inner);
            reg.terminals = Some((all.clone(), kinds.clone(), Instant::now()));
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
        lock(&self.lists).put(id, None);
        self.clear_fits(|fits| fits.drop_terminal(&id));
        let targets = {
            let mut reg = lock(&self.inner);
            if let Some((all, kinds, _)) = reg.terminals.as_mut() {
                all.retain(|s| s.id != id);
                kinds.retain(|(k, _)| *k != id);
            }
            reg.version += 1;
            Self::targets(&reg)
        };
        for (sub, _) in targets {
            lock(&sub.dirty).remove(&id);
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

    /// Reserves a slot for `instance` before its `Hello` is read (the handshake already proved who it is). An
    /// instance that holds a slot (a subscriber or a pending connection) needs no further one, so a reconnect passes
    /// while the table is full; a new instance is refused at `MAX_MIRROR_PEERS`. A pending connection of the same
    /// instance is closed and replaced by this newer one; the pending ones together are capped at
    /// `MAX_PENDING_MIRROR`. Nothing here touches a committed subscriber: a connection that has not said `Hello`
    /// never evicts one.
    fn reserve(self: &Arc<Self>, instance: [u8; 16], shared: &Arc<Shared>) -> Option<Reservation> {
        let (id, older) = {
            let mut table = lock(&self.inner);
            // Under the table lock, so ids grow in the order the reservations replace each other (`FitSlots::put`).
            let id = NEXT_SUBSCRIBER_ID.fetch_add(1, Ordering::Relaxed);
            if table.closed {
                return None;
            }
            let held = table.subs.iter().any(|s| s.instance == instance);
            let had_pending = table.pending.contains_key(&instance);
            if !held && !had_pending {
                let pending_only = table
                    .pending
                    .keys()
                    .filter(|i| !table.subs.iter().any(|s| s.instance == **i))
                    .count();
                if table.subs.len() + pending_only >= MAX_MIRROR_PEERS {
                    tracing::debug!("mirror: peer refused, {MAX_MIRROR_PEERS} instances already");
                    return None;
                }
            }
            if !had_pending && table.pending.len() >= MAX_PENDING_MIRROR {
                tracing::debug!("mirror: peer refused, {MAX_PENDING_MIRROR} connections pending");
                return None;
            }
            #[cfg(test)]
            {
                let hook = lock(&self.reserve_hook).clone();
                if let Some(hook) = hook {
                    hook();
                }
            }
            let older = table.pending.insert(
                instance,
                Pending {
                    id,
                    shared: shared.clone(),
                },
            );
            (id, older)
        };
        if let Some(older) = older {
            older.shared.signal_close();
        }
        Some(Reservation {
            publishers: self.clone(),
            instance,
            id,
            committed: false,
        })
    }

    /// The current terminal list with its version, for the first list of a connection that is about to commit
    /// (empty when the UI thread has not given one: a subscriber always gets one list on registration).
    fn list_copy(&self) -> (u64, Vec<TerminalState>, WaitKinds) {
        let table = lock(&self.inner);
        let (all, kinds) = table.aged_terminals();
        (table.version, all, kinds)
    }

    /// Makes the reservation a subscriber: `sent` is the list version its first list was made from. Under one hold
    /// of the table lock it checks that the reservation is still the instance's pending one (a newer connection
    /// replaced it otherwise: `false`), queues the full list again when the version moved on since `sent` (a join,
    /// leave, role change or `Gone` in between is not lost), and swaps the instance's old subscriber for this one.
    /// A pending connection that finished writing commits first and a newer one then replaces it as an ordinary
    /// replacement (plan N2): the check and the swap cannot be pulled apart by a reservation.
    fn commit(
        &self,
        mut reservation: Reservation,
        sent: u64,
        shared: &Arc<Shared>,
        wants: &Wants,
    ) -> bool {
        let replaced = {
            let mut table = lock(&self.inner);
            let current = !table.closed
                && table
                    .pending
                    .get(&reservation.instance)
                    .is_some_and(|p| p.id == reservation.id);
            if !current {
                None
            } else {
                #[cfg(test)]
                {
                    let hook = lock(&self.commit_hook).clone();
                    if let Some(hook) = hook {
                        hook();
                    }
                }
                table.pending.remove(&reservation.instance);
                if table.version != sent {
                    let (all, kinds) = table.aged_terminals();
                    // A list change is never dropped: with no room the subscriber is closed and resyncs.
                    shared.queue_control(PublishCmd::Terminals { all, kinds });
                }
                let (old, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut table.subs)
                    .into_iter()
                    .partition(|s| s.instance == reservation.instance);
                table.subs = keep;
                table.subs.push(Subscriber {
                    id: reservation.id,
                    instance: reservation.instance,
                    shared: shared.clone(),
                    wants: wants.clone(),
                });
                reservation.committed = true;
                Some(old)
            }
        };
        let Some(replaced) = replaced else {
            return false;
        };
        for old in replaced {
            old.shared.signal_close();
        }
        true
    }

    /// A reservation that never committed gives its slot back (if a newer connection took the instance's pending
    /// entry, that one is left alone).
    fn release(&self, instance: [u8; 16], id: u64) {
        let mut table = lock(&self.inner);
        if table.pending.get(&instance).is_some_and(|p| p.id == id) {
            table.pending.remove(&instance);
        }
    }

    /// Whether every subscriber writer has ended (the farewell is flushed).
    pub(crate) fn writers_idle(&self) -> bool {
        self.writers.load(Ordering::Acquire) == 0
    }

    /// Waits up to `max` for every subscriber writer to end; `true` when they did.
    pub(crate) fn wait_writers_idle(&self, max: Duration) -> bool {
        let end = Instant::now() + max;
        while !self.writers_idle() {
            if Instant::now() >= end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        true
    }

    /// Host shutdown (UI thread, nothing joined): every subscriber is sent an
    /// empty terminal list and then `Close`, so its viewer drops this host's
    /// rows at once instead of keeping them Stale. The writer flushes what is
    /// queued and ends the connection; a subscriber whose queue is full is
    /// closed at once (best effort). A connection still pending is closed and
    /// no slot is reserved or committed from here on.
    pub(crate) fn farewell_all(&self) {
        lock(&self.latest).clear();
        lock(&self.lists).clear();
        let (subs, pending) = {
            let mut table = lock(&self.inner);
            table.closed = true;
            (
                std::mem::take(&mut table.subs),
                std::mem::take(&mut table.pending),
            )
        };
        for p in pending.into_values() {
            p.shared.signal_close();
        }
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

/// A slot of the subscriber table, held from before the peer's `Hello` is read until the connection commits (or
/// fails: dropping an uncommitted reservation gives the slot back).
pub(crate) struct Reservation {
    publishers: Arc<MirrorPublishers>,
    instance: [u8; 16],
    /// The subscriber id this connection will have; also what tells its pending entry from a newer one's.
    id: u64,
    committed: bool,
}

impl Drop for Reservation {
    fn drop(&mut self) {
        if !self.committed {
            self.publishers.release(self.instance, self.id);
        }
    }
}

/// Counts one subscriber writer thread in `MirrorPublishers::writers` while it runs.
pub(crate) struct WriterCount(Arc<MirrorPublishers>);

impl WriterCount {
    pub(crate) fn start(publishers: &Arc<MirrorPublishers>) -> Self {
        publishers.writers.fetch_add(1, Ordering::AcqRel);
        Self(publishers.clone())
    }
}

impl Drop for WriterCount {
    fn drop(&mut self) {
        self.0.writers.fetch_sub(1, Ordering::AcqRel);
    }
}

/// What a committed connection holds in the guard's mirror-alive table: dropped, it reports the end.
pub(crate) struct AliveMark {
    guard: ProjectGuard,
    epoch: u64,
    peer: InstanceId,
    ip: Ipv4Addr,
}

impl Drop for AliveMark {
    fn drop(&mut self) {
        self.guard
            .mirror_alive(self.epoch, self.peer, self.ip, false);
    }
}

/// Who an authenticated mirror connection is: the credential epoch it was admitted in, the peer's instance and the
/// IP it came from.
#[derive(Clone, Copy)]
pub(crate) struct Inbound {
    pub(crate) epoch: u64,
    pub(crate) peer: InstanceId,
    pub(crate) ip: Ipv4Addr,
}

/// What a subscriber adds to the project's state at its commit, and only then: the ticket the connection made (so a
/// pending or replaced connection leaves none), the dial hint (the inbound IP with the peer's `Hello.listen_port`,
/// which the guard keeps only for a real port and an IP in the dial scope; it is never a verified listener, the
/// publisher does not dial) and the mirror-alive count. The publisher does not touch the authenticated directory:
/// that is fed by the watcher's sessions.
pub(crate) fn record_commit(
    guard: &ProjectGuard,
    net: &dyn NetView,
    inbound: Inbound,
    listen_port: u16,
    ticket: Option<PendingTicket>,
) -> AliveMark {
    let Inbound { epoch, peer, ip } = inbound;
    if let Some(ticket) = ticket {
        guard.install_ticket(ticket);
    }
    if let Ok(ifaces) = net.interfaces() {
        guard.add_dial_hint(epoch, peer, ip, listen_port, &ifaces);
    }
    guard.mirror_alive(epoch, peer, ip, true);
    AliveMark {
        guard: guard.clone(),
        epoch,
        peer,
        ip,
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
    /// The project's guard and interface table (a commit records its ticket, dial hint and mirror count there) and
    /// the registry of this host's credential epoch (every write checks it).
    pub(crate) guard: ProjectGuard,
    pub(crate) net: Arc<dyn NetView>,
    pub(crate) registry: Arc<EpochRegistry>,
}

impl MirrorGate {
    /// Test seam: the `app_version` later subscribers are told in `Hello`.
    pub(crate) fn set_app_version(&self, version: &str) {
        let mut hello = self.hello.lock().unwrap_or_else(|e| e.into_inner());
        if let MirrorFrame::Hello { app_version, .. } = &mut *hello {
            *app_version = version.to_string();
        }
    }

    /// Serves `stream` (accepted from `ip`) as a subscriber. `registration` is the connection's entry in the epoch's
    /// registry, handed over so the subscriber's streams stay reachable by a cutover.
    pub(crate) fn accept(
        &self,
        stream: TcpStream,
        session: Session,
        ip: Ipv4Addr,
        registration: RegistrationGuard,
    ) {
        if self.shutdown.load(Ordering::Relaxed) {
            return;
        }
        serve_subscriber(
            stream,
            session,
            Serve {
                publishers: self.publishers.clone(),
                our_instance: self.instance,
                hello: self.hello.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                shutdown: self.shutdown.clone(),
                registry: self.registry.clone(),
                registration,
                ip,
                guard: self.guard.clone(),
                net: self.net.clone(),
            },
        );
    }
}

#[cfg(test)]
#[path = "mirror_publish_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "mirror_publish_slots_tests.rs"]
mod slots_tests;

#[cfg(test)]
#[path = "mirror_publish_epoch_tests.rs"]
mod epoch_tests;

#[cfg(test)]
#[path = "mirror_publish_lists_tests.rs"]
mod lists_tests;

#[cfg(test)]
#[path = "mirror_publish_fits_tests.rs"]
mod fits_tests;
