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
use std::time::{Duration, Instant};

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::handshake::{HandshakeError, InstanceId, Kind, OfferPlan};
use noriba_messaging::mirror::wire::TerminalUuid;
use noriba_messaging::net::{NotSentReason, SendOutcome, payload_fits, send_over};
use noriba_messaging::protocol::{MessagePayload, WIRE_VERSION};
use noriba_messaging::route::NetView;
use noriba_pty::WakeFn;

use super::discovery_wait;
use super::net_jobs::NetContext;
use crate::messaging::dial_step::{BareDenied, DialEnv, Open, Step, StepFail, bare_step, run_step};
use crate::messaging::directory::DirectoryRow;
use crate::messaging::guard::ProjectGuard;
use crate::messaging::registry::Registry;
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
}

/// The record of a destination a send already tried.
pub type TriedKey = (InstanceId, TerminalUuid, SocketAddrV4);

impl Destination {
    pub fn tried_key(&self) -> TriedKey {
        (self.instance, self.terminal, self.addr)
    }
}

/// The destinations a send picks from the directory's rows, `live` rows before `stale` ones, then by host and
/// instance (a fixed order).
///
/// `all` alone (no id, no role) is a broadcast to every terminal. `target_id` is the exact terminal UUID
/// (case-insensitive) or a prefix of at least `ID_PREFIX_MIN` characters, never a substring; `target_role` matches
/// the row's role case-insensitively (a terminal with no role never matches). Without `all` an id keeps one
/// destination: the exact UUID, or a prefix that fits a single terminal (an ambiguous prefix selects nobody
/// rather than guessing). A role keeps every terminal with that role; `deliver_plan` then stops at the first that
/// takes the frame. The finer ambiguity rules of spec 5.4 (live over stale, a prefix on both sides) are Task 23c.
pub fn select_destinations(
    rows: &[DirectoryRow],
    target_id: Option<&str>,
    target_role: Option<&str>,
    all: bool,
) -> Vec<Destination> {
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
    let mut matches: Vec<Destination> = ordered
        .into_iter()
        .flat_map(|row| {
            row.terminals.iter().map(|(terminal, role)| Destination {
                instance: row.instance,
                terminal: *terminal,
                role: role.clone(),
                host: row.host.clone(),
                addr: row.addr,
                live: row.live,
            })
        })
        .filter(|d| {
            let by_id = id.as_deref().is_some_and(|id| {
                let uuid = uuid::Uuid::from_bytes(d.terminal).to_string();
                uuid == id || (id.len() >= ID_PREFIX_MIN && uuid.starts_with(id))
            });
            // An id decides on its own: a role given alongside it never widens the match (the CLI refuses the
            // pair; a hand-written IPC client gets the same answer).
            let by_role = id.is_none()
                && !d.role.is_empty()
                && target_role.is_some_and(|r| d.role.eq_ignore_ascii_case(r));
            let everyone = all && target_id.is_none() && target_role.is_none();
            by_id || by_role || everyone
        })
        .collect();
    if all {
        return matches;
    }
    if let Some(id) = &id {
        if let Some(exact) = matches
            .iter()
            .position(|d| uuid::Uuid::from_bytes(d.terminal).to_string() == *id)
        {
            return vec![matches.swap_remove(exact)];
        }
        return if matches.len() == 1 {
            matches
        } else {
            Vec::new()
        };
    }
    matches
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
            let payload = MessagePayload {
                v: WIRE_VERSION,
                sender_host: sender.host.to_string(),
                sender_term: sender.term.map(str::to_string),
                sender_role: sender.role.map(str::to_string),
                target_id: Some(uuid::Uuid::from_bytes(d.terminal).to_string()),
                target_role: requested_role.map(str::to_string),
                content: message.to_string(),
                no_enter,
            };
            (d, payload)
        })
        .collect()
}

