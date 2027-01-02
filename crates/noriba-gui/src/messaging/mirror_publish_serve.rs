//! The per-subscriber serving of the mirror publisher: its reader and writer
//! threads and the frames they build (split out of `mirror_publish.rs`).
//!
//! Order of one connection (spec 5.4): the slot is reserved by the authenticated instance before anything is read;
//! the reader takes the peer's `Hello` (it must name the instance the handshake proved) and tells the writer; the
//! writer says our `Hello` and the first list, then commits the slot (and the ticket, dial hint and mirror count
//! with it) in one table hold; only then does the reader follow the peer's frames. Every write checks the epoch's
//! registry first.

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use noriba_messaging::handshake::{PendingTicket, Session};
use noriba_messaging::mirror::{
    FrameReader, FrameWriter, InputAction, InputOutcome, MIRROR_VERSION, MirrorFrame,
    TerminalState, TerminalUuid, WaitKinds, WireCursor, diff_rows, supports_list,
    supports_wait_kind,
};
use noriba_messaging::route::NetView;
use noriba_terminal::Row;

use crate::messaging::guard::ProjectGuard;
use crate::messaging::mirror_fits::{FitSlot, FitSlots};
use crate::messaging::mirror_lists::{ListTurn, list_turn};
use crate::messaging::mirror_watch::clean_host;
use crate::messaging::registry::{RegistrationGuard, Registry as EpochRegistry};
use crate::messaging::remote_input::{IncomingInput, IncomingSeen, InputRateLimit};

use super::{
    HELLO_WAIT, Inbound, MIRROR_HEARTBEAT, MIRROR_STALE, MirrorPublishers, PublishCmd, QUEUE_DEPTH,
    Reservation, ScreenSnapshot, Shared, WRITE_TIMEOUT, WRITER_TURN, Wants, WriterCount, lock,
    record_commit,
};

/// What `serve_subscriber` needs besides the stream and the session.
pub(super) struct Serve {
    pub(super) publishers: Arc<MirrorPublishers>,
    pub(super) our_instance: [u8; 16],
    pub(super) hello: MirrorFrame,
    pub(super) shutdown: Arc<AtomicBool>,
    pub(super) registry: Arc<EpochRegistry>,
    pub(super) registration: RegistrationGuard,
    /// The IPv4 address the peer connected from.
    pub(super) ip: Ipv4Addr,
    pub(super) guard: ProjectGuard,
    pub(super) net: Arc<dyn NetView>,
}

/// What the reader learned from the peer's `Hello` and hands to the writer.
struct HelloInfo {
    wait_kinds: bool,
    /// Whether the peer reads `List` (`supports_list`).
    lists: bool,
    listen_port: u16,
}

/// What the writer thread owns.
struct Writer {
    shared: Arc<Shared>,
    wants: Wants,
    shutdown: Arc<AtomicBool>,
    hello: MirrorFrame,
    registry: Arc<EpochRegistry>,
    /// The mark the connection registered under: checked before every write.
    mark: u64,
    publishers: Arc<MirrorPublishers>,
    reservation: Reservation,
    hello_rx: Receiver<HelloInfo>,
    commit_tx: SyncSender<()>,
    guard: ProjectGuard,
    net: Arc<dyn NetView>,
    /// (credential epoch, peer instance, source IP) of the connection.
    who: Inbound,
    ticket: Option<PendingTicket>,
}

