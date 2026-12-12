//! `msg send` over the authenticated directory (spec 5.2 offer plan, 5.4 destinations, 5.7 registry).
//!
//! Destinations are the terminals of the directory's rows (`Usable` and `Stale`), and only those: the mDNS peer
//! table makes none. A destination is dialled at its row's `addr` and nowhere else, always expecting the row's
//! instance. One destination's attempt is the offer sequence of `send_to`: the tickets of that instance (the
//! newest used one first, then newest first, four at most) each on a fresh connection, then one bare try on a
//! send lease, `NoBudget` when there is none. Every connection goes through `dial_step::run_step` (route check,
//! registry, handshake, settlement), and the body is written only while the registry still says the epoch is
//! current. A message connection installs no ticket (spec 5.2 "作るのはミラーの接続だけ") and
//! records no hint or verified listener (spec 5.4, ~296: "メッセージの接続 (hello がない) からは覚えない"); only a
//! mirror session, with its Hello and first list, makes them.

use std::net::SocketAddrV4;
#[cfg(any(test, feature = "test-support"))]
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::handshake::{HandshakeError, InstanceId, Kind, OfferPlan};
use noriba_messaging::mirror::wire::TerminalUuid;
use noriba_messaging::net::{NotSentReason, SendOutcome, payload_fits, send_over};
use noriba_messaging::protocol::{MessagePayload, WIRE_VERSION};
use noriba_messaging::route::NetView;
use noriba_pty::WakeFn;
use noriba_viewer::protocol::{TargetOutcome, TargetState};

use super::IncomingMessage;
use super::discovery_wait;
use super::net_jobs::NetContext;
use super::send_report::{Attempt, PlanReport, SendAnswer, SendFailure, SendReport};
use crate::messaging::dial_step::{BareDenied, DialEnv, Open, Step, StepFail, bare_step, run_step};
use crate::messaging::directory::{Directory, DirectoryRow};
use crate::messaging::guard::ProjectGuard;
use crate::messaging::registry::Registry;
use crate::messaging::watch_targets::WatchTargets;
use crate::viewer::ipc::REPLY_TIMEOUT;

/// Shortest `target_id` accepted as a prefix of a terminal id.
pub const ID_PREFIX_MIN: usize = 8;

/// One terminal of one directory row: where a message for it goes and whom the connection must prove.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destination {
    pub instance: InstanceId,
    pub terminal: TerminalUuid,
    pub role: String,
    pub host: String,
    pub addr: SocketAddrV4,
    pub live: bool,
    /// The generation of the data of the row this destination came from (`DirectoryRow::session`): a
    /// `WrongPeer` at a stale row removes exactly that data (`Directory::remove_on_wrong_peer`).
    pub session: u64,
}

/// The record of a destination a send already tried.
pub type TriedKey = (InstanceId, TerminalUuid, SocketAddrV4);

impl Destination {
    pub fn tried_key(&self) -> TriedKey {
        (self.instance, self.terminal, self.addr)
    }
}

/// What a selection decided besides the destinations (spec 5.4 ambiguity).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionKind {
    /// The destinations (possibly none) are the answer.
    Remote,
    /// An id names a terminal of the sender's own project host: it is that terminal's alone (`Selection::local`),
    /// no remote destination is chosen for it.
    SameNoriba,
    /// The id fits more than one terminal and nothing is chosen.
    Ambiguous,
}

/// The destinations of a send and the decision behind them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub dests: Vec<Destination>,
    /// The terminals of the sender's own project host the send reaches (spec 5.3), by UUID in a fixed order: they
    /// are delivered first in the job, into the host's incoming queue, before any network I/O.
    pub local: Vec<TerminalUuid>,
    pub kind: SelectionKind,
}

/// `select`'s destinations alone (see `select` for the rules).
pub fn select_destinations(
    rows: &[DirectoryRow],
    same_noriba: &[(TerminalUuid, String)],
    target_id: Option<&str>,
    target_role: Option<&str>,
    all: bool,
) -> Vec<Destination> {
    select(rows, same_noriba, target_id, target_role, all, &[]).dests
}

