//! Watching side of terminal mirroring (#87): one thread follows the candidate addresses of the peers
//! (`WatchTargets`: the roster, the guard's verified listeners and dial hints, mDNS) and runs a dial thread per
//! `Dial` it hands out; the dial thread connects through `dial_lan`, offers its tickets newest used first and
//! then one bare try, and runs the session that results. Sessions fill a `RemoteInbox` that the UI thread
//! drains. Nothing here blocks the UI thread: every push is a short lock plus a `wake()`.
//!
//! Per connected peer two threads run: the dial thread reads frames, and a writer thread sends heartbeats,
//! `Wants` and `Fit`. Every thread polls the stop flags, so a host shutdown or `stop()` ends them within one turn (a
//! read blocked on the socket is woken by shutting the socket down, which a credential-epoch cutover does too).
//! An mDNS Goodbye changes nothing about a live session (spec 5.4).

use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::net::{SocketAddrV4, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::lookup::Tag;
use noriba_messaging::mirror::{
    FitTarget, FrameReader, HostOs, InputAction, InputOutcome, MirrorFrame, TerminalState,
    TerminalUuid, WaitKinds, WireCursor,
};
use noriba_messaging::peers::PeerTable;
use noriba_pty::WakeFn;
use noriba_terminal::Row;

use super::host_parts::HostParts;
use super::mirror_fits::DesiredFit;
use super::mirror_lists::RemoteList;
use super::mirror_outbox::{Conn, Outbox, QueuedInput};
use super::watch_targets::{LocalPc, WatchTargets};

#[path = "mirror_watch_client.rs"]
mod mirror_watch_client;
#[path = "mirror_watch_dial.rs"]
mod mirror_watch_dial;
#[cfg(test)]
use mirror_watch_client::{Sent, next_frame, setup_frame};
use mirror_watch_dial::run_dial;

/// Waits before the next attempt at an address that could not be reached.
pub const BACKOFF: [Duration; 4] = [
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(20),
    Duration::from_secs(60),
];
/// A session that had reached `Hello` is not dialled again for this short pause after it ended.
const RECONNECT_DELAY: Duration = Duration::from_secs(1);
/// How often the watcher re-reads the candidate sources when nothing changed.
const WATCH_TURN: Duration = Duration::from_millis(500);
/// How often the guard's tickets and hints are swept for expiry (spec 5.2 "期限").
const GUARD_SWEEP: Duration = Duration::from_secs(60);
/// How often the watcher reads this PC's interface addresses again (for `WatchTargets::set_local`).
const LOCAL_REFRESH: Duration = Duration::from_secs(5);
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
/// Upper bound of one writer turn, so stop flags and `Wants` are noticed.
const WRITER_TURN: Duration = Duration::from_millis(100);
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

/// What the watcher hands the UI thread. `screens` and `lists` keep only the newest
/// update of each terminal; a `Terminals` event replaces an older undrained
/// one of the same peer (it is the whole list).
#[derive(Default, Debug)]
pub struct RemoteInbox {
    pub events: Vec<InboxEvent>,
    pub screens: HashMap<(PeerKey, TerminalUuid), ScreenUpdate>,
    /// The newest list of each terminal since the last drain; `None`: it has none (or sent one that failed the
    /// checks).
    pub lists: HashMap<(PeerKey, TerminalUuid), Option<RemoteList>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// State every client shares with the watcher and the UI-facing methods.
struct Shared {
    inbox: Arc<Mutex<RemoteInbox>>,
    /// What the UI wants per peer; a connection (and a reconnection) sends it.
    desired: Mutex<HashMap<PeerKey, Vec<TerminalUuid>>>,
    /// #479: the fit the UI wants per peer; the writer sends it.
    desired_fits: Mutex<HashMap<PeerKey, DesiredFit>>,
    /// Source of `DesiredFit::rev`: a number is never used twice, also not after `forget_peer`.
    fit_rev: AtomicU64,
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

    fn put_list(&self, peer: &PeerKey, terminal: TerminalUuid, list: Option<RemoteList>) {
        lock(&self.inbox)
            .lists
            .insert((peer.clone(), terminal), list);
        (self.wake)();
    }

    /// Drops `peer`'s pending lists of terminals it no longer names, so one peer never has more than
    /// `MAX_TERMINALS_PER_PEER` of them between two drains.
    fn retain_lists(&self, peer: &PeerKey, known: &HashSet<TerminalUuid>) {
        lock(&self.inbox)
            .lists
            .retain(|(p, t), _| p != peer || known.contains(t));
    }

    /// See `MirrorWatcher::set_fit`.
    fn set_fit(&self, peer: &PeerKey, target: Option<FitTarget>, operated: bool) {
        let mut fits = lock(&self.desired_fits);
        if fits.len() >= MAX_WANT_PEERS && !fits.contains_key(peer) {
            tracing::warn!("mirror: Fit refused, {MAX_WANT_PEERS} peers already named");
            return;
        }
        // One still flagged has not gone out: the same terminal keeps being a person's.
        let unsent = fits.get(peer).is_some_and(|old| {
            old.operated && old.target.map(|t| t.terminal) == target.map(|t| t.terminal)
        });
        let rev = self.fit_rev.fetch_add(1, Ordering::Relaxed) + 1;
        let operated = target.is_some() && (operated || unsent);
        fits.insert(
            peer.clone(),
            DesiredFit {
                target,
                operated,
                rev,
            },
        );
    }

    /// The fit of `rev` went out: sending it again (a reconnect) is nobody's operation.
    fn fit_written(&self, peer: &PeerKey, rev: u64) {
        if let Some(fit) = lock(&self.desired_fits).get_mut(peer)
            && fit.rev == rev
        {
            fit.operated = false;
        }
    }

    fn heard(&self, peer: &PeerKey) {
        lock(&self.last_heard).insert(peer.clone(), Instant::now());
    }

    /// Drops the pending screens and lists of `peer`, or of its one terminal `only`.
    fn drop_screens(&self, peer: &PeerKey, only: Option<TerminalUuid>) {
        let dropped = |(p, t): &(PeerKey, TerminalUuid)| p == peer && only.is_none_or(|o| o == *t);
        let mut inbox = lock(&self.inbox);
        inbox.screens.retain(|key, _| !dropped(key));
        inbox.lists.retain(|key, _| !dropped(key));
    }
}

/// The ways a watcher thread learns it must end.
#[derive(Clone)]
struct Flags {
    shutdown: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl Flags {
    fn raised(&self) -> bool {
        self.shutdown.load(Ordering::Relaxed) || self.stop.load(Ordering::Relaxed)
    }
}

/// Everything one dial thread needs.
struct ClientCtx {
    shared: Arc<Shared>,
    parts: HostParts,
    key: MasterKey,
    own_instance: [u8; 16],
    hostname: String,
    /// Our own host's listener port, announced in our `Hello`.
    listen_port: u16,
    /// The project's lookup tag, to find which name an address answered for (#375).
    tag: Tag,
    flags: Flags,
    timings: WatchTimings,
    /// The candidate table, told how each dial and session ends. Lock order: this, then the directory or the
    /// guard (the claim holds this while it calls `directory.claim`); nothing takes this while holding either.
    targets: Arc<Mutex<WatchTargets>>,
    /// Sessions that are up (between the claim and the end), for `WatchTargets::next_dials`.
    live: Arc<AtomicUsize>,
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

struct WatchCtx {
    peers: Arc<PeerTable>,
    parts: HostParts,
    key: MasterKey,
    own_instance: [u8; 16],
    hostname: String,
    listen_port: u16,
    /// The project's lookup tag: the watcher reads the hub's answers under it each turn (#375).
    tag: Tag,
    /// The credential epoch this watcher belongs to, read before its thread starts: its LAN snapshot is dropped
    /// once the credentials move on.
    epoch: u64,
    shared: Arc<Shared>,
    shutdown: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    exited: Arc<AtomicBool>,
    timings: WatchTimings,
    /// The candidate table, shared with `msg list` (read-only there: `unauthenticated_summary`).
    targets: Arc<Mutex<WatchTargets>>,
}

impl WatchCtx {
    fn stopping(&self) -> bool {
        self.shutdown.load(Ordering::Relaxed) || self.stop.load(Ordering::Relaxed)
    }

    fn spawn_dial(
        &self,
        dial: super::watch_targets::Dial,
        targets: &Arc<Mutex<WatchTargets>>,
        live: &Arc<AtomicUsize>,
    ) -> Option<JoinHandle<()>> {
        let ctx = ClientCtx {
            shared: self.shared.clone(),
            parts: self.parts.clone(),
            key: self.key.clone(),
            own_instance: self.own_instance,
            hostname: self.hostname.clone(),
            listen_port: self.listen_port,
            tag: self.tag,
            flags: Flags {
                shutdown: self.shutdown.clone(),
                stop: self.stop.clone(),
            },
            timings: self.timings,
            targets: targets.clone(),
            live: live.clone(),
        };
        // A failed spawn drops `dial` with the closure: its slots and send lease come back.
        thread::Builder::new()
            .name("noriba-mirror-client".into())
            .spawn(move || run_dial(ctx, dial))
            .map_err(|e| tracing::warn!("mirror: cannot start a client: {e}"))
            .ok()
    }

    fn run(self) {
        let targets = self.targets.clone();
        let live = Arc::new(AtomicUsize::new(0));
        let mut running: Vec<JoinHandle<()>> = Vec::new();
        let mut last_guard_sweep = Instant::now();
        let mut last_local: Option<Instant> = None;
        let epoch = self.epoch;
        while !self.stopping() {
            let seen = self.peers.generation();
            let (finished, still): (Vec<_>, Vec<_>) =
                running.into_iter().partition(|h| h.is_finished());
            running = still;
            for h in finished {
                let _ = h.join();
            }
            let now = Instant::now();
            self.parts.directory.sweep(now);
            if last_guard_sweep.elapsed() >= GUARD_SWEEP {
                self.parts.guard.sweep();
                last_guard_sweep = now;
            }
            let rows = self.parts.directory.snapshot();
            let mdns = self.peers.snapshot();
            let live_hosts: Vec<&str> = rows
                .iter()
                .filter(|r| r.live)
                .map(|r| r.host.as_str())
                .collect();
            if self.parts.lan_peers.set(
                epoch,
                super::lan_peers::lan_peers_of(
                    &mdns,
                    &self.tag,
                    &self.hostname,
                    &self.parts.outcomes.snapshot(),
                    &live_hosts,
                ),
            ) {
                (self.shared.wake)();
            }
            let named: Vec<SocketAddrV4> = self
                .parts
                .named
                .answers_for(&self.tag)
                .1
                .into_iter()
                .map(|(addr, _)| addr)
                .collect();
            // Which PC this is, for a record of a peer on it: read when the first record shows up and every
            // `LOCAL_REFRESH` after, so an idle watcher does not walk the interface table.
            let local = (!mdns.is_empty()
                && last_local.is_none_or(|at| at.elapsed() >= LOCAL_REFRESH))
            .then(|| {
                last_local = Some(now);
                LocalPc {
                    host: self.hostname.clone(),
                    listen_port: self.listen_port,
                    addrs: noriba_messaging::route::own_ip_addrs(),
                }
            });
            // The dials are chosen under the targets lock and started after it is released.
            let dials = {
                let mut t = lock(&targets);
                if let Some(local) = local {
                    t.set_local(local);
                }
                t.refresh(&rows, &self.parts.guard, &mdns, &named);
                t.next_dials(now, &self.parts.guard, live.load(Ordering::Acquire))
            };
            for dial in dials {
                if let Some(handle) = self.spawn_dial(dial, &targets, &live) {
                    running.push(handle);
                }
            }
            self.peers.wait_past(seen, WATCH_TURN);
        }
        self.exited.store(true, Ordering::Release);
    }
}

/// Follows the candidate addresses and mirrors every peer noriba process in it.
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
    /// The project's lookup tag (`noriba_messaging::lookup::tag_bytes` of its project tag).
    pub tag: Tag,
}

/// The two waits of a mirror dial, overridable so a test need not sit through them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WatchTimings {
    /// Connect, handshake and the peer's `Hello` all finish inside this (spec 5.4).
    pub connect_budget: Duration,
    /// The first terminal list must follow the peer's `Hello` this soon (spec 5.4).
    pub first_list_wait: Duration,
}

impl Default for WatchTimings {
    fn default() -> Self {
        Self {
            connect_budget: Duration::from_secs(6),
            first_list_wait: Duration::from_secs(10),
        }
    }
}

impl MirrorWatcher {
    pub fn start(
        peers: Arc<PeerTable>,
        key: MasterKey,
        own: OwnHost,
        wake: WakeFn,
        shutdown: Arc<AtomicBool>,
        parts: HostParts,
    ) -> Self {
        Self::start_with_timings(
            peers,
            key,
            own,
            wake,
            shutdown,
            parts,
            WatchTimings::default(),
        )
    }

    pub(crate) fn start_with_timings(
        peers: Arc<PeerTable>,
        key: MasterKey,
        own: OwnHost,
        wake: WakeFn,
        shutdown: Arc<AtomicBool>,
        parts: HostParts,
        timings: WatchTimings,
    ) -> Self {
        let targets = Arc::new(Mutex::new(WatchTargets::new()));
        Self::start_with_targets(peers, key, own, wake, shutdown, parts, timings, targets)
    }

    /// `start_with_timings` over a candidate table the caller keeps a handle to (the host gives it to its
    /// worker, which only reads counts from it).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn start_with_targets(
        peers: Arc<PeerTable>,
        key: MasterKey,
        own: OwnHost,
        wake: WakeFn,
        shutdown: Arc<AtomicBool>,
        parts: HostParts,
        timings: WatchTimings,
        targets: Arc<Mutex<WatchTargets>>,
    ) -> Self {
        let shared = Arc::new(Shared {
            inbox: Arc::new(Mutex::new(RemoteInbox::default())),
            desired: Mutex::new(HashMap::new()),
            desired_fits: Mutex::new(HashMap::new()),
            fit_rev: AtomicU64::new(0),
            last_heard: Mutex::new(HashMap::new()),
            outbox: Outbox::default(),
            wake,
        });
        let stop = Arc::new(AtomicBool::new(false));
        let exited = Arc::new(AtomicBool::new(false));
        let ctx = WatchCtx {
            peers,
            epoch: parts.guard.epoch(),
            parts,
            key,
            own_instance: own.instance,
            hostname: own.hostname,
            listen_port: own.listen_port,
            tag: own.tag,
            shared: shared.clone(),
            shutdown,
            stop: stop.clone(),
            exited: exited.clone(),
            timings,
            targets,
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

    /// The size `peer` is to be told (`None`: "not using any of its terminals"); the writer sends it,
    /// and again after a reconnect.
    pub fn set_fit(&self, peer: &PeerKey, target: Option<FitTarget>, operated: bool) {
        self.shared.set_fit(peer, target, operated);
    }

    /// The window lost the focus: an operated fit that has not gone out is no longer a person's.
    pub fn settle_fit(&self, peer: &PeerKey) {
        if let Some(fit) = lock(&self.shared.desired_fits).get_mut(peer) {
            fit.operated = false;
        }
    }

    /// The UI forgot `peer` (gone, expired or replaced by a new instance):
    /// drop what is kept for it, so the per-process instance keys of
    /// restarted peers never pile up against `MAX_WANT_PEERS`.
    pub fn forget_peer(&self, peer: &PeerKey) {
        lock(&self.shared.desired).remove(peer);
        lock(&self.shared.desired_fits).remove(peer);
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

    /// The fit wanted for `peer`, as `(target, operated)` (a test seam).
    #[cfg(test)]
    pub(crate) fn test_desired_fit(&self, peer: &PeerKey) -> Option<(Option<FitTarget>, bool)> {
        let fits = lock(&self.shared.desired_fits);
        fits.get(peer).map(|f| (f.target, f.operated))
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

#[cfg(test)]
#[path = "mirror_watch_dial_tests.rs"]
mod dial_tests;
#[cfg(test)]
#[path = "mirror_watch_fake.rs"]
mod fake;
#[cfg(test)]
#[path = "mirror_watch_fits_tests.rs"]
mod fits_tests;
#[cfg(test)]
#[path = "mirror_watch_lists_tests.rs"]
mod lists_tests;

#[cfg(test)]
#[path = "mirror_watch_session_tests.rs"]
mod session_tests;

#[cfg(test)]
#[path = "mirror_watch_local_tests.rs"]
mod local_tests;

#[cfg(test)]
#[path = "mirror_watch_lan_tests.rs"]
mod lan_tests;
