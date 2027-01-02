//! The per-peer client of the mirror watcher: one authenticated connection, its claim in the roster, its
//! reader and writer (split out of `mirror_watch.rs`).

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use noriba_messaging::handshake::{InstanceId, PendingTicket, Session};
use noriba_messaging::mirror::{
    FrameReader, FrameWriter, MIRROR_VERSION, MirrorFrame, TerminalState, TerminalUuid, WaitKinds,
    apply_screen, supports_fit, supports_input, supports_seen,
};
use noriba_terminal::Row;

use crate::messaging::mirror_lists::checked_list;
use crate::messaging::mirror_outbox::{Conn, QueuedInput};
use crate::messaging::mirror_publish::{MIRROR_HEARTBEAT, MIRROR_STALE, hello_frame};
use crate::messaging::registry::Registry;

use super::mirror_watch_dial::DialEnd;
use super::{
    ClientCtx, Flags, InboxEvent, MAX_SCREENS_PER_PEER, MAX_TERMINALS_PER_PEER, PeerKey,
    RECONNECT_DELAY, ReadFail, ScreenUpdate, Shared, WRITE_TIMEOUT, WRITER_TURN, clamp_cursor,
    clean_host, clean_version, end_session, lock, read_frame, report_stale,
};
use crate::messaging::watch_targets::Dial;

/// An authenticated connection that has not yet said `Hello`: the stream, what the handshake handed back and the
/// mark its registration carries.
pub(super) struct Connected {
    pub(super) stream: TcpStream,
    pub(super) session: Session,
    pub(super) mark: u64,
}

/// What a session holds in the project's state while it lives: the roster claim, the instance's `live` mark in
/// the candidate table, the live-session count and, once the first list arrived, the mirror-alive count of the
/// guard. Dropping it undoes all of it (also when the session thread unwinds).
struct Roster<'a> {
    ctx: &'a ClientCtx,
    peer: InstanceId,
    session: u64,
    epoch: u64,
    addr: SocketAddrV4,
    ip: Ipv4Addr,
    /// The ticket of this connection, installed only once the peer's `Hello` and first list were read.
    ticket: Option<PendingTicket>,
    first_deadline: Instant,
    listed: bool,
    alive: bool,
}

impl Roster<'_> {
    /// A terminal list from the peer: the roster takes it (`false`: this session is no longer the roster's
    /// current one, so the connection must close). The first one makes the session usable and only then are
    /// the ticket installed, the address recorded as the peer's verified listener and the mirror counted alive
    /// (the peer finished CPace and spoke, so it holds the same ticket).
    fn on_list(&mut self, all: &[TerminalState]) -> bool {
        let list = all
            .iter()
            .take(MAX_TERMINALS_PER_PEER)
            .map(|t| (t.id, t.role.clone()))
            .collect();
        if !self
            .ctx
            .parts
            .directory
            .set_terminals(self.peer, self.session, list)
        {
            return false;
        }
        if !self.listed {
            self.listed = true;
            let guard = &self.ctx.parts.guard;
            if let Some(ticket) = self.ticket.take() {
                guard.install_ticket(ticket);
            }
            guard.record_verified_listener(self.epoch, self.peer, self.addr);
            guard.mirror_alive(self.epoch, self.peer, self.ip, true);
            self.alive = true;
        }
        true
    }
}

impl Drop for Roster<'_> {
    fn drop(&mut self) {
        let ctx = self.ctx;
        ctx.parts.directory.end(self.peer, self.session);
        // Queues the address for the lookup thread to re-ask; cheap and non-blocking (#375).
        ctx.parts.named.session_lost(self.addr);
        if self.alive {
            ctx.parts
                .guard
                .mirror_alive(self.epoch, self.peer, self.ip, false);
        }
    }
}

/// The instance's `live` mark in the candidate table and the live-session count: they outlast the roster row by
/// the reconnect pause, so the peer is not dialled again at once.
struct LiveMark<'a> {
    ctx: &'a ClientCtx,
    peer: InstanceId,
}