/// The destinations a send picks from the directory's rows, `live` rows before `stale` ones, then by host and
/// instance (a fixed order), and what the choice came to (spec 5.4).
///
/// `all` alone (no id, no role) is a broadcast to every terminal. `target_id` is the exact terminal UUID
/// (case-insensitive) or a prefix of at least `ID_PREFIX_MIN` characters, never a substring; `target_role` matches
/// the row's role case-insensitively (a terminal with no role never matches). A role keeps every terminal with
/// that role; `deliver_plan` then stops at the first that takes the frame.
///
/// In every selection (a role, an id, `--all` with or without either) a stale copy of a UUID that a live row
/// holds (a restarted peer's old instance) is never a candidate. `tried` are the terminals an earlier round of
/// the #40 retry already sent to: they are left out, and the live-held set is still taken from every row, so a
/// tried terminal's stale copy does not take its place.
///
/// Without `all` an id keeps one destination, and the rest is the ambiguity rule of spec 5.4, over the
/// terminals of the sender's own project host (`same_noriba`) and the rows:
/// - a full UUID of a same-noriba terminal is that terminal's (`SameNoriba`, whatever the rows hold);
/// - a live row beats a stale copy, so one live match is chosen even if stale ones fit as well;
/// - it is `Ambiguous` when two or more live matches fit, when a prefix fits a same-noriba terminal and a live
///   row, when it fits two same-noriba terminals, or when no live row fits and two or more stale ones do;
/// - a prefix that fits a same-noriba terminal alone is that terminal's.
///
/// With `all` an id keeps every remaining match.
///
/// The same-noriba terminals are chosen by the same rules as the rows: an id (a full UUID or a prefix) keeps the
/// ones it fits, a role keeps the ones that joined with it (a terminal with no role never matches), and `all` alone
/// keeps every one. They come back in `Selection::local`, sorted by UUID.
pub fn select(
    rows: &[DirectoryRow],
    same_noriba: &[(TerminalUuid, String)],
    target_id: Option<&str>,
    target_role: Option<&str>,
    all: bool,
    tried: &[TriedKey],
) -> Selection {
    let id = target_id
        .map(str::to_ascii_lowercase)
        .filter(|s| !s.is_empty());
    let mut ordered: Vec<&DirectoryRow> = rows.iter().collect();
    ordered.sort_by(|a, b| {
        b.live
            .cmp(&a.live)
            .then_with(|| a.host.cmp(&b.host))
            .then_with(|| a.instance.cmp(&b.instance))
    });
    let unfiltered: Vec<Destination> = ordered
        .into_iter()
        .flat_map(|row| {
            row.terminals.iter().map(|(terminal, role)| Destination {
                instance: row.instance,
                terminal: *terminal,
                role: role.clone(),
                host: row.host.clone(),
                addr: row.addr,
                live: row.live,
                session: row.session,
            })
        })
        .collect();
    // The UUIDs a live row holds, from every row: a terminal already tried (#40) is out of the candidates, but a
    // stale copy of it stays out too. Live over stale in every selection (spec 5.4 ~287).
    let held_live: Vec<TerminalUuid> = unfiltered
        .iter()
        .filter(|d| d.live)
        .map(|d| d.terminal)
        .collect();
    let candidates: Vec<Destination> = unfiltered
        .into_iter()
        .filter(|d| !tried.contains(&d.tried_key()))
        .filter(|d| d.live || !held_live.contains(&d.terminal))
        .collect();
    // The same-noriba terminals in a fixed order (the join table is a hash map).
    let mut same_sorted: Vec<TerminalUuid> = same_noriba.iter().map(|(t, _)| *t).collect();
    same_sorted.sort();
    let remote = |dests: Vec<Destination>, local: Vec<TerminalUuid>| Selection {
        dests,
        local,
        kind: SelectionKind::Remote,
    };
    let verdict = |kind, local: Vec<TerminalUuid>| Selection {
        dests: Vec::new(),
        local,
        kind,
    };
    if let Some(id) = id.as_deref() {
        // An id decides on its own: a role given alongside it never widens the match (the CLI refuses the
        // pair; a hand-written IPC client gets the same answer).
        let fits = |terminal: &TerminalUuid| {
            let uuid = uuid::Uuid::from_bytes(*terminal).to_string();
            uuid == id || (id.len() >= ID_PREFIX_MIN && uuid.starts_with(id))
        };
        let matches: Vec<Destination> = candidates
            .into_iter()
            .filter(|d| fits(&d.terminal))
            .collect();
        let same: Vec<TerminalUuid> = same_sorted.iter().filter(|t| fits(t)).copied().collect();
        if all {
            return remote(matches, same);
        }
        if let Some(exact) = same
            .iter()
            .find(|t| uuid::Uuid::from_bytes(**t).to_string() == id)
        {
            return verdict(SelectionKind::SameNoriba, vec![*exact]);
        }
        let (live, stale): (Vec<Destination>, Vec<Destination>) =
            matches.into_iter().partition(|d| d.live);
        if !same.is_empty() {
            return if !live.is_empty() || same.len() >= 2 {
                verdict(SelectionKind::Ambiguous, Vec::new())
            } else {
                verdict(SelectionKind::SameNoriba, same)
            };
        }
        return match (live.len(), stale.len()) {
            (1, _) => remote(live, Vec::new()),
            (0, 1) => remote(stale, Vec::new()),
            (0, 0) => remote(Vec::new(), Vec::new()),
            _ => verdict(SelectionKind::Ambiguous, Vec::new()),
        };
    }
    if let Some(role) = target_role {
        let same_role = same_noriba
            .iter()
            .filter(|(_, r)| !r.is_empty() && r.eq_ignore_ascii_case(role))
            .map(|(t, _)| *t)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        return remote(
            candidates
                .into_iter()
                .filter(|d| !d.role.is_empty() && d.role.eq_ignore_ascii_case(role))
                .collect(),
            same_role,
        );
    }
    // Everyone, only for `--all` with neither an id nor a role (an empty id is neither, and selects nobody).
    if all && target_id.is_none() {
        remote(candidates, same_sorted)
    } else {
        remote(Vec::new(), Vec::new())
    }
}

