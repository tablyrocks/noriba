//! Network jobs of the messaging host: the worker's `NetJob` / `NetContext`,
//! target selection and delivery planning (split out of `host.rs`; `host.rs`
//! re-exports the public items so callers are unchanged).

use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use noriba_messaging::cpace::CI_LAN;
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::discovery::DiscoveredPeer;
use noriba_messaging::handshake::{Endpoints, InstanceId, Kind, OfferPlan, initiate};
use noriba_messaging::net::{DeadlineStream, NotSentReason, SendOutcome, send_over};
use noriba_messaging::peers::PeerTable;
use noriba_messaging::protocol::{MessagePayload, WIRE_VERSION};
use noriba_messaging::route::{NetView, dial_lan};
use noriba_viewer::protocol::IpcResponse;

use super::discovery_wait;
use crate::messaging::directory::{Directory, DirectoryRow};
use crate::messaging::guard::ProjectGuard;
use crate::messaging::list_view::{format_list, list_rows};
use crate::messaging::watch_targets::CandidateSummary;
use crate::messaging::watch_targets::WatchTargets;
use crate::viewer::ipc::REPLY_TIMEOUT;
use noriba_messaging::mirror::wire::TerminalUuid;

/// Per-peer connect / handshake / write timeout.
const CONNECT_TIMEOUT: Duration = Duration::from_millis(1500);
/// Whole-job budget, kept under `REPLY_TIMEOUT` so the answer reaches the CLI.
const JOB_BUDGET: Duration = REPLY_TIMEOUT.saturating_sub(Duration::from_millis(500));

/// Network work that must not run on the UI thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetJob {
    List {
        role_filter: Option<String>,
        /// The terminals joined to the sender's own project host (UUID, role), copied on the UI thread like
        /// `sender_role`: the worker never reads UI state (spec 5.4). Another project's terminals are not in it.
        same_noriba: Vec<(TerminalUuid, String)>,
    },
    Send {
        sender_term: Option<String>,
        sender_role: Option<String>,
        target_id: Option<String>,
        target_role: Option<String>,
        message: String,
        no_enter: bool,
        all: bool,
        wait_secs: Option<u64>,
    },
}

/// Called once, on the worker thread, with the job's answer.
pub type NetReply = Box<dyn FnOnce(IpcResponse) + Send + 'static>;

/// Everything the worker needs; owned by the worker thread, never by `App`.
pub(super) struct NetContext {
    pub(super) peers: Arc<PeerTable>,
    pub(super) master_key: MasterKey,
    /// This host's instance and listener port: a dial never targets either (`SelfPeer`, `OwnListener`).
    pub(super) instance: InstanceId,
    pub(super) listener_port: u16,
    pub(super) hostname: String,
    /// Set by the host's `Drop`: a send waiting for the table ends at its
    /// next poll and the worker answers at once.
    pub(super) shutdown: Arc<AtomicBool>,
    /// The project's guard: the send budget a bare try takes, and the tickets (none are used before Task 23b).
    pub(super) guard: ProjectGuard,
    /// The interface table the dial scope reads.
    pub(super) net: Arc<dyn NetView>,
    /// The project's authenticated directory: the rows of `msg list`.
    pub(super) directory: Arc<Directory>,
    /// The mirror watcher's candidate table, read for the unauthenticated-candidates count only.
    pub(super) candidates: Arc<Mutex<WatchTargets>>,
    /// How long `msg list` waits for a PC that may be about to appear, in milliseconds. `LIST_DISCOVERY_WAIT`
    /// unless a test sets it through `MessagingHost::set_list_wait`.
    pub(super) list_wait_ms: Arc<AtomicU64>,
}

impl NetContext {
    /// Whether `a` is this host's own listener: its port is ours and its IP is loopback or one of our
    /// interfaces. If the interface table cannot be read, an own mDNS record on a LAN IP is not recognised
    /// here and counts as one unauthenticated candidate (acceptable: a count in a footer, nothing is hidden).
    fn own_listener<'a>(&'a self, own_ips: &'a [Ipv4Addr]) -> impl Fn(SocketAddrV4) -> bool + 'a {
        move |a: SocketAddrV4| {
            a.port() == self.listener_port && (a.ip().is_loopback() || own_ips.contains(a.ip()))
        }
    }