/// Delivers a plan in order within `budget`. Without `all` the first destination whose connection authenticates
/// and takes the frame is the one, and the rest are left alone, so a stale row nobody answers at (or that a peer without the
/// passcode answers at) is skipped; with `all` every reachable one gets it. Answers how many took it.
///
/// A frame that may have left (`SendOutcome::Unknown`) is not counted and not repeated on that destination;
/// the outcomes and the stop at an uncertain delivery are Task 23c.
pub fn deliver_plan(
    plan: &[(Destination, MessagePayload)],
    env: &SendEnv<'_>,
    budget: Duration,
    all: bool,
) -> usize {
    let started = Instant::now();
    let mut sent_count = 0;
    for (dest, payload) in plan {
        let remaining = budget.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            break;
        }
        if send_to(dest, env, payload, CONNECT_TIMEOUT.min(remaining)) == SendOutcome::Written {
            sent_count += 1;
            if !all {
                break;
            }
        }
    }
    sent_count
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
    /// The destinations to deliver to, from the directory only (the mDNS peer table makes none), under two
    /// rules. A targeted send stops at the first deliverable match. A send with `--all` waits the whole window up
    /// to `deadline`, so a PC that authenticates a little later is not left out. Terminals whose
    /// `(instance, terminal UUID, addr)` is in `tried` are left out. Either way it answers with what the directory
    /// holds at the end (possibly nothing), or at once when the host is shutting down. A change of the directory
    /// (a claim, a list, an end) wakes the wait.
    pub(super) fn wait_for_destinations(
        &self,
        target_id: Option<&str>,
        target_role: Option<&str>,
        all: bool,
        deadline: Instant,
        tried: &[TriedKey],
    ) -> Vec<Destination> {
        loop {
            // The generation before the snapshot: a change in between is seen by `wait_past`, never lost.
            let seen = self.directory.generation();
            let mut rows = self.directory.snapshot();
            for row in &mut rows {
                let (instance, addr) = (row.instance, row.addr);
                row.terminals
                    .retain(|(terminal, _)| !tried.contains(&(instance, *terminal, addr)));
            }
            let dests = select_destinations(&rows, target_id, target_role, all);
            let ready = !all && !dests.is_empty();
            let remaining = deadline.saturating_duration_since(Instant::now());
            if ready || remaining.is_zero() || self.shutdown.load(Ordering::Relaxed) {
                return dests;
            }
            // Capped so a host being dropped is noticed within one turn.
            self.directory
                .wait_past(seen, remaining.min(Duration::from_millis(150)));
        }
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
        _same_noriba: &[(TerminalUuid, String)],
        accepted_at: Instant,
    ) -> Result<usize, Box<dyn std::error::Error>> {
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
            return Err(format!(
                "message too large to send (an encoded message is at most {} bytes)",
                noriba_messaging::frame::MAX_MESSAGE_FRAME
            )
            .into());
        }
        // A role send without `--all` that reached nobody looks again: the rows it tried may be stale, and
        // another terminal of the role may have joined since (#40).
        let retry = requested_role.is_some() && !all;
        let mut tried: Vec<TriedKey> = Vec::new();
        loop {
            let dests = self.wait_for_destinations(target_id, target_role, all, deadline, &tried);
            if self.shutdown.load(Ordering::Relaxed) {
                return Err("messaging host is shutting down".into());
            }
            if dests.is_empty() {
                return Err(if tried.is_empty() {
                    "no matching destination terminals found".into()
                } else {
                    "failed to deliver message to target terminals".into()
                });
            }
            let plan = plan_payloads(dests, requested_role, sender, message, no_enter);
            let env = SendEnv {
                key: &self.master_key,
                instance: self.instance,
                listener_port: self.listener_port,
                guard: &self.guard,
                net: self.net.as_ref(),
                registry: &self.registry,
                wake: &self.wake,
                #[cfg(any(test, feature = "test-support"))]
                after_handshake: None,
            };
            let sent_count = deliver_plan(
                &plan,
                &env,
                JOB_BUDGET.saturating_sub(started.elapsed()),
                all,
            );
            if sent_count > 0 {
                return Ok(sent_count);
            }
            if !retry || started.elapsed() >= JOB_BUDGET {
                return Err("failed to deliver message to target terminals".into());
            }
            tried.extend(plan.iter().map(|(d, _)| d.tried_key()));
        }
    }
}

#[cfg(test)]
#[path = "net_send_fake.rs"]
mod fake;
#[cfg(test)]
#[path = "net_send_select_tests.rs"]
mod select_tests;
#[cfg(test)]
#[path = "net_send_tests.rs"]
mod tests;