/// Per-destination connect / handshake / write timeout: the offers of one destination share it.
const CONNECT_TIMEOUT: Duration = Duration::from_millis(1500);
/// Whole-job budget, kept under `REPLY_TIMEOUT` so the answer reaches the CLI.
const JOB_BUDGET: Duration = REPLY_TIMEOUT.saturating_sub(Duration::from_millis(500));

impl Destination {
    /// A destination that only measures a payload: the same size as any real one (a hyphenated UUID target).
    fn probe() -> Self {
        Self {
            instance: [0; 16],
            terminal: [0; 16],
            role: String::new(),
            host: String::new(),
            addr: SocketAddrV4::new(std::net::Ipv4Addr::UNSPECIFIED, 0),
            live: false,
            session: 0,
        }
    }

    /// A destination that is only an address and the instance expected there (tests, probes).
    #[cfg(any(test, feature = "test-support"))]
    pub fn at(addr: SocketAddrV4, instance: InstanceId) -> Self {
        Self {
            instance,
            terminal: [0; 16],
            role: String::new(),
            host: String::new(),
            addr,
            live: true,
            session: 0,
        }
    }
}

/// One payload per destination, addressed to that terminal's exact UUID (the receiver matches nothing else) and,
/// for a role-addressed send, naming `requested_role` (the receiver checks it against the role its terminal
/// joined with).
pub fn plan_payloads(
    dests: Vec<Destination>,
    requested_role: Option<&str>,
    sender: Sender<'_>,
    message: &str,
    no_enter: bool,
) -> Vec<(Destination, MessagePayload)> {
    dests
        .into_iter()
        .map(|d| {
            let payload = payload_for(d.terminal, requested_role, sender, message, no_enter);
            (d, payload)
        })
        .collect()
}

/// The payload addressed to one terminal's exact UUID (see `plan_payloads`).
fn payload_for(
    terminal: TerminalUuid,
    requested_role: Option<&str>,
    sender: Sender<'_>,
    message: &str,
    no_enter: bool,
) -> MessagePayload {
    MessagePayload {
        v: WIRE_VERSION,
        sender_host: sender.host.to_string(),
        sender_term: sender.term.map(str::to_string),
        sender_role: sender.role.map(str::to_string),
        target_id: Some(uuid::Uuid::from_bytes(terminal).to_string()),
        target_role: requested_role.map(str::to_string),
        content: message.to_string(),
        no_enter,
    }
}

/// The payload a same-noriba delivery carries: the one a remote destination would get.
pub fn local_payload(
    terminal: TerminalUuid,
    requested_role: Option<&str>,
    sender: Sender<'_>,
    message: &str,
    no_enter: bool,
) -> MessagePayload {
    payload_for(terminal, requested_role, sender, message, no_enter)
}

/// What a same-noriba delivery queues: that payload as the receiver's queue holds it, so the receiver's checks
/// (UUID, requested role, sanitation) are the ones every network message gets.
pub fn local_message(
    terminal: TerminalUuid,
    requested_role: Option<&str>,
    sender: Sender<'_>,
    message: &str,
    no_enter: bool,
) -> IncomingMessage {
    payload_for(terminal, requested_role, sender, message, no_enter).into()
}

/// Whether a job accepted at `accepted_at` is past its whole-job budget (kept under `REPLY_TIMEOUT`, after which
/// the CLI has given up): an expired job delivers nothing, checked before each delivery.
pub fn job_expired(accepted_at: Instant) -> bool {
    accepted_at.elapsed() >= JOB_BUDGET
}