impl Drop for LiveMark<'_> {
    fn drop(&mut self) {
        lock(&self.ctx.targets).set_live(self.peer, false);
        self.ctx.live.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Waits `d`, ending early when a stop flag is raised.
fn pause(flags: &Flags, d: Duration) {
    let end = Instant::now() + d;
    while !flags.raised() && Instant::now() < end {
        thread::sleep(Duration::from_millis(50).min(d));
    }
}

/// The session after the handshake: claim the peer in the roster, say our `Hello`, take theirs, and follow the
/// connection until it ends. `dial` (its connecting slots) is released as soon as the peer's `Hello` is in.
pub(super) fn run_session(
    ctx: &ClientCtx,
    connected: Connected,
    dial: Dial,
    addr: SocketAddrV4,
    epoch: u64,
    deadline: Instant,
) -> DialEnd {
    let Connected {
        stream,
        session,
        mark,
    } = connected;
    let Session {
        send: mut writer,
        recv: mut reader,
        peer_instance,
        ticket,
        ..
    } = session;
    let ip = match stream.peer_addr() {
        Ok(SocketAddr::V4(a)) => *a.ip(),
        _ => *addr.ip(),
    };
    // The claim comes before our `Hello`: a second connection to an instance that already has one is closed
    // without a word, and its address is remembered as that instance's other one while it lives. The `live`
    // mark and the claim are made under one hold of the table, so a racing second dial sees both.
    let session_no = {
        let mut targets = lock(&ctx.targets);
        match ctx.parts.directory.claim_in(epoch, peer_instance, addr, "") {
            Ok(n) => {
                targets.set_live(peer_instance, true);
                // An mDNS-only address names no instance, so the session's own address is remembered too.
                targets.remember_other_address(addr, peer_instance);
                n
            }
            Err(_) => {
                // An address that cannot be remembered (the table does not know the instance as live) gets the
                // silent backoff, so no inconsistency can turn into a dial loop.
                if !targets.remember_other_address(addr, peer_instance) {
                    targets.on_silent(addr, Instant::now());
                }
                let _ = stream.shutdown(Shutdown::Both);
                return DialEnd::AlreadyConnected;
            }
        }
    };
    ctx.live.fetch_add(1, Ordering::AcqRel);
    let _live = LiveMark {
        ctx,
        peer: peer_instance,
    };
    let mut roster = Roster {
        ctx,
        peer: peer_instance,
        session: session_no,
        epoch,
        addr,
        ip,
        ticket,
        first_deadline: Instant::now(),
        listed: false,
        alive: false,
    };

    let setup = (|| -> std::io::Result<_> {
        stream.set_nodelay(true).ok();
        stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
        Ok((stream.try_clone()?, stream.try_clone()?))
    })();
    let Ok((mut write_stream, ctl)) = setup else {
        return DialEnd::Unreachable;
    };
    let mut read_stream = stream;

    // A write of the old credential never starts once the epoch's registry has moved on.
    if !ctx.parts.registry.current(mark) {
        return DialEnd::Cancelled;
    }
    let hello = hello_frame(ctx.own_instance, ctx.hostname.clone(), ctx.listen_port);
    if writer.write(&mut write_stream, &hello.encode()).is_err() {
        return DialEnd::Unreachable;
    }
    let left = deadline
        .saturating_duration_since(Instant::now())
        .max(Duration::from_millis(1));
    if read_stream.set_read_timeout(Some(left)).is_err() {
        return DialEnd::Unreachable;
    }
    let (peer, host, os, app_version) = match read_frame(&mut reader, &mut read_stream) {
        Ok(MirrorFrame::Hello {
            v,
            instance,
            host,
            os,
            app_version,
            ..
        }) if v == MIRROR_VERSION => (
            PeerKey { instance },
            clean_host(&host),
            os,
            clean_version(&app_version),
        ),
        Err(ReadFail::Timeout | ReadFail::Closed) => return DialEnd::Unreachable,
        Ok(other) => {
            tracing::debug!(
                "mirror: a {} frame came where the peer's Hello was due",
                other.kind_name()
            );
            return DialEnd::Rejected;
        }
        Err(ReadFail::Invalid) => return DialEnd::Rejected,
    };
    if peer.instance == ctx.own_instance {
        return DialEnd::SelfPeer;
    }
    // The handshake authenticated `peer_instance`; a `Hello` naming another one is not this peer.
    if peer.instance != peer_instance {
        return DialEnd::Rejected;
    }
    // Connecting ends at the `Hello`: the slots go back, the first list may take longer.
    drop(dial);
    ctx.parts
        .directory
        .set_host(peer_instance, session_no, &host);
    roster.first_deadline = Instant::now() + ctx.timings.first_list_wait;
    ctx.shared.heard(&peer);
    // Registered before the UI hears `Hello`, so an input sent on seeing it is queued.
    let conn = ctx.shared.outbox.open(
        &peer,
        supports_input(&app_version),
        supports_seen(&app_version),
        supports_fit(&app_version),
    );
    ctx.shared.push(InboxEvent::Hello {
        peer: peer.clone(),
        host,
        os,
        app_version,
    });

    let ended = Arc::new(AtomicBool::new(false));
    let registry = ctx.parts.registry.clone();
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
                    registry: &registry,
                    mark,
                };
                write_loop(write_stream, writer, ctl, &tx)
            })
    }) {
        Ok(Ok(handle)) => handle,
        _ => {
            let _ = ctl.shutdown(Shutdown::Both);
            end_session(&ctx.shared, peer, &conn);
            return DialEnd::Over;
        }
    };

    let never_listed = read_loop(
        &mut reader,
        &mut read_stream,
        ctx,
        &peer,
        &conn,
        &mut roster,
    );

    ended.store(true, Ordering::Release);
    let _ = ctl.shutdown(Shutdown::Both);
    conn.shut();
    let _ = writer_thread.join();
    end_session(&ctx.shared, peer, &conn);
    // The roster row ends with the connection (Stale, the claim released); only the next dial waits: a session
    // that had got going is not dialled again for a moment, and one that never listed waits a fixed 5 s per
    // reconnect, so a peer that closes at once or never lists is not hammered.
    drop(roster);
    pause(&ctx.flags, RECONNECT_DELAY);
    if never_listed {
        DialEnd::Silent
    } else {
        DialEnd::Over
    }
}

