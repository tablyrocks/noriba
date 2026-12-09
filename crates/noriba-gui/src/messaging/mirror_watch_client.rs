//! The per-peer client of the mirror watcher: one connection, its reader and
//! writer (split out of `mirror_watch.rs`).

use std::collections::{HashMap, HashSet};
use std::net::{Shutdown, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Instant;

use noriba_messaging::cpace::CI_LAN;
use noriba_messaging::handshake::{Endpoints, HandshakeError, Kind, OfferPlan, initiate};
use noriba_messaging::mirror::{
    FrameReader, FrameWriter, MIRROR_VERSION, MirrorFrame, TerminalState, TerminalUuid, WaitKinds,
    apply_screen, supports_input, supports_seen,
};
use noriba_messaging::net::DeadlineStream;
use noriba_terminal::Row;

use crate::messaging::mirror_outbox::{Conn, QueuedInput};
use crate::messaging::mirror_publish::{MIRROR_HEARTBEAT, MIRROR_STALE, hello_frame};

use super::{
    ClientCtx, ClientEnd, Flags, HANDSHAKE_BUDGET, HELLO_WAIT, InboxEvent, MAX_SCREENS_PER_PEER,
    MAX_TERMINALS_PER_PEER, PeerKey, ReadFail, ScreenUpdate, Shared, WRITE_TIMEOUT, WRITER_TURN,
    clamp_cursor, clean_host, clean_version, connect_any, end_session, is_timeout_kind, lock,
    read_frame, report_stale,
};

pub(super) fn run_client(ctx: ClientCtx) -> ClientEnd {
    let Some(stream) = connect_any(&ctx.addrs, &ctx.flags) else {
        return ClientEnd::Unreachable;
    };
    // The endpoints come from the very socket the handshake runs on, the dialling side's view.
    let Ok(ends) = Endpoints::of_initiator(&stream) else {
        return ClientEnd::Unreachable;
    };
    let mut deadline = DeadlineStream::new(stream, Instant::now() + HANDSHAKE_BUDGET);
    // A bare try on the guard's send budget (tickets first arrive with Task 21b); no expected peer, the
    // `Hello` is checked below. With no budget no connection is made, and the address waits its backoff.
    let Some(lease) = ctx.guard.try_send_lease() else {
        return ClientEnd::Unreachable;
    };
    let session = match initiate(
        &mut deadline,
        ends,
        &ctx.key,
        CI_LAN,
        Kind::Mirror,
        ctx.own_instance,
        None,
        OfferPlan::Bare(lease),
        &ctx.guard,
    ) {
        Ok(s) => s,
        Err(f) => {
            return match f.error {
                HandshakeError::Io(k) if is_timeout_kind(k) => ClientEnd::Unreachable,
                HandshakeError::SelfPeer => ClientEnd::SelfPeer,
                _ => ClientEnd::Rejected,
            };
        }
    };
    let peer_instance = session.peer_instance;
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
    let mut writer: FrameWriter = session.send;
    let mut reader: FrameReader = session.recv;

    let hello = hello_frame(ctx.own_instance, ctx.hostname.clone(), ctx.listen_port);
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
            ..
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
    // The handshake authenticated `peer_instance`; a `Hello` naming another one is not this peer.
    if peer.instance != peer_instance {
        return ClientEnd::Rejected;
    }
    if read_stream.set_read_timeout(Some(MIRROR_STALE)).is_err() {
        return ClientEnd::Unreachable;
    }
    *lock(&ctx.seen) = Some(peer.clone());
    ctx.shared.heard(&peer);
    // Registered before the UI hears `Hello`, so an input sent on seeing it is queued.
    let conn = ctx.shared.outbox.open(
        &peer,
        supports_input(&app_version),
        supports_seen(&app_version),
    );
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

    read_loop(&mut reader, &mut read_stream, &ctx, &peer, &conn);

    ended.store(true, Ordering::Release);
    let _ = ctl.shutdown(Shutdown::Both);
    conn.shut();
    let _ = writer_thread.join();
    end_session(&ctx.shared, peer, &conn);
    ClientEnd::Ended { hello: true }
}

/// An endpoint whose records left the table last spoke to `peer`: the UI
/// hears `PeerGone`, unless a connection on another endpoint holds the same
/// peer process now (#249: its TXT host changed while its instance and port
/// stayed, so it shows up under a new endpoint key).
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
fn read_loop(
    reader: &mut FrameReader,
    stream: &mut TcpStream,
    ctx: &ClientCtx,
    peer: &PeerKey,
    conn: &Arc<Conn>,
) {
    let mut current: HashMap<TerminalUuid, Vec<Row>> = HashMap::new();
    let mut known: HashSet<TerminalUuid> = HashSet::new();
    while !ctx.flags.raised() {
        let frame = match read_frame(reader, stream) {
            Ok(f) => f,
            Err(ReadFail::Timeout) => {
                report_stale(&ctx.shared, peer, conn);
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
            | MirrorFrame::Input { .. }
            | MirrorFrame::Seen { .. } => {}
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
        let idle = last_write.elapsed() >= MIRROR_HEARTBEAT;
        if let Some(frame) = next_frame(conn, wanted, &mut last_sent, idle) {
            if writer.write(&mut stream, &frame.encode()).is_err() {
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
    if let Some(list) = wanted.filter(|list| last_sent.as_ref() != Some(list)) {
        *last_sent = Some(list.clone());
        return Some(MirrorFrame::Wants { terminals: list });
    }
    if let Some((terminal, epoch)) = conn.pop_seen() {
        return Some(MirrorFrame::Seen { terminal, epoch });
    }
    idle.then_some(MirrorFrame::Heartbeat)
}