    /// The IPv4 addresses of this PC, read once per `msg list` (an OS adapter enumeration on the real `NetView`).
    fn own_ips(&self) -> Vec<Ipv4Addr> {
        self.net
            .interfaces()
            .map(|ifaces| ifaces.into_iter().map(|i| i.ip).collect())
            .unwrap_or_default()
    }

    /// The unauthenticated candidates now. This host's own listener (its own mDNS record) and every address the
    /// directory holds are not counted. Lock order: the candidate table, then the directory, then the guard.
    fn candidate_summary(&self, own_ips: &[Ipv4Addr]) -> CandidateSummary {
        let own = self.own_listener(own_ips);
        let skip = |a: SocketAddrV4| own(a) || self.directory.holds_addr(a);
        self.candidates
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .unauthenticated_summary(&self.guard, &skip)
    }

    /// Whether a PC may be about to appear in the directory (spec 5.4): any dial in flight except one to our own
    /// listener, whoever claims its address, or a `Connecting` directory entry that has no older data yet. This is
    /// not the footer's count: a dial past its claim or a ticketed redial is pending though not unauthenticated.
    fn list_wait_pending(&self, own_ips: &[Ipv4Addr]) -> bool {
        let own = self.own_listener(own_ips);
        let dials = self
            .candidates
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .dials_in_flight(&own);
        dials > 0 || self.directory.has_connecting_without_data()
    }

    /// The directory rows for `msg list`. With none and a PC pending, it keeps waiting up to
    /// `LIST_DISCOVERY_WAIT` in all: a directory change that produced no row (a claim, a released claim) does not
    /// end the wait, only a row or the end of the pending state does.
    fn list_directory_rows(&self, own_ips: &[Ipv4Addr]) -> Vec<DirectoryRow> {
        let deadline =
            Instant::now() + Duration::from_millis(self.list_wait_ms.load(Ordering::Relaxed));
        loop {
            // The generation before the snapshot: a change in between is seen by `wait_past`, never lost.
            let seen = self.directory.generation();
            let rows = self.directory.snapshot();
            let remaining = deadline.saturating_duration_since(Instant::now());
            if !rows.is_empty() || remaining.is_zero() || !self.list_wait_pending(own_ips) {
                return rows;
            }
            self.directory.wait_past(seen, remaining);
        }
    }

    pub(super) fn run(&self, job: NetJob) -> IpcResponse {
        match job {
            NetJob::List {
                role_filter,
                same_noriba,
            } => {
                // Rows come from the copied same-noriba table and the authenticated directory only; the mDNS
                // table never makes one. With another PC already in the directory the answer is immediate.
                let own_ips = self.own_ips();
                let rows = self.list_directory_rows(&own_ips);
                let rows = list_rows(
                    &same_noriba,
                    &self.hostname,
                    self.listener_port,
                    &rows,
                    role_filter.as_deref(),
                );
                IpcResponse::ok_with_data(format_list(&rows, &self.candidate_summary(&own_ips)))
            }
            NetJob::Send {
                sender_term,
                sender_role,
                target_id,
                target_role,
                message,
                no_enter,
                all,
                wait_secs,
            } => match self.send(
                Sender {
                    host: &self.hostname,
                    term: sender_term.as_deref(),
                    role: sender_role.as_deref(),
                },
                target_id.as_deref(),
                target_role.as_deref(),
                &message,
                no_enter,
                all,
                wait_secs,
            ) {
                Ok(count) => {
                    IpcResponse::ok_with_data(format!("Message delivered to {count} terminal(s)"))
                }
                Err(e) => IpcResponse::err(format!("failed to send message: {e}")),
            },
        }
    }