/// A terminal list arrived: the roster takes it (`false`: close the connection). From the first one on, silence is
/// judged by `MIRROR_STALE`.
fn accept_list(roster: &mut Roster, stream: &TcpStream, all: &[TerminalState]) -> bool {
    let first = !roster.listed;
    if !roster.on_list(all) {
        return false;
    }
    !first || stream.set_read_timeout(Some(MIRROR_STALE)).is_ok()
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
    ctx.shared.retain_lists(peer, known);
    ctx.shared.push(InboxEvent::Terminals {
        peer: peer.clone(),
        all,
        kinds,
    });
}

/// Follows the peer's frames until anything fails, the peer goes silent for
/// `MIRROR_STALE`, the roster no longer holds this session, the first terminal
/// list does not come within `first_list_wait` of the peer's `Hello` (a
/// heartbeat does not count) or a stop flag is raised.
///
/// Returns `true` when it ended because the first list did not come in time.
///
/// A `Screen` is applied only for a terminal the peer listed (`Terminals`,
/// minus `Gone`), so a passcode holder cannot make this side build grids for
/// made-up ids.
fn read_loop(
    reader: &mut FrameReader,
    stream: &mut TcpStream,
    ctx: &ClientCtx,
    peer: &PeerKey,
    conn: &Arc<Conn>,
    roster: &mut Roster,
) -> bool {
    let mut current: HashMap<TerminalUuid, Vec<Row>> = HashMap::new();
    let mut known: HashSet<TerminalUuid> = HashSet::new();
    while !ctx.flags.raised() {
        if !roster.listed {
            let left = roster
                .first_deadline
                .saturating_duration_since(Instant::now());
            if left.is_zero() {
                tracing::debug!("mirror: no first terminal list in time, closing");
                return true;
            }
            let wait = left.min(MIRROR_STALE).max(Duration::from_millis(1));
            if stream.set_read_timeout(Some(wait)).is_err() {
                return false;
            }
        }
        let frame = match read_frame(reader, stream) {
            Ok(f) => f,
            // Before the first list the deadline above decides; a timeout that is not it just loops.
            Err(ReadFail::Timeout) if !roster.listed => continue,
            Err(ReadFail::Timeout) => {
                report_stale(&ctx.shared, peer, conn);
                return false;
            }
            Err(_) => return false,
        };
        ctx.shared.heard(peer);
        match frame {
            MirrorFrame::Terminals { all } => {
                if !accept_list(roster, stream, &all) {
                    return false;
                }
                apply_terminal_list(ctx, peer, all, Vec::new(), &mut known, &mut current);
            }
            MirrorFrame::TerminalsV2 { all, kinds } => {
                if !accept_list(roster, stream, &all) {
                    return false;
                }
                apply_terminal_list(ctx, peer, all, kinds, &mut known, &mut current);
            }
            MirrorFrame::Gone { terminal } => {
                ctx.parts
                    .directory
                    .gone(roster.peer, roster.session, terminal);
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
            MirrorFrame::Heartbeat => {}
            // The peer's input: taken only for a terminal it listed (wanted or not), and only whole.
            MirrorFrame::List { terminal, list } => {
                if !known.contains(&terminal) {
                    continue;
                }
                let sent = list.is_some();
                let checked = list.and_then(checked_list);
                if sent && checked.is_none() {
                    tracing::debug!("mirror: a List frame failed the checks");
                }
                ctx.shared.put_list(peer, terminal, checked);
            }
            // Frames only a watcher sends: logged by name, never by content (spec 5.3).
            other @ (MirrorFrame::Hello { .. }
            | MirrorFrame::Wants { .. }
            | MirrorFrame::Input { .. }
            | MirrorFrame::Seen { .. }
            | MirrorFrame::Fit { .. }) => {
                tracing::debug!(
                    "mirror: unexpected {} frame from the peer",
                    other.kind_name()
                );
            }
        }
    }
    false
}

/// What the writer thread of one connection borrows.
pub(super) struct TxCtx<'a> {
    pub(super) shared: &'a Shared,
    pub(super) peer: &'a PeerKey,
    pub(super) conn: &'a Conn,
    pub(super) flags: &'a Flags,
    pub(super) ended: &'a AtomicBool,
    /// The credential epoch's registry and the mark this transport registered under: checked before every write.
    pub(super) registry: &'a Registry,
    pub(super) mark: u64,
}