/// The same-noriba terminal a 36-character `id` names exactly (case-insensitively), if any.
pub fn full_uuid_match(id: &str, same_noriba: &[(TerminalUuid, String)]) -> Option<TerminalUuid> {
    if id.len() != 36 {
        return None;
    }
    let id = id.to_ascii_lowercase();
    same_noriba
        .iter()
        .map(|(t, _)| *t)
        .find(|t| uuid::Uuid::from_bytes(*t).to_string() == id)
}

/// The addresses a plan has proved or recorded a failure at.
#[derive(Default)]
struct IoRecords {
    proved: Vec<SocketAddrV4>,
    failed: Vec<SocketAddrV4>,
}

/// Records a send's `Io` end at `addr` in the watcher's candidate table, on the connection backoff (spec 5.4 ~280
/// "そのアドレスの調子を記録し", 5.7 ~373 "`Io` ... は今の接続の待ち時間 (`BACKOFF`) を使う"): a connect failure other than a
/// route or scope refusal, and an EOF-type `Io`, are `on_unreachable`; `TimedOut` / `WouldBlock` (no msg2) are
/// `on_silent`, as `classify_failure` has it for the watcher. The send never waits the backoff out. Only the epoch the
/// send started in is recorded. The candidate table is locked alone, for the one call (lock order: targets, slots,
/// guard; targets, directory).
///
/// A send that got as far as writing the body (`Written`, `Unknown`) went through a full handshake, so it proves the
/// address (`on_proved`: its silence and unreachable records go), as the watcher's own full CPace does; a proof
/// always clears. A failure is recorded at most once per address per plan (one terminal per entry, so several
/// terminals at one dead address are one failure) and never after a proof in the same plan. `NotSent(Cutover)`
/// records nothing: it can end before any handshake (the stream could not be registered).
fn record_io_end(
    env: &SendEnv<'_>,
    addr: SocketAddrV4,
    epoch: u64,
    outcome: SendOutcome,
    seen: &mut IoRecords,
) {
    let proof = matches!(outcome, SendOutcome::Written | SendOutcome::Unknown);
    let silent = match outcome {
        SendOutcome::Written | SendOutcome::Unknown => false,
        SendOutcome::NotSent(NotSentReason::Connect) => false,
        SendOutcome::NotSent(NotSentReason::Handshake(HandshakeError::Io(kind))) => matches!(
            kind,
            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
        ),
        _ => return,
    };
    if env.guard.epoch() != epoch {
        return;
    }
    let mut targets = env.targets.lock().unwrap_or_else(PoisonError::into_inner);
    if proof {
        targets.on_proved(addr);
        seen.proved.push(addr);
        return;
    }
    if seen.proved.contains(&addr) || seen.failed.contains(&addr) {
        return;
    }
    seen.failed.push(addr);
    let now = Instant::now();
    if silent {
        targets.on_silent(addr, now);
    } else {
        targets.on_unreachable(addr, now);
    }
}

/// Delivers a plan in order within `budget`, and answers what each attempt came to (spec 5.3).
///
/// Without `all` the first destination whose connection authenticates and takes the frame is the one, and the
/// rest are left alone, so a stale row nobody answers at (or that a peer without the passcode answers at) is
/// skipped (`NotSent`: the next candidate is tried, and every attempt shares the one `budget`, so a `NotSent`
/// never extends the first deadline). A frame that may have left (`SendOutcome::Unknown`) stops the plan: no next
/// peer is tried, and the report says it is uncertain. With `all` every destination is tried, an uncertain one
/// is not sent again, and each one's outcome is reported.
///
/// A message too large for one frame is the same for every destination: it ends the plan at the first. A
/// `WrongPeer` at a stale row removes that row's data from the directory (spec 5.4, only for the data the row
/// showed); at a live row, like `BadTag` and `Io`, it changes neither the directory nor any live mirror.
pub fn deliver_plan(
    plan: &[(Destination, MessagePayload)],
    env: &SendEnv<'_>,
    budget: Duration,
    all: bool,
) -> PlanReport {
    deliver_plan_within(plan, env, budget, all, CONNECT_TIMEOUT)
}

/// `deliver_plan` with the per-destination deadline given: the product always passes `CONNECT_TIMEOUT`, and a test
/// that does not pin that number passes a longer one so a loaded machine cannot run a handshake out of its deadline.
fn deliver_plan_within(
    plan: &[(Destination, MessagePayload)],
    env: &SendEnv<'_>,
    budget: Duration,
    all: bool,
    per_destination: Duration,
) -> PlanReport {
    let started = Instant::now();
    let mut report = PlanReport::default();
    let mut io_records = IoRecords::default();
    for (dest, payload) in plan {
        let remaining = budget.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            break;
        }
        let epoch = env.guard.epoch();
        let outcome = send_to(dest, env, payload, per_destination.min(remaining));
        record_io_end(env, dest.addr, epoch, outcome, &mut io_records);
        report.attempts.push(Attempt {
            dest: dest.clone(),
            outcome,
        });
        match outcome {
            SendOutcome::Written | SendOutcome::Unknown if !all => break,
            SendOutcome::NotSent(NotSentReason::TooLarge) => break,
            SendOutcome::NotSent(NotSentReason::Handshake(HandshakeError::WrongPeer))
                if !dest.live =>
            {
                env.directory
                    .remove_on_wrong_peer(dest.instance, dest.session);
            }
            _ => {}
        }
    }
    report
}