/// Starts the two threads of one subscriber and returns at once.
pub(super) fn serve_subscriber(stream: TcpStream, session: Session, serve: Serve) {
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
    // The frame halves and the authenticated peer instance come from the handshake; the `Hello` has to agree.
    let Session {
        send: frame_writer,
        recv: frame_reader,
        peer_instance,
        epoch,
        ticket,
        ..
    } = session;
    let Serve {
        publishers,
        our_instance,
        hello,
        shutdown,
        registry,
        registration,
        ip,
        guard,
        net,
    } = serve;
    let read_guard = guard.clone();
    let mark = registration.mark();
    let (tx, rx) = mpsc::sync_channel::<PublishCmd>(QUEUE_DEPTH);
    let shared = Arc::new(Shared {
        closed: AtomicBool::new(false),
        ctl,
        tx,
        screens_queued: AtomicUsize::new(0),
        wait_kinds: AtomicBool::new(false),
        lists_ok: AtomicBool::new(false),
        dirty: Mutex::default(),
        lists_queued: AtomicBool::new(false),
        alive: Mutex::new(None),
        _registration: registration,
    });
    // The slot is taken before the peer's `Hello` is read: with none left the connection ends here, and the slot
    // cannot run out later.
    let Some(reservation) = publishers.reserve(peer_instance, &shared) else {
        shared.signal_close();
        return;
    };
    let id = reservation.id;
    let wants = Arc::new(Mutex::new(HashSet::new()));
    let (hello_tx, hello_rx) = mpsc::sync_channel::<HelloInfo>(1);
    let (commit_tx, commit_rx) = mpsc::sync_channel::<()>(1);

    let writer = {
        let w = Writer {
            shared: shared.clone(),
            wants: wants.clone(),
            shutdown: shutdown.clone(),
            hello,
            registry,
            mark,
            publishers: publishers.clone(),
            reservation,
            hello_rx,
            commit_tx,
            guard,
            net,
            who: Inbound {
                epoch,
                peer: peer_instance,
                ip,
            },
            ticket,
        };
        let mut stream = tx_stream;
        let mut frames = frame_writer;
        let count = WriterCount::start(&publishers);
        thread::Builder::new()
            .name("noriba-mirror-pub-tx".into())
            .spawn(move || {
                let _count = count;
                let shared = w.shared.clone();
                write_loop(w, &mut stream, &mut frames, &rx);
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
        let mut frames = frame_reader;
        let publishers = publishers.clone();
        thread::Builder::new()
            .name("noriba-mirror-pub-rx".into())
            .spawn(move || {
                let ctx = ReadCtx {
                    our_instance,
                    peer_instance,
                    id,
                    publishers: &publishers,
                    shared: &shared,
                    wants: &wants,
                    shutdown: &shutdown,
                    hello_tx,
                    commit_rx,
                    guard: read_guard,
                    epoch,
                };
                read_loop(&mut stream, &mut frames, ctx);
                publishers.unregister(id);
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

/// What the reader thread borrows.
struct ReadCtx<'a> {
    our_instance: [u8; 16],
    peer_instance: [u8; 16],
    /// The subscriber id of the reservation.
    id: u64,
    publishers: &'a MirrorPublishers,
    shared: &'a Arc<Shared>,
    wants: &'a Wants,
    shutdown: &'a AtomicBool,
    hello_tx: SyncSender<HelloInfo>,
    commit_rx: Receiver<()>,
    /// The project's guard and the credential epoch this connection was authenticated under: an input read after
    /// the epoch moved on is refused and counted, never queued for the UI thread.
    guard: ProjectGuard,
    epoch: u64,
}

/// Reads the peer's `Hello` and tells the writer, waits for the writer's commit, then follows `Wants` until the
/// peer goes silent for `MIRROR_STALE` or anything fails.
fn read_loop(stream: &mut TcpStream, frames: &mut FrameReader, ctx: ReadCtx) {
    let ReadCtx {
        our_instance,
        peer_instance,
        id,
        publishers,
        shared,
        wants,
        shutdown,
        hello_tx,
        commit_rx,
        guard,
        epoch,
    } = ctx;
    let read = |stream: &mut TcpStream, frames: &mut FrameReader| {
        frames
            .read(stream)
            .ok()
            .and_then(|b| MirrorFrame::decode(&b).ok())
    };
    let Some(first) = read(stream, frames) else {
        return;
    };
    let (peer_host, info) = match first {
        MirrorFrame::Hello {
            v,
            instance,
            host,
            app_version,
            listen_port,
            ..
        } if v == MIRROR_VERSION && instance != our_instance && instance == peer_instance => (
            clean_host(&host),
            HelloInfo {
                wait_kinds: supports_wait_kind(&app_version),
                lists: supports_list(&app_version),
                listen_port,
            },
        ),
        // Only the kind of a frame is logged, never what it carries (spec 5.3).
        other => {
            tracing::debug!(
                "mirror: peer refused, a {} frame was no usable Hello",
                other.kind_name()
            );
            return;
        }
    };
    if hello_tx.send(info).is_err() {
        return;
    }
    // The writer commits the slot after our `Hello` and the first list are out; nothing the peer sends is read
    // before that. A failed commit (a newer connection replaced this one) drops the sender.
    if commit_rx.recv().is_err() {
        return;
    }
    if stream.set_read_timeout(Some(MIRROR_STALE)).is_err() {
        return;
    }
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
                // #479: a terminal no longer wanted loses this instance's fit.
                publishers.clear_fits(|fits| fits.retain_wanted(&peer_instance, &new));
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
                    // #474: also for a terminal wanted before and dropped since: the peer may hold an old list.
                    shared.mark_list(id);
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
            // #479: no rate limit: the slot is one value, and the UI thread limits the resizes.
            Some(MirrorFrame::Fit { target, operated }) => {
                let wanted = target.is_none_or(|t| {
                    let wanted = lock(wants).contains(&t.terminal);
                    wanted && publishers.is_sharing(&t.terminal)
                });
                if wanted {
                    publishers.push_fit(
                        FitSlot {
                            instance: peer_instance,
                            host: peer_host.clone(),
                            target,
                            operated,
                            epoch,
                            lost_at: None,
                        },
                        &guard,
                    );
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
                } else if !publishers.push_input(
                    IncomingInput {
                        subscriber: id,
                        host: peer_host.clone(),
                        instance: peer_instance,
                        seq,
                        terminal,
                        action,
                        epoch,
                    },
                    &guard,
                ) {
                    // Full, or the credential epoch of this connection is over (counted by the queue).
                    Some(InputOutcome::Refused)
                } else {
                    None
                };
                if let Some(outcome) = early {
                    shared.queue_control(PublishCmd::InputResult { seq, outcome });
                }
            }
            Some(other) => {
                tracing::debug!(
                    "mirror: unexpected {} frame from a subscriber",
                    other.kind_name()
                );
                break;
            }
            None => break,
        }
    }
}

/// #479: the publisher's side of `FitSlots`.
impl MirrorPublishers {
    /// Stores a `Fit` and wakes the UI thread; `false` when the connection's credential epoch is over. The stale check
    /// and the insert are one critical section under the `fits` lock, as in `push_input`.
    pub(crate) fn push_fit(&self, slot: FitSlot, guard: &ProjectGuard) -> bool {
        let terminal = slot.target.map(|t| t.terminal);
        {
            let mut fits = lock(&self.fits);
            if guard.is_stale() {
                return false;
            }
            fits.put(slot);
        }
        // Sharing may have stopped since the caller looked: `set_sharing` removes the terminal before it drops the
        // fits, so either this sees it gone or that drop comes after the insert above.
        if let Some(id) = terminal.filter(|id| !self.is_sharing(id)) {
            lock(&self.fits).drop_terminal(&id);
        }
        (self.wake)();
        true
    }

    pub(crate) fn take_fits(&self, now: Instant) -> Vec<FitSlot> {
        lock(&self.fits).take(now)
    }

    /// Applies `change` to the slots and wakes the UI thread when it took a terminal from one.
    pub(super) fn clear_fits(&self, change: impl FnOnce(&mut FitSlots)) {
        let cleared = {
            let mut fits = lock(&self.fits);
            let before = fits.targeted();
            change(&mut fits);
            fits.targeted() != before
        };
        if cleared {
            (self.wake)();
        }
    }

    /// Removes the subscriber `id`. Its instance's slot is marked lost when no other subscriber of that instance is
    /// registered, unless a newer connection has stored a fit since this looked.
    pub(super) fn unregister(&self, id: u64) {
        let instance = lock(&self.inner)
            .subs
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.instance);
        // Not in the table: a newer connection of the instance replaced this one.
        let Some(instance) = instance else {
            return;
        };
        let stamp = lock(&self.fits).stamp(&instance);
        let gone = {
            let mut table = lock(&self.inner);
            table.subs.retain(|s| s.id != id);
            !table.subs.iter().any(|s| s.instance == instance)
        };
        if !gone || stamp.is_none() {
            return;
        }
        let marked = {
            let mut fits = lock(&self.fits);
            let unchanged = fits.stamp(&instance) == stamp;
            if unchanged {
                fits.lost(&instance, Instant::now());
            }
            unchanged
        };
        if marked {
            (self.wake)();
        }
    }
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
pub(super) fn coalesce_screens(batch: Vec<PublishCmd>) -> Vec<PublishCmd> {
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

/// The list frame for a peer that does (`wait_kinds`) or does not read `TerminalsV2`.
fn list_frame(all: Vec<TerminalState>, kinds: WaitKinds, wait_kinds: bool) -> MirrorFrame {
    if wait_kinds {
        MirrorFrame::TerminalsV2 { all, kinds }
    } else {
        MirrorFrame::Terminals { all }
    }
}

/// Writes the `List` of every dirty terminal that is due (#474), each read from the record as it is written; nothing
/// is queued, so what is sent is the newest. A `Send` leaves `dirty` BEFORE the record is read: a change that races it
/// is either read now or marked again. `false` when a write failed.
fn flush_lists(
    shared: &Shared,
    wants: &Mutex<HashSet<TerminalUuid>>,
    publishers: &MirrorPublishers,
    listed: &HashSet<TerminalUuid>,
    mut send: impl FnMut(&MirrorFrame) -> bool,
) -> bool {
    let marked: Vec<TerminalUuid> = lock(&shared.dirty).iter().copied().collect();
    for id in marked {
        let sharing = publishers.is_sharing(&id);
        let turn = {
            // Held until the mark is gone: a `Wants` that adds `id` meanwhile waits here and marks it again
            // afterwards, so a `Forget` can never take that newer mark with it.
            let wants = lock(wants);
            let turn = list_turn(wants.contains(&id), sharing, listed.contains(&id));
            if turn != ListTurn::Later {
                lock(&shared.dirty).remove(&id);
            }
            turn
        };
        if turn == ListTurn::Send {
            let list = lock(&publishers.lists).get(&id);
            if !send(&MirrorFrame::List { terminal: id, list }) {
                return false;
            }
        }
    }
    true
}

/// Waits for the reader to say the peer's `Hello` was good, then says our `Hello` and the first list (made from a
/// versioned copy of the current list, empty when there is none) and commits the slot, one sequence on this one
/// thread. After the commit the connection records its ticket, dial hint and mirror count, and everything queued is
/// sent; a `Heartbeat` after `MIRROR_HEARTBEAT` without any write. After the commit and then on every turn the lists
/// that are due are written (`flush_lists`). Every write is checked against the epoch's
/// registry first. On host shutdown it flushes what is already queued (the farewell list) and ends.
fn write_loop(
    w: Writer,
    stream: &mut TcpStream,
    frames: &mut FrameWriter,
    rx: &Receiver<PublishCmd>,
) {
    let Writer {
        shared,
        wants,
        shutdown,
        hello,
        registry,
        mark,
        publishers,
        reservation,
        hello_rx,
        commit_tx,
        guard,
        net,
        who,
        ticket,
    } = w;
    // Nothing is said before the peer's `Hello` is in (a refused peer drops the sender).
    let Ok(info) = hello_rx.recv() else {
        return;
    };
    let mut send = |stream: &mut TcpStream, f: &MirrorFrame| {
        registry.current(mark) && frames.write(stream, &f.encode()).is_ok()
    };
    if !send(stream, &hello) {
        return;
    }
    // Stored before the first list is framed so the writer frames every list for this peer.
    shared.wait_kinds.store(info.wait_kinds, Ordering::Release);
    // Before the commit: only a committed subscriber is marked, and this decides whether it is.
    shared.lists_ok.store(info.lists, Ordering::Release);
    let (version, all, kinds) = publishers.list_copy();
    // #474: the terminals the peer was last told share their screen; a `List` is only sent for one of these.
    let mut listed: HashSet<TerminalUuid> = all
        .iter()
        .filter(|s| s.shares_screen)
        .map(|s| s.id)
        .collect();
    if !send(stream, &list_frame(all, kinds, info.wait_kinds)) {
        return;
    }
    if !publishers.commit(reservation, version, &shared, &wants) {
        tracing::debug!("mirror: a newer connection of the instance replaced this one");
        return;
    }
    // The epoch may have been cut over since the last write: the guard may already belong to the host that replaced
    // this one, and the peer bound its ticket to the old instance, so a stale commit records nothing (spec 5.2, 5.7).
    if !registry.current(mark) {
        return;
    }
    *lock(&shared.alive) = Some(record_commit(&guard, &*net, who, info.listen_port, ticket));
    // #154: the list sent is the one last published while anyone watched; Phase A publishes the current one.
    (publishers.wake)();
    if commit_tx.send(()).is_err() {
        return;
    }
    let mut last_write = Instant::now();
    let mut last_sent: HashMap<TerminalUuid, Sent> = HashMap::new();
    while !shared.is_closed() {
        // On host shutdown only what is queued is flushed (the farewell), never a list.
        let stopping = shutdown.load(Ordering::Relaxed);
        let send_list = |f: &MirrorFrame| {
            let sent = send(stream, f);
            if sent {
                last_write = Instant::now();
            }
            sent
        };
        if !stopping && !flush_lists(&shared, &wants, &publishers, &listed, send_list) {
            return;
        }
        let first = if stopping {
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
        for cmd in take_batch(first, rx, &shared) {
            let frame = match cmd {
                PublishCmd::Close => return,
                PublishCmd::Lists => {
                    shared.lists_queued.store(false, Ordering::Release);
                    None
                }
                PublishCmd::Terminals { all, kinds } => {
                    let sharing: HashSet<TerminalUuid> = all
                        .iter()
                        .filter(|s| s.shares_screen)
                        .map(|s| s.id)
                        .collect();
                    // #474: as at `Gone`: the peer drops its list when a terminal stops sharing, and one written while
                    // this was still queued went with it, so it is owed again once the terminal shares.
                    for id in listed.difference(&sharing) {
                        shared.mark_list(*id);
                    }
                    listed = sharing;
                    let wait_kinds = shared.wait_kinds.load(Ordering::Acquire);
                    Some(list_frame(all, kinds, wait_kinds))
                }
                PublishCmd::Gone(terminal) => {
                    last_sent.remove(&terminal);
                    listed.remove(&terminal);
                    // #474: the peer drops its list at `Gone`, and one written while this was still queued went
                    // with it, so it is owed again should the terminal be listed again.
                    shared.mark_list(terminal);
                    Some(MirrorFrame::Gone { terminal })
                }
                PublishCmd::Screen(snap) => screen_frame(&snap, &wants, &mut last_sent),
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
#[path = "mirror_publish_serve_tests.rs"]
mod tests;