/// What one connection has sent of what the UI wants.
#[derive(Default)]
pub(super) struct Sent {
    pub(super) wants: Option<Vec<TerminalUuid>>,
    /// `DesiredFit::rev` of the last fit handled.
    fit_rev: u64,
    /// This connection has sent a target, so "no target" has something to release.
    fit_target: bool,
}

/// The next `Wants` or `Fit` the connection owes the peer, in that order: the host takes a fit only for a
/// wanted terminal, and both go before an input (#479).
pub(super) fn setup_frame(
    shared: &Shared,
    peer: &PeerKey,
    conn: &Conn,
    sent: &mut Sent,
) -> Option<MirrorFrame> {
    // The fit is read first: the UI sets `Wants` before it, so the list read after it is at least as new.
    let fit = lock(&shared.desired_fits).get(peer).copied();
    let wanted = lock(&shared.desired).get(peer).cloned();
    if let Some(frame) = wants_frame(wanted, &mut sent.wants) {
        return Some(frame);
    }
    let fit = fit.filter(|fit| conn.supports_fit() && fit.rev != sent.fit_rev)?;
    sent.fit_rev = fit.rev;
    if fit.target.is_none() && !sent.fit_target {
        return None;
    }
    sent.fit_target = fit.target.is_some();
    Some(MirrorFrame::Fit {
        target: fit.target,
        operated: fit.operated,
    })
}