/// Who a send is from, as the payload names it: this host, the sending terminal's id and the role it joined with.
/// The role is resolved on the UI thread (`App::dispatch_ipc_request`, from the host's join table); the worker
/// only carries it.
#[derive(Debug, Clone, Copy)]
pub struct Sender<'a> {
    pub host: &'a str,
    pub term: Option<&'a str>,
    pub role: Option<&'a str>,
}

/// What one sender dials and handshakes with: the project key, this host's instance and its own listener port
/// (the dial scope refuses to connect to it), plus the epoch's registry every connection registers with before
/// its first read or write.
#[derive(Clone, Copy)]
pub struct SendEnv<'a> {
    pub key: &'a MasterKey,
    pub instance: InstanceId,
    pub listener_port: u16,
    /// The project's guard: the tickets offered first, a bare try takes a send-budget lease from it (none left:
    /// `NoBudget`), and every end of a connection settles into it.
    pub guard: &'a ProjectGuard,
    /// The project's authenticated directory: a `WrongPeer` at a stale row removes that row's data.
    pub directory: &'a Directory,
    /// The watcher's candidate table: a send's `Io` ends are recorded there on the connection backoff (spec 5.4 ~280, 5.7 ~373).
    /// Lock order: this, then the slots, then the guard; this, then the directory.
    pub targets: &'a Mutex<WatchTargets>,
    /// The interface table the dial scope reads.
    pub net: &'a dyn NetView,
    /// The registry of the guard's credential epoch: a cutover shuts the registered streams down.
    pub registry: &'a Registry,
    /// Wakes the UI thread when a handshake end made a mismatch notice due.
    pub wake: &'a WakeFn,
    /// Runs between the handshake and the registry check that precedes the body (a test makes the cutover happen
    /// exactly there).
    #[cfg(any(test, feature = "test-support"))]
    pub after_handshake: Option<&'a (dyn Fn() + Send + Sync)>,
}

/// A sender of its own for tests: a project guard nobody else uses (the default budgets, the real clock), a fresh
/// registry and the real interface table unless `with_net` gives another, so a test that plays a peer needs no host.
#[cfg(any(test, feature = "test-support"))]
pub struct SendKit {
    guard: ProjectGuard,
    directory: Arc<Directory>,
    targets: Arc<Mutex<WatchTargets>>,
    net: Arc<dyn NetView>,
    registry: Arc<Registry>,
    wake: WakeFn,
    after_handshake: Option<Arc<dyn Fn() + Send + Sync>>,
}

#[cfg(any(test, feature = "test-support"))]
impl SendKit {
    pub fn new() -> Self {
        Self::with_guard(ProjectGuard::new(Arc::new(
            crate::messaging::guard::SystemClock,
        )))
    }

    pub fn with_guard(guard: ProjectGuard) -> Self {
        Self::with_net(guard, Arc::new(noriba_messaging::route::SystemNetView))
    }

    pub fn with_net(guard: ProjectGuard, net: Arc<dyn NetView>) -> Self {
        Self {
            guard,
            directory: Arc::new(Directory::new(Arc::new(
                crate::messaging::guard::SystemClock,
            ))),
            targets: Arc::new(Mutex::new(WatchTargets::new())),
            net,
            registry: Arc::new(Registry::new()),
            wake: Arc::new(|| {}),
            after_handshake: None,
        }
    }

    /// Runs `hook` between the handshake and the body of every send made through this kit.
    pub fn after_handshake(mut self, hook: impl Fn() + Send + Sync + 'static) -> Self {
        self.after_handshake = Some(Arc::new(hook));
        self
    }

    pub fn guard(&self) -> &ProjectGuard {
        &self.guard
    }

    pub fn registry(&self) -> &Arc<Registry> {
        &self.registry
    }

    /// The directory a `WrongPeer` at a stale row is applied to.
    pub fn directory(&self) -> &Arc<Directory> {
        &self.directory
    }

    /// The candidate table a send records its `Io` ends in.
    pub fn targets(&self) -> &Arc<Mutex<WatchTargets>> {
        &self.targets
    }

