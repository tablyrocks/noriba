//! The per-subscriber serving of the mirror publisher: its reader and writer
//! threads and the frames they build (split out of `mirror_publish.rs`).

use std::collections::{HashMap, HashSet};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use noriba_messaging::handshake::Session;
use noriba_messaging::mirror::{
    FrameReader, FrameWriter, InputAction, InputOutcome, MIRROR_VERSION, MirrorFrame, TerminalUuid,
    WireCursor, diff_rows, supports_wait_kind,
};
use noriba_terminal::Row;

use crate::messaging::mirror_watch::clean_host;
use crate::messaging::remote_input::{IncomingInput, IncomingSeen, InputRateLimit};

use super::{
    HELLO_WAIT, MIRROR_HEARTBEAT, MIRROR_STALE, MirrorPublishers, MirrorSlot, PublishCmd,
    QUEUE_DEPTH, ScreenSnapshot, Shared, WRITE_TIMEOUT, WRITER_TURN, lock,
};

/// Starts the two threads of one subscriber and returns at once.
pub(super) fn serve_subscriber(
    stream: TcpStream,
    session: Session,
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
    // The frame halves and the authenticated peer instance come from the handshake; the `Hello` has to agree.
    let Session {
        send: frame_writer,
        recv: frame_reader,
        peer_instance,
        ..
    } = session;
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
        let mut frames = frame_writer;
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
        let mut frames = frame_reader;
        let publishers = publishers.clone();
        thread::Builder::new()
            .name("noriba-mirror-pub-rx".into())
            .spawn(move || {
                let id = read_loop(
                    &mut stream,
                    &mut frames,
                    (our_instance, peer_instance),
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
    (our_instance, peer_instance): ([u8; 16], [u8; 16]),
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
        } if v == MIRROR_VERSION && instance != our_instance && instance == peer_instance => (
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