    /// The peers to pick destinations from, under two rules. A targeted
    /// send stops at the first deliverable match (`send_can_stop`). A send
    /// with `--all` waits the whole window up to `deadline`, so peers that
    /// resolve a little later are not left out (the table may still be
    /// filling on a fresh host). Records whose fullname is in `tried` are
    /// left out. Either way it answers with what the table holds at the
    /// end (possibly nothing), or at once when the host is shutting down.
    fn wait_for_destinations(
        &self,
        target_id: Option<&str>,
        target_role: Option<&str>,
        all: bool,
        deadline: Instant,
        tried: &[String],
    ) -> Vec<DiscoveredPeer> {
        loop {
            // Generation before snapshot: a change in between is seen by
            // `wait_past`, never lost.
            let seen = self.peers.generation();
            let mut peers = self.peers.snapshot();
            peers.retain(|p| !tried.contains(&p.instance_name));
            let ready = !all && send_can_stop(&peers, target_id, target_role, &self.hostname);
            let remaining = deadline.saturating_duration_since(Instant::now());
            if ready || remaining.is_zero() || self.shutdown.load(Ordering::Relaxed) {
                return peers;
            }
            // Capped so a host being dropped is noticed within one turn.
            self.peers
                .wait_past(seen, remaining.min(Duration::from_millis(150)));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn send(
        &self,
        sender: Sender<'_>,
        target_id: Option<&str>,
        target_role: Option<&str>,
        message: &str,
        no_enter: bool,
        all: bool,
        wait_secs: Option<u64>,
    ) -> Result<usize, Box<dyn std::error::Error>> {
        let started = Instant::now();
        let deadline = started + discovery_wait(wait_secs);
        // The role travels with the payload only when the send asked for
        // one: the receiver then checks it against the role its terminal
        // joined with, so a forged record cannot steer the message.
        let requested_role = target_role.filter(|_| target_id.is_none());
        // A role send without `--all` that reached nobody looks again: the
        // records it tried may be stale, and another peer of the role may
        // have resolved since the browse stopped (#40).
        let retry = requested_role.is_some() && !all;
        let mut tried: Vec<String> = Vec::new();
        loop {
            let peers = self.wait_for_destinations(target_id, target_role, all, deadline, &tried);
            if self.shutdown.load(Ordering::Relaxed) {
                return Err("messaging host is shutting down".into());
            }
            let targets = select_targets(peers, target_id, target_role, all);
            if targets.is_empty() {
                return Err(if tried.is_empty() {
                    "no matching destination terminals found".into()
                } else {
                    "failed to deliver message to target terminals".into()
                });
            }

            let plan = plan_deliveries(&targets, requested_role, sender, message, no_enter);
            let sent_count = deliver_plan(
                &plan,
                &SendEnv {
                    key: &self.master_key,
                    instance: self.instance,
                    listener_port: self.listener_port,
                    guard: &self.guard,
                    net: self.net.as_ref(),
                },
                JOB_BUDGET.saturating_sub(started.elapsed()),
                all,
            );
            if sent_count > 0 {
                return Ok(sent_count);
            }
            if !retry || started.elapsed() >= JOB_BUDGET {
                return Err("failed to deliver message to target terminals".into());
            }
            tried.extend(targets.into_iter().map(|t| t.instance_name));
        }
    }
}

/// Delivers a plan in order within `budget`. Without `all` the first peer
/// whose connection authenticates and takes the frame is the destination
/// and the rest are left alone, so a stale or forged record that nobody
/// answers at (or that a peer without the passcode answers at) is skipped;
/// with `all` every reachable peer gets it. Answers how many took it.
pub fn deliver_plan(
    plan: &[(Vec<SocketAddr>, MessagePayload)],
    env: &SendEnv<'_>,
    budget: Duration,
    all: bool,
) -> usize {
    let started = Instant::now();
    let mut sent_count = 0;
    for (addrs, payload) in plan {
        let remaining = budget.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            break;
        }
        if deliver_first_reachable(addrs, env, payload, remaining).is_some() {
            sent_count += 1;
            if !all {
                break;
            }
        }
    }
    sent_count
}

/// Whether a send without `--all` can stop browsing: one of the peers that
/// `select_targets` picks for `target_id` / `target_role` already has an
/// address `candidate_addrs` would try (`deliver_plan` skips the others).
///
/// Matching the id alone is not enough (v0.5.6): mdns-sd answers a browse
/// once per interface and IP family, each reply carrying only that
/// interface's addresses and delayed by its own random 10-50 ms, and
/// `stop_browse` empties the cache, so the first `ServiceResolved` of a
/// send holds exactly one address of the peer's choosing. Stopping there
/// left a peer on another host with only an IPv6 (or an internal adapter's)
/// address and the send failed at random with "failed to deliver".
pub fn send_can_stop(
    found: &[DiscoveredPeer],
    target_id: Option<&str>,
    target_role: Option<&str>,
    local_host: &str,
) -> bool {
    select_targets(found.to_vec(), target_id, target_role, false)
        .iter()
        .any(|t| !candidate_addrs(t, local_host).is_empty())
}

/// Shortest `target_id` accepted as a prefix of a terminal id.
pub const ID_PREFIX_MIN: usize = 8;

/// Sender-side destination choice. `all` alone (no id, no role) is a
/// broadcast to every peer of the project. `target_id` is the exact terminal id
/// (case-insensitive) or a prefix of at least `ID_PREFIX_MIN` characters,
/// never a substring; `target_role` matches the advertised role
/// case-insensitively. Without `all` an id keeps one peer: the exact id, or
/// a prefix that fits a single peer (an ambiguous prefix selects nobody
/// rather than guessing). A role keeps every peer with that role, in browse
/// order; `deliver_plan` then stops at the first that takes the frame.
pub fn select_targets(
    peers: Vec<DiscoveredPeer>,
    target_id: Option<&str>,
    target_role: Option<&str>,
    all: bool,
) -> Vec<DiscoveredPeer> {
    let id = target_id
        .map(str::to_ascii_lowercase)
        .filter(|s| !s.is_empty());
    let mut matches: Vec<DiscoveredPeer> = peers
        .into_iter()
        .filter(|p| {
            let by_id = id.as_deref().is_some_and(|id| {
                let peer_id = p.terminal_id.to_ascii_lowercase();
                peer_id == id || (id.len() >= ID_PREFIX_MIN && peer_id.starts_with(id))
            });
            // An id decides on its own: a role given alongside it never widens
            // the match (the CLI refuses the pair; a hand-written IPC client
            // gets the same answer).
            let by_role =
                id.is_none() && target_role.is_some_and(|r| p.role.eq_ignore_ascii_case(r));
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
            .position(|p| p.terminal_id.eq_ignore_ascii_case(id))
        {
            let p = matches.swap_remove(exact);
            return vec![p];
        }
        return if matches.len() == 1 {
            matches
        } else {
            Vec::new()
        };
    }
    matches
}

/// Where to try reaching `peer`, best first (spike §3): over loopback when
/// the peer advertised our own host name (a same-machine peer may list only
/// adapters we cannot route to), then its private IPv4 addresses with
/// 192.168/16 and 10/8 ahead of 172.16/12 (the WSL / Hyper-V / Docker range),
/// then any other IPv4, link-local 169.254/16 last. Duplicates are dropped and
/// IPv6 is skipped because the listener binds IPv4 only.
pub fn candidate_addrs(peer: &DiscoveredPeer, local_host: &str) -> Vec<SocketAddr> {
    fn rank(ip: &Ipv4Addr) -> u8 {
        let [a, b, ..] = ip.octets();
        match (a, b) {
            (192, 168) => 0,
            (10, _) => 1,
            (172, 16..=31) => 2,
            (169, 254) => 4,
            _ => 3,
        }
    }
    let mut v4: Vec<Ipv4Addr> = Vec::new();
    if peer.host.eq_ignore_ascii_case(local_host) {
        v4.push(Ipv4Addr::LOCALHOST);
    }
    let mut lan: Vec<Ipv4Addr> = peer
        .addresses
        .iter()
        .filter_map(|a| match a {
            IpAddr::V4(ip) => Some(*ip),
            IpAddr::V6(_) => None,
        })
        .collect();
    lan.sort_by_key(rank);
    for ip in lan {
        if !v4.contains(&ip) {
            v4.push(ip);
        }
    }
    v4.into_iter()
        .map(|ip| SocketAddr::new(IpAddr::V4(ip), peer.port))
        .collect()
}

/// Who a send is from, as the payload names it: this host, the sending
/// terminal's id and the role it joined with. The role is resolved on the UI
/// thread (`App::dispatch_ipc_request`, from the host's join table); the
/// worker only carries it.
#[derive(Debug, Clone, Copy)]
pub struct Sender<'a> {
    pub host: &'a str,
    pub term: Option<&'a str>,
    pub role: Option<&'a str>,
}

/// One payload per target, addressed to that peer's exact terminal id (the
/// receiver matches nothing else) and, for a role-addressed send, naming
/// `requested_role` (the receiver checks it against the role its terminal
/// joined with), with the addresses to try in order (`candidate_addrs`); a
/// peer with no reachable address is skipped.
pub fn plan_deliveries(
    targets: &[DiscoveredPeer],
    requested_role: Option<&str>,
    sender: Sender<'_>,
    message: &str,
    no_enter: bool,
) -> Vec<(Vec<SocketAddr>, MessagePayload)> {
    targets
        .iter()
        .filter_map(|t| {
            let addrs = candidate_addrs(t, sender.host);
            if addrs.is_empty() {
                return None;
            }
            Some((
                addrs,
                MessagePayload {
                    v: WIRE_VERSION,
                    sender_host: sender.host.to_string(),
                    sender_term: sender.term.map(str::to_string),
                    sender_role: sender.role.map(str::to_string),
                    target_id: Some(t.terminal_id.clone()),
                    target_role: requested_role.map(str::to_string),
                    content: message.to_string(),
                    no_enter,
                },
            ))
        })
        .collect()
}

/// Tries `candidates` in order until one connection authenticates and takes
/// the frame; each attempt gets at most `CONNECT_TIMEOUT`, all of them
/// together at most `budget`. Answers the address that took it.
///
/// A frame that may have left (`SendOutcome::Unknown`) ends the search at once: the message could have
/// arrived, so no other candidate of the same peer gets a second copy.
pub fn deliver_first_reachable(
    candidates: &[SocketAddr],
    env: &SendEnv<'_>,
    payload: &MessagePayload,
    budget: Duration,
) -> Option<SocketAddr> {
    let started = Instant::now();
    for addr in candidates {
        let remaining = budget.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return None;
        }
        match send_to(*addr, env, payload, CONNECT_TIMEOUT.min(remaining)) {
            SendOutcome::Written => return Some(*addr),
            SendOutcome::Unknown => return None,
            SendOutcome::NotSent(_) => {}
        }
    }
    None
}