    pub fn env<'a>(
        &'a self,
        key: &'a MasterKey,
        instance: InstanceId,
        listener_port: u16,
    ) -> SendEnv<'a> {
        SendEnv {
            key,
            instance,
            listener_port,
            guard: &self.guard,
            directory: &self.directory,
            targets: &self.targets,
            net: self.net.as_ref(),
            registry: &self.registry,
            wake: &self.wake,
            after_handshake: self.after_handshake.as_deref(),
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Default for SendKit {
    fn default() -> Self {
        Self::new()
    }
}

/// One destination, one attempt within `timeout` (every connection of it shares that one deadline): the offer
/// sequence of spec 5.2, then the body.
///
/// The tickets of the destination's instance go first, each on a fresh connection and each expecting the row's
/// instance; a ticket the peer refuses (type 0x03, which adds nothing and is remembered nowhere) moves on to the
/// next, and any other end of a ticketed attempt ends the send at this address. After the tickets, or at once
/// when there are none, one bare try on a send lease that keeps `expect`: no lease, no connection
/// (`NoBudget`); an address with an attempt stop is tried only through the shared hourly retry, and a live
/// directory entry ignores the stop (spec 5.4). The body is written only if the registry still holds the
/// epoch the connection was made in (`NotSent(Cutover)` otherwise, nothing written). A message that cannot fit
/// one frame is refused first, before any connection. The endpoints come from the dialled socket itself. After
/// `SendOutcome::Unknown` the connection is dropped here and never written to again, because its writer is
/// poisoned.
#[doc(hidden)]
pub fn send_to(
    dest: &Destination,
    env: &SendEnv<'_>,
    payload: &MessagePayload,
    timeout: Duration,
) -> SendOutcome {
    if !payload_fits(payload) {
        return SendOutcome::NotSent(NotSentReason::TooLarge);
    }
    let deadline = Instant::now() + timeout;
    let epoch = env.guard.epoch();
    let expect = Some(dest.instance);
    let dial = DialEnv {
        guard: env.guard,
        registry: env.registry,
        net: env.net,
        key: env.key,
        own_instance: env.instance,
        listen_port: env.listener_port,
        kind: Kind::Message,
        named: &noriba_messaging::named::NamedScope::default(),
        #[cfg(feature = "test-support")]
        connector: None,
    };
    let notice = || (env.wake)();
    // The plan is fixed here, before anything is dialled.
    let mut opened = None;
    for (ticket, counter) in env.guard.offer_plan(&dest.instance) {
        let step = Step {
            plan: OfferPlan::Ticketed { ticket, counter },
            expect,
            hourly: false,
        };
        match run_step(&dial, dest.addr, epoch, deadline, step, &notice) {
            Ok(open) => {
                opened = Some(open);
                break;
            }
            Err(StepFail::Handshake(f)) if f.error == HandshakeError::Rejected => {}
            Err(fail) => return not_sent(fail),
        }
    }
    let open = match opened {
        Some(open) => open,
        None => {
            let step = match bare_step(env.guard, dest.addr, &mut None, false, expect, dest.live) {
                Ok(step) => step,
                Err(BareDenied::NoBudget) => return SendOutcome::NotSent(NotSentReason::NoBudget),
                Err(BareDenied::Paused) => return SendOutcome::NotSent(NotSentReason::Paused),
            };
            match run_step(&dial, dest.addr, epoch, deadline, step, &notice) {
                Ok(open) => open,
                Err(fail) => return not_sent(fail),
            }
        }
    };
    let Open {
        mut stream,
        mut session,
        reg,
    } = open;
    #[cfg(any(test, feature = "test-support"))]
    if let Some(hook) = env.after_handshake {
        hook();
    }
    // A cutover between the handshake and the body: the transport was shut down and the epoch is over.
    if !env.registry.current(reg.mark()) {
        return SendOutcome::NotSent(NotSentReason::Cutover);
    }
    // The step deadline ran out before the first byte: nothing can have left, so the send may go on to its
    // next candidate (`DeadlineStream` would refuse the write, which `send_over` reports as `Unknown`).
    if Instant::now() >= deadline {
        return SendOutcome::NotSent(NotSentReason::Connect);
    }
    send_over(&mut session, &mut stream, payload)
}

/// A step that produced no session came to no send: the body never started.
fn not_sent(fail: StepFail) -> SendOutcome {
    SendOutcome::NotSent(match fail {
        StepFail::Dial(e) => e.into(),
        StepFail::Cancelled => NotSentReason::Cutover,
        StepFail::Endpoints(e) => NotSentReason::Handshake(e),
        StepFail::Handshake(f) => f.into(),
    })
}

impl NetContext {
    /// The selection to deliver to: the same-noriba terminals and the directory's destinations (the mDNS peer table
    /// makes none), under two rules. A targeted send stops at the first match, a same-noriba one included, so a
    /// `SameNoriba` selection ends the wait at once. A send with `--all` waits the whole window up to `deadline`,
    /// so a PC that authenticates a little later is not left out. Terminals whose
    /// `(instance, terminal UUID, addr)` is in `tried` are left out. Either way it answers with what the selection
    /// holds at the end (possibly nothing), or at once when the host is shutting down. A change of the directory
    /// (a claim, a list, an end) wakes the wait.
    pub(super) fn wait_for_selection(
        &self,
        target_id: Option<&str>,
        target_role: Option<&str>,
        all: bool,
        deadline: Instant,
        tried: &[TriedKey],
        same_noriba: &[(TerminalUuid, String)],
    ) -> Selection {
        loop {
            // The generation before the snapshot: a change in between is seen by `wait_past`, never lost.
            let seen = self.directory.generation();
            let rows = self.directory.snapshot();
            let sel = select(&rows, same_noriba, target_id, target_role, all, tried);
            let ready = !all
                && (!sel.dests.is_empty()
                    || !sel.local.is_empty()
                    || sel.kind == SelectionKind::SameNoriba);
            let remaining = deadline.saturating_duration_since(Instant::now());
            if ready || remaining.is_zero() || self.shutdown.load(Ordering::Relaxed) {
                return sel;
            }
            // Capped so a host being dropped is noticed within one turn.
            self.directory
                .wait_past(seen, remaining.min(Duration::from_millis(150)));
        }
    }

    /// The destinations of `wait_for_selection` alone (the wait tests read these).
    #[cfg(test)]
    pub(super) fn wait_for_destinations(
        &self,
        target_id: Option<&str>,
        target_role: Option<&str>,
        all: bool,
        deadline: Instant,
        tried: &[TriedKey],
        same_noriba: &[(TerminalUuid, String)],
    ) -> Vec<Destination> {
        self.wait_for_selection(target_id, target_role, all, deadline, tried, same_noriba)
            .dests
    }

    /// Queues the message for each of `local` (the terminals of this host's own project) into the host's incoming
    /// queue and answers how many took it. No TCP and no crypto; the receiver's checks run when Phase A drains the
    /// queue. A role send ends at the first terminal that took it, `all` goes through every one; a full queue is a
    /// `NotSent` for that terminal (it is not counted). An expired job delivers nothing.
    #[allow(clippy::too_many_arguments)]
    fn deliver_local(
        &self,
        local: &[TerminalUuid],
        requested_role: Option<&str>,
        sender: Sender<'_>,
        message: &str,
        no_enter: bool,
        all: bool,
        accepted_at: Instant,
    ) -> usize {
        let mut written = 0;
        for terminal in local {
            if job_expired(accepted_at) {
                break;
            }
            let msg = local_message(*terminal, requested_role, sender, message, no_enter);
            if self.incoming.push(msg) {
                written += 1;
                if !all {
                    break;
                }
            }
        }
        written
    }

    /// The per-destination results of `n` same-noriba terminals that took the message: this PC's own, so this
    /// host's name.
    fn local_targets(&self, n: usize) -> Vec<TargetOutcome> {
        (0..n)
            .map(|_| TargetOutcome {
                host: self.hostname.clone(),
                state: TargetState::Written,
                reason: None,
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn send(
        &self,
        sender: Sender<'_>,
        target_id: Option<&str>,
        target_role: Option<&str>,
        message: &str,
        no_enter: bool,
        all: bool,
        wait_secs: Option<u64>,
        same_noriba: &[(TerminalUuid, String)],
        accepted_at: Instant,
    ) -> SendAnswer {
        // The first-job deadline and the whole-job budget both count from the IPC acceptance.
        let started = accepted_at;
        let deadline = started + discovery_wait(wait_secs);
        // The role travels with the payload only when the send asked for one: the receiver then checks it
        // against the role its terminal joined with, so a forged record cannot steer the message.
        let requested_role = target_role.filter(|_| target_id.is_none());
        // A message that cannot fit one frame is a local refusal, before any waiting or dialling.
        let probe = plan_payloads(
            vec![Destination::probe()],
            requested_role,
            sender,
            message,
            no_enter,
        );
        if !payload_fits(&probe[0].1) {
            return SendAnswer::failed(SendFailure::TooLarge(
                noriba_messaging::frame::MAX_MESSAGE_FRAME,
            ));
        }
        // The targets of the last plan that ran, for a send that ends without a report of its own.
        let mut last_targets: Vec<TargetOutcome> = Vec::new();
        // A role send without `--all` that reached nobody looks again: the rows it tried may be stale, and
        // another terminal of the role may have joined since (#40).
        let retry = requested_role.is_some() && !all;
        let mut tried: Vec<TriedKey> = Vec::new();
        let mut paused_until: Option<std::time::SystemTime> = None;
        #[cfg(any(test, feature = "test-support"))]
        let hook = self
            .send_hook
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        // The same-noriba terminals are delivered once, in the first round, before any network I/O (spec 5.3).
        let mut local_written = 0;
        let mut local_chosen = false;
        loop {
            let sel =
                self.wait_for_selection(target_id, target_role, all, deadline, &tried, same_noriba);
            if self.shutdown.load(Ordering::Relaxed) {
                return SendAnswer::failed(SendFailure::ShuttingDown);
            }
            if !local_chosen {
                local_chosen = !sel.local.is_empty();
                local_written = self.deliver_local(
                    &sel.local,
                    requested_role,
                    sender,
                    message,
                    no_enter,
                    all,
                    accepted_at,
                );
                // A targeted send ends at the first terminal that took it.
                if !all && local_written > 0 {
                    return SendAnswer::reported(
                        SendReport {
                            written: local_written,
                            uncertain: 0,
                            uncertain_hosts: Vec::new(),
                        },
                        self.local_targets(local_written),
                    );
                }
            }
            let dests = sel.dests;
            if dests.is_empty() {
                if local_written > 0 {
                    return SendAnswer::reported(
                        SendReport {
                            written: local_written,
                            uncertain: 0,
                            uncertain_hosts: Vec::new(),
                        },
                        self.local_targets(local_written),
                    );
                }
                return SendAnswer::failed_with(
                    if tried.is_empty() && !local_chosen {
                        SendFailure::NoDestination
                    } else {
                        SendFailure::NotDelivered { paused_until }
                    },
                    last_targets,
                );
            }
            let plan = plan_payloads(dests, requested_role, sender, message, no_enter);
            let env = SendEnv {
                key: &self.master_key,
                instance: self.instance,
                listener_port: self.listener_port,
                guard: &self.guard,
                directory: &self.directory,
                targets: &self.candidates,
                net: self.net.as_ref(),
                registry: &self.registry,
                wake: &self.wake,
                #[cfg(any(test, feature = "test-support"))]
                after_handshake: hook.as_deref(),
            };
            let report = deliver_plan(
                &plan,
                &env,
                JOB_BUDGET.saturating_sub(started.elapsed()),
                all,
            );
            if let Some(d) = report.paused() {
                // Only a single-target send names the pause: `--all` with every target `NotSent` answers the
                // unchanged failure (spec 5.3 ~256), a paused target's reason being Task 25's per-target field.
                if !all {
                    paused_until = paused_until.or_else(|| self.guard.address_paused(d.addr));
                }
            }
            let uncertain = report.uncertain();
            // The per-destination results of this plan (the same-noriba terminals first, they went first).
            let mut targets = self.local_targets(local_written);
            targets.extend(report.targets(|d| self.guard.address_paused(d.addr)));
            if !all {
                // A frame that may have left ends a single-target send: no next peer, no #40 retry, and the
                // answer is that the delivery is uncertain (spec 5.3).
                if let Some(d) = uncertain.first() {
                    return SendAnswer::failed_with(
                        SendFailure::Uncertain {
                            host: d.host.clone(),
                        },
                        targets,
                    );
                }
            }
            if report.written() + local_written > 0 || (all && !uncertain.is_empty()) {
                let mut uncertain_hosts: Vec<String> = Vec::new();
                for d in &uncertain {
                    if !uncertain_hosts.contains(&d.host) {
                        uncertain_hosts.push(d.host.clone());
                    }
                }
                return SendAnswer::reported(
                    SendReport {
                        written: report.written() + local_written,
                        uncertain: uncertain.len(),
                        uncertain_hosts,
                    },
                    targets,
                );
            }
            if !retry || started.elapsed() >= JOB_BUDGET {
                return SendAnswer::failed_with(
                    SendFailure::NotDelivered { paused_until },
                    targets,
                );
            }
            last_targets = targets;
            tried.extend(plan.iter().map(|(d, _)| d.tried_key()));
        }
    }
}

#[cfg(test)]
#[path = "net_send_fake.rs"]
mod fake;
#[cfg(test)]
#[path = "net_send_outcome_tests.rs"]
mod outcome_tests;
#[cfg(test)]
#[path = "net_send_select_tests.rs"]
mod select_tests;
#[cfg(test)]
#[path = "net_send_tests.rs"]
mod tests;