fn wants_frame(
    wanted: Option<Vec<TerminalUuid>>,
    last_sent: &mut Option<Vec<TerminalUuid>>,
) -> Option<MirrorFrame> {
    let list = wanted.filter(|list| last_sent.as_ref() != Some(list))?;
    *last_sent = Some(list.clone());
    Some(MirrorFrame::Wants { terminals: list })
}

/// Writes one frame; `false` ends the connection. Never a write of an old credential: checked right before
/// the bytes go out.
fn write_frame(
    stream: &mut TcpStream,
    writer: &mut FrameWriter,
    tx: &TxCtx,
    frame: &MirrorFrame,
    sent: &Sent,
) -> bool {
    if !tx.registry.current(tx.mark) || writer.write(stream, &frame.encode()).is_err() {
        return false;
    }
    if matches!(frame, MirrorFrame::Fit { .. }) {
        tx.shared.fit_written(tx.peer, sent.fit_rev);
    }
    true
}

/// Sends queued `Input` frames first (the thread sleeps on the connection's
/// queue, so one leaves at once), each after the `Wants` and `Fit` it depends
/// on; then a changed `Wants` or `Fit`, else a `Heartbeat` when idle. Ends
/// the connection on any failure.
pub(super) fn write_loop(
    mut stream: TcpStream,
    mut writer: FrameWriter,
    ctl: TcpStream,
    tx: &TxCtx,
) {
    let TxCtx {
        shared,
        peer,
        conn,
        flags,
        ended,
        ..
    } = *tx;
    let mut sent = Sent::default();
    let mut last_write = Instant::now();
    'writing: while !ended.load(Ordering::Acquire) && !flags.raised() {
        if let Some(QueuedInput {
            seq,
            terminal,
            action,
        }) = conn.pop()
        {
            // The UI set these before it queued the input.
            while let Some(frame) = setup_frame(shared, peer, conn, &mut sent) {
                if !write_frame(&mut stream, &mut writer, tx, &frame, &sent) {
                    conn.mark_lost(seq);
                    break 'writing;
                }
            }
            let frame = MirrorFrame::Input {
                seq,
                terminal,
                action,
            };
            if !write_frame(&mut stream, &mut writer, tx, &frame, &sent) {
                conn.mark_lost(seq);
                break;
            }
            last_write = Instant::now();
            continue;
        }
        let idle = last_write.elapsed() >= MIRROR_HEARTBEAT;
        let setup = setup_frame(shared, peer, conn, &mut sent);
        if let Some(frame) = setup.or_else(|| next_frame(conn, None, &mut sent.wants, idle)) {
            if !write_frame(&mut stream, &mut writer, tx, &frame, &sent) {
                break;
            }
            last_write = Instant::now();
            continue;
        }
        conn.wait(WRITER_TURN);
    }
    // Wakes the reader, whichever side ended first.
    let _ = ctl.shutdown(Shutdown::Both);
}

/// The next frame after the queued inputs: a `Wants` when the UI's list
/// differs from the last one sent (#155: a `Seen` queued in the same turn is
/// only valid for a wanted terminal), then a queued `Seen`, else a `Heartbeat` when `idle`.
pub(super) fn next_frame(
    conn: &Conn,
    wanted: Option<Vec<TerminalUuid>>,
    last_sent: &mut Option<Vec<TerminalUuid>>,
    idle: bool,
) -> Option<MirrorFrame> {
    if let Some(frame) = wants_frame(wanted, last_sent) {
        return Some(frame);
    }
    if let Some((terminal, epoch)) = conn.pop_seen() {
        return Some(MirrorFrame::Seen { terminal, epoch });
    }
    idle.then_some(MirrorFrame::Heartbeat)
}