/// What one sender dials and handshakes with: the project key, this host's instance and its own listener
/// port (the dial scope refuses to connect to it).
#[derive(Clone, Copy)]
pub struct SendEnv<'a> {
    pub key: &'a MasterKey,
    pub instance: InstanceId,
    pub listener_port: u16,
    /// The project's guard: a bare try takes a send-budget lease from it (none left: `NoBudget`).
    pub guard: &'a ProjectGuard,
    pub net: &'a dyn NetView,
}

/// A sender of its own for tests: a project guard nobody else uses (the default budgets, the real clock) and the
/// real interface table, so a test that plays a peer needs no host.
#[cfg(any(test, feature = "test-support"))]
pub struct SendKit {
    guard: ProjectGuard,
    net: noriba_messaging::route::SystemNetView,
}

#[cfg(any(test, feature = "test-support"))]
impl SendKit {
    pub fn new() -> Self {
        Self::with_guard(ProjectGuard::new(std::sync::Arc::new(
            crate::messaging::guard::SystemClock,
        )))
    }

    pub fn with_guard(guard: ProjectGuard) -> Self {
        Self {
            guard,
            net: noriba_messaging::route::SystemNetView,
        }
    }

    pub fn guard(&self) -> &ProjectGuard {
        &self.guard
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
            net: &self.net,
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Default for SendKit {
    fn default() -> Self {
        Self::new()
    }
}

/// One attempt on one address within `timeout` (connect, handshake and frame together): `dial_lan`, then
/// `initiate` (no expected peer until the directory exists, Task 23b; a bare try on the guard's send budget), then
/// `send_over`. The endpoints come from the dialled socket itself. After `SendOutcome::Unknown` the
/// connection is dropped here and never written to again, because its writer is poisoned.
#[doc(hidden)]
pub fn send_to(
    addr: SocketAddr,
    env: &SendEnv<'_>,
    payload: &MessagePayload,
    timeout: Duration,
) -> SendOutcome {
    let SocketAddr::V4(v4) = addr else {
        return SendOutcome::NotSent(NotSentReason::Connect);
    };
    // The lease first: with no send budget no connection is made at all.
    let Some(lease) = env.guard.try_send_lease() else {
        return SendOutcome::NotSent(NotSentReason::NoBudget);
    };
    let deadline = Instant::now() + timeout;
    let stream = match dial_lan(v4, env.listener_port, env.net, deadline) {
        Ok((stream, _)) => stream,
        Err(e) => return SendOutcome::NotSent(e.into()),
    };
    let ends = match Endpoints::of_initiator(&stream) {
        Ok(e) => e,
        Err(e) => return SendOutcome::NotSent(NotSentReason::Handshake(e)),
    };
    let mut stream = DeadlineStream::new(stream, deadline);
    let mut session = match initiate(
        &mut stream,
        ends,
        env.key,
        CI_LAN,
        Kind::Message,
        env.instance,
        None,
        OfferPlan::Bare(lease),
        env.guard,
    ) {
        Ok(s) => s,
        Err(f) => return SendOutcome::NotSent(f.into()),
    };
    send_over(&mut session, &mut stream, payload)
}
