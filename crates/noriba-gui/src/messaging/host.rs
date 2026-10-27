//! Background messaging host: discovery, TCP listener, message receiving & sending.
//!
//! Threads: the listener thread accepts peers (handshake plus one frame each),
//! queues the payload and wakes the app so Phase A drains it; the network
//! worker runs the discovery / delivery jobs that Phase A submits and answers
//! through the job's reply closure. Nothing here blocks the UI thread, and a
//! job always answers inside `REPLY_TIMEOUT` (the IPC connection gives up at
//! that point), so `--wait` is clamped to `MAX_DISCOVERY_WAIT`.

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::discovery::{BrowseHandle, DiscoveredPeer, DiscoveryService, txt_value};
use noriba_messaging::mirror::{InputAction, InputOutcome, TerminalState, TerminalUuid, WaitKinds};
use noriba_messaging::net::{
    DeadlineStream, HandshakeKind, bind_dynamic_listener, send_message, server_handshake_any,
};
use noriba_messaging::peers::PeerTable;
use noriba_messaging::protocol::{MessagePayload, WIRE_VERSION, read_encrypted_frame};
use noriba_pty::WakeFn;
use noriba_viewer::protocol::IpcResponse;

use super::mirror_publish::{MirrorGate, MirrorPublishers, ScreenSnapshot, hello_frame};
use super::mirror_watch::{MirrorWatcher, PeerKey, RemoteInbox};
use super::remote_input::IncomingInput;
use crate::state::ids::{ProjectId, TerminalId};
use crate::viewer::ipc::REPLY_TIMEOUT;

/// How long `msg list` waits when the peer table is still empty.
pub const LIST_DISCOVERY_WAIT: Duration = Duration::from_millis(500);
/// How long `msg send` waits for a destination without `--wait`.
pub const DEFAULT_DISCOVERY_WAIT: Duration = Duration::from_secs(2);
/// Upper bound of `--wait`: discovery plus one delivery must fit in `REPLY_TIMEOUT`.
pub const MAX_DISCOVERY_WAIT: Duration = Duration::from_secs(3);
/// Per-peer connect / handshake / write timeout.
const CONNECT_TIMEOUT: Duration = Duration::from_millis(1500);
/// Whole-job budget, kept under `REPLY_TIMEOUT` so the answer reaches the CLI.
const JOB_BUDGET: Duration = REPLY_TIMEOUT.saturating_sub(Duration::from_millis(500));
/// Jobs queued beyond this are refused at once instead of piling up.
const JOB_QUEUE_DEPTH: usize = 16;
/// Peers served at the same time; one more is closed at accept so a flood of
/// half-open connections can hold at most this many threads.
pub const MAX_INFLIGHT_PEERS: usize = 32;
/// Absolute budget for one peer's handshake plus its single frame: a peer
/// that trickles bytes is cut here, not renewed per read.
pub const PEER_DEADLINE: Duration = Duration::from_secs(3);

/// Discovery wait for `msg send`: the CLI's `--wait` clamped into the IPC budget.
pub fn discovery_wait(wait_secs: Option<u64>) -> Duration {
    match wait_secs {
        None => DEFAULT_DISCOVERY_WAIT,
        Some(secs) => Duration::from_secs(secs.clamp(1, MAX_DISCOVERY_WAIT.as_secs())),
    }
}

/// Terminal messaging status information.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalMessagingInfo {
    pub role: String,
    pub desc: Option<String>,
    pub auto_enter: bool,
    /// v0.5.7: `msg join --raw` — deliveries are pasted without the sender
    /// header (a plain shell that runs them would execute the header line).
    pub raw: bool,
    pub mdns_instance: Option<String>,
    /// #87: mirror subscribers may see this terminal's screen.
    pub share_screen: bool,
}

/// Incoming message destined for a terminal.
#[derive(Debug, Clone)]
pub struct IncomingMessage {
    pub target_id: Option<String>,
    pub target_role: Option<String>,
    pub content: String,
    pub no_enter: bool,
    pub sender_host: String,
    /// v0.5.7: the sending terminal's id and joined role, as the payload
    /// names them (the sender's own claim; the receiver shows, never trusts).
    pub sender_term: Option<String>,
    pub sender_role: Option<String>,
}

/// Network work that must not run on the UI thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetJob {
    List {
        role_filter: Option<String>,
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
struct NetContext {
    peers: Arc<PeerTable>,
    master_key: MasterKey,
    hostname: String,
    /// Set by the host's `Drop`: a send waiting for the table ends at its
    /// next poll and the worker answers at once.
    shutdown: Arc<AtomicBool>,
}

impl NetContext {
    fn run(&self, job: NetJob) -> IpcResponse {
        match job {
            NetJob::List { role_filter } => {
                // The table is fed by a browse that never stops, so a list
                // answers from it at once; only an empty table (a host just
                // created, nothing resolved yet) is given a short grace.
                let seen = self.peers.generation();
                let mut peers = self.peers.snapshot();
                if peers.is_empty() && self.peers.wait_past(seen, LIST_DISCOVERY_WAIT) {
                    peers = self.peers.snapshot();
                }
                let filtered: Vec<DiscoveredPeer> = peers
                    .into_iter()
                    .filter(|p| {
                        role_filter
                            .as_deref()
                            .is_none_or(|rf| p.role.eq_ignore_ascii_case(rf))
                    })
                    .collect();
                IpcResponse::ok_with_data(format_peer_table(&filtered))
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
    /// with `--all` waits the whole `wait` window, so peers that resolve a
    /// little later are not left out (the table may still be filling on a
    /// fresh host). Either way it answers with what the table holds at the
    /// end (possibly nothing), or at once when the host is shutting down.
    fn wait_for_destinations(
        &self,
        target_id: Option<&str>,
        target_role: Option<&str>,
        all: bool,
        wait: Duration,
    ) -> Vec<DiscoveredPeer> {
        let deadline = Instant::now() + wait;
        loop {
            // Generation before snapshot: a change in between is seen by
            // `wait_past`, never lost.
            let seen = self.peers.generation();
            let peers = self.peers.snapshot();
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
        let peers =
            self.wait_for_destinations(target_id, target_role, all, discovery_wait(wait_secs));
        if self.shutdown.load(Ordering::Relaxed) {
            return Err("messaging host is shutting down".into());
        }
        let targets = select_targets(peers, target_id, target_role, all);
        if targets.is_empty() {
            return Err("no matching destination terminals found".into());
        }

        // The role travels with the payload only when the send asked for
        // one: the receiver then checks it against the role its terminal
        // joined with, so a forged record cannot steer the message.
        let requested_role = target_role.filter(|_| target_id.is_none());
        let plan = plan_deliveries(&targets, requested_role, sender, message, no_enter);
        let sent_count = deliver_plan(
            &plan,
            &self.master_key,
            JOB_BUDGET.saturating_sub(started.elapsed()),
            all,
        );

        if sent_count == 0 {
            return Err("failed to deliver message to target terminals".into());
        }

        Ok(sent_count)
    }
}

/// Delivers a plan in order within `budget`. Without `all` the first peer
/// whose connection authenticates and takes the frame is the destination
/// and the rest are left alone, so a stale or forged record that nobody
/// answers at (or that a peer without the passcode answers at) is skipped;
/// with `all` every reachable peer gets it. Answers how many took it.
pub fn deliver_plan(
    plan: &[(Vec<SocketAddr>, MessagePayload)],
    key: &MasterKey,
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
        if deliver_first_reachable(addrs, key, payload, remaining).is_some() {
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
pub fn deliver_first_reachable(
    candidates: &[SocketAddr],
    key: &MasterKey,
    payload: &MessagePayload,
    budget: Duration,
) -> Option<SocketAddr> {
    let started = Instant::now();
    for addr in candidates {
        let remaining = budget.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return None;
        }
        if send_message(*addr, key, payload, CONNECT_TIMEOUT.min(remaining)).is_ok() {
            return Some(*addr);
        }
    }
    None
}

/// The `msg list` table. The cells are TXT values of records anyone on the
/// LAN can publish; discovery already cleans them (`txt_value`) and this
/// cleans them once more, so no control character ever reaches the
/// operator's terminal through `noriba-cli`.
pub fn format_peer_table(peers: &[DiscoveredPeer]) -> String {
    const ID_WIDTH: usize = 36; // a full UUID
    let mut lines = Vec::with_capacity(peers.len() + 2);
    lines.push(format!(
        "{:<ID_WIDTH$} {:<15} {:<15} {:<6}",
        "ID", "ROLE", "HOST", "PORT"
    ));
    lines.push("-".repeat(ID_WIDTH + 1 + 15 + 1 + 15 + 1 + 6));
    for p in peers {
        lines.push(format!(
            "{:<ID_WIDTH$} {:<15} {:<15} {:<6}",
            txt_value(&p.terminal_id),
            txt_value(&p.role),
            txt_value(&p.host),
            p.port
        ));
    }
    lines.join("\n")
}

pub struct MessagingHost {
    project_name: String,
    passcode: String,
    project_hash: String,
    discovery: Arc<DiscoveryService>,
    /// Every peer of the project, fed by a browse that runs as long as the host.
    peers: Arc<PeerTable>,
    /// `Drop` lets it go without joining.
    browse: Option<BrowseHandle>,
    listener_port: u16,
    shutdown: Arc<AtomicBool>,
    listener_thread: Option<JoinHandle<()>>,
    /// `None` once `Drop` has closed the queue.
    jobs: Option<SyncSender<(NetJob, NetReply)>>,
    worker_thread: Option<JoinHandle<()>>,
    incoming_queue: Arc<Mutex<Vec<IncomingMessage>>>,
    /// Random per host; a mirror peer announcing it is ourselves.
    instance: [u8; 16],
    publishers: Arc<MirrorPublishers>,
    mirror_gate: Arc<MirrorGate>,
    /// Connects to the other noriba processes in `peers` (`None` only for a host built without one).
    watcher: Option<MirrorWatcher>,
    pub(crate) terminals: HashMap<TerminalId, TerminalMessagingInfo>,
}

impl MessagingHost {
    /// Derives the project key (Argon2id, ~100 ms), binds the port-0 listener
    /// and starts the listener and worker threads. `wake` is called whenever a
    /// message is queued, exactly like the PTY reader's `WakeFn`.
    pub fn new(
        project_name: &str,
        passcode: &str,
        wake: WakeFn,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::new_with_discovery(project_name, passcode, wake, DiscoveryService::new()?)
    }

    /// `new` with the mDNS service supplied, so a test or a host that must
    /// stay off the LAN can pass `DiscoveryService::disabled()`.
    pub fn new_with_discovery(
        project_name: &str,
        passcode: &str,
        wake: WakeFn,
        discovery: DiscoveryService,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let master_key = MasterKey::derive(project_name, passcode);
        let project_hash = master_key.project_hash();
        let discovery = Arc::new(discovery);
        let peers = PeerTable::new();
        let browse = discovery.browse_peers_continuous(&project_hash, peers.clone())?;
        let (listener, listener_port) = bind_dynamic_listener()?;
        listener.set_nonblocking(true)?;

        let shutdown = Arc::new(AtomicBool::new(false));
        let incoming_queue = Arc::new(Mutex::new(Vec::new()));
        let instance = *uuid::Uuid::new_v4().as_bytes();
        let publishers = Arc::new(MirrorPublishers::new(wake.clone()));
        let gate = Arc::new(MirrorGate {
            publishers: publishers.clone(),
            instance,
            hello: Mutex::new(hello_frame(instance, gethostname())),
            shutdown: shutdown.clone(),
            count: Arc::new(AtomicUsize::new(0)),
        });

        let watch_wake = wake.clone();
        let watch_key = master_key.clone();
        let listener_thread = {
            let shutdown = shutdown.clone();
            let queue = incoming_queue.clone();
            let master_key = master_key.clone();
            let gate = gate.clone();
            let inflight = Arc::new(AtomicUsize::new(0));
            thread::Builder::new()
                .name("noriba-messaging-listener".into())
                .spawn(move || {
                    while !shutdown.load(Ordering::Relaxed) {
                        match listener.accept() {
                            Ok((stream, _)) => {
                                if inflight.load(Ordering::Acquire) >= MAX_INFLIGHT_PEERS {
                                    tracing::debug!(
                                        "messaging: peer refused, {MAX_INFLIGHT_PEERS} already in flight"
                                    );
                                    drop(stream);
                                    continue;
                                }
                                let slot = InflightSlot::take(&inflight);
                                let queue = queue.clone();
                                let master_key = master_key.clone();
                                let wake = wake.clone();
                                let gate = gate.clone();
                                let spawned = thread::Builder::new()
                                    .name("noriba-messaging-peer".into())
                                    .spawn(move || {
                                        serve_peer(stream, &master_key, &queue, &wake, &gate, slot);
                                    });
                                if let Err(e) = spawned {
                                    tracing::warn!("messaging: cannot serve a peer: {e}");
                                }
                            }
                            Err(_) => {
                                // WouldBlock or a transient accept failure: poll again.
                                thread::sleep(Duration::from_millis(50));
                            }
                        }
                    }
                })?
        };

        let (jobs, job_rx) = mpsc::sync_channel::<(NetJob, NetReply)>(JOB_QUEUE_DEPTH);
        let worker_thread = {
            let ctx = NetContext {
                peers: peers.clone(),
                master_key,
                hostname: gethostname(),
                shutdown: shutdown.clone(),
            };
            thread::Builder::new()
                .name("noriba-messaging-net".into())
                .spawn(move || {
                    while let Ok((job, reply)) = job_rx.recv() {
                        reply(ctx.run(job));
                    }
                })?
        };

        // Last, so a failed spawn above never leaves a watcher without a host.
        let watcher = MirrorWatcher::start(
            peers.clone(),
            watch_key,
            instance,
            gethostname(),
            watch_wake,
            shutdown.clone(),
        );

        Ok(Self {
            project_name: project_name.to_string(),
            passcode: passcode.to_string(),
            project_hash,
            discovery,
            peers,
            browse: Some(browse),
            listener_port,
            shutdown,
            listener_thread: Some(listener_thread),
            jobs: Some(jobs),
            worker_thread: Some(worker_thread),
            incoming_queue,
            instance,
            publishers,
            mirror_gate: gate,
            watcher: Some(watcher),
            terminals: HashMap::new(),
        })
    }

    pub fn project_name(&self) -> &str {
        &self.project_name
    }

    pub fn passcode(&self) -> &str {
        &self.passcode
    }

    /// The project's peers as the continuous browse last saw them.
    pub fn peers(&self) -> Arc<PeerTable> {
        self.peers.clone()
    }

    pub fn listener_port(&self) -> u16 {
        self.listener_port
    }

    pub fn get_info(&self, tid: TerminalId) -> Option<&TerminalMessagingInfo> {
        self.terminals.get(&tid)
    }

    /// Every joined terminal with its role / auto-enter state.
    pub fn joined(&self) -> impl Iterator<Item = (TerminalId, &TerminalMessagingInfo)> {
        self.terminals.iter().map(|(tid, info)| (*tid, info))
    }

    pub fn join(
        &mut self,
        tid: TerminalId,
        role: &str,
        desc: Option<&str>,
        auto_enter: bool,
        raw: bool,
        share_screen: bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        // If already registered, unregister first
        if let Some(existing) = self.terminals.get(&tid)
            && let Some(inst) = &existing.mdns_instance
        {
            let _ = self.discovery.unregister(inst);
        }

        let hostname = gethostname();
        let short_id = tid.into_uuid().to_string();
        let instance = self.discovery.register_terminal(
            &self.project_hash,
            &short_id,
            role,
            &hostname,
            desc,
            self.listener_port,
        )?;

        self.publishers
            .set_sharing(*tid.into_uuid().as_bytes(), share_screen);
        self.terminals.insert(
            tid,
            TerminalMessagingInfo {
                role: role.to_string(),
                desc: desc.map(|s| s.to_string()),
                auto_enter,
                raw,
                mdns_instance: Some(instance),
                share_screen,
            },
        );

        Ok(())
    }

    pub fn leave(&mut self, tid: TerminalId) -> Result<(), Box<dyn std::error::Error>> {
        self.publishers
            .set_sharing(*tid.into_uuid().as_bytes(), false);
        if let Some(info) = self.terminals.remove(&tid)
            && let Some(inst) = &info.mdns_instance
        {
            let _ = self.discovery.unregister(inst);
        }
        Ok(())
    }

    /// Queues a discovery / delivery job for the worker thread and returns at
    /// once; `reply` runs on the worker with the answer. A full queue answers
    /// with an error immediately rather than stalling the caller.
    pub fn submit(&self, job: NetJob, reply: NetReply) {
        let Some(jobs) = &self.jobs else {
            reply(IpcResponse::err("messaging worker stopped"));
            return;
        };
        match jobs.try_send((job, reply)) {
            Ok(()) => {}
            Err(TrySendError::Full((_, reply))) => {
                reply(IpcResponse::err("messaging is busy, try again"));
            }
            Err(TrySendError::Disconnected((_, reply))) => {
                reply(IpcResponse::err("messaging worker stopped"));
            }
        }
    }

    /// This host's mirror instance id.
    pub fn instance(&self) -> [u8; 16] {
        self.instance
    }

    /// Mirror subscribers connected right now.
    pub fn viewers(&self) -> usize {
        self.publishers.viewers()
    }

    /// Replies typed on viewing machines, in arrival order (UI thread).
    pub fn take_remote_inputs(&self) -> Vec<IncomingInput> {
        self.publishers.take_inputs()
    }

    /// Answers the `Input` `seq` of `subscriber`; nothing when it is gone.
    pub fn reply_remote_input(&self, subscriber: u64, seq: u64, outcome: InputOutcome) {
        self.publishers.reply_input(subscriber, seq, outcome);
    }

    /// Test seam: pushes into the queue the subscriber reader uses (a full
    /// queue drops it). Used by the publisher-side App tests (Task 5); inert
    /// unless called.
    #[doc(hidden)]
    pub fn test_push_remote_input(&self, input: IncomingInput) {
        self.publishers.push_input(input);
    }

    /// Test seam: the `app_version` this host announces in its mirror `Hello`
    /// (for an old-peer test). Set it before any subscriber connects; inert
    /// unless called.
    #[doc(hidden)]
    pub fn test_set_mirror_app_version(&self, version: &str) {
        self.mirror_gate.set_app_version(version);
    }

    /// The terminals any subscriber asked screens for.
    pub fn mirror_wants(&self) -> HashSet<TerminalUuid> {
        self.publishers.wants()
    }

    pub fn publish_terminals(&self, all: Vec<TerminalState>, kinds: WaitKinds) {
        self.publishers.publish_terminals(all, kinds);
    }

    pub fn publish_gone(&self, id: TerminalUuid) {
        self.publishers.publish_gone(id);
    }

    pub fn publish_screen(&self, snapshot: Arc<ScreenSnapshot>) {
        self.publishers.publish_screen(snapshot);
    }

    /// What the mirror watcher collected from other hosts; the UI thread drains it.
    pub fn remote_inbox(&self) -> Arc<Mutex<RemoteInbox>> {
        self.watcher
            .as_ref()
            .map(MirrorWatcher::inbox)
            .unwrap_or_default()
    }

    pub fn set_wants(&self, peer: &PeerKey, terminals: Vec<TerminalUuid>) {
        if let Some(w) = &self.watcher {
            w.set_wants(peer, terminals);
        }
    }

    /// See `MirrorWatcher::forget_peer`.
    pub fn forget_peer(&self, peer: &PeerKey) {
        if let Some(w) = &self.watcher {
            w.forget_peer(peer);
        }
    }

    /// See `MirrorWatcher::send_remote_input`.
    pub fn send_remote_input(
        &self,
        peer: &PeerKey,
        seq: u64,
        terminal: TerminalUuid,
        action: InputAction,
    ) -> bool {
        self.watcher
            .as_ref()
            .is_some_and(|w| w.send_remote_input(peer, seq, terminal, action))
    }

    /// Test seam: see `MirrorWatcher::test_hold_input_writers`.
    #[doc(hidden)]
    pub fn test_hold_remote_input_writers(&self, hold: bool) {
        if let Some(w) = &self.watcher {
            w.test_hold_input_writers(hold);
        }
    }

    /// See `MirrorWatcher::peer_last_heard`.
    pub fn peer_last_heard(&self, peer: &PeerKey) -> Option<Instant> {
        self.watcher.as_ref()?.peer_last_heard(peer)
    }

    #[doc(hidden)]
    pub fn test_mirror_desired_len(&self) -> usize {
        self.watcher
            .as_ref()
            .map_or(0, MirrorWatcher::test_desired_len)
    }

    pub fn drain_incoming(&self) -> Vec<IncomingMessage> {
        if let Ok(mut q) = self.incoming_queue.lock() {
            std::mem::take(&mut *q)
        } else {
            Vec::new()
        }
    }
}

impl Drop for MessagingHost {
    /// Runs on the UI thread (a project rename / passcode change / delete in
    /// Phase A, or exit), so it waits only for what is bounded and short: the
    /// Goodbye acknowledgement of each join (`DAEMON_REPLY_WAIT` apiece) and
    /// the listener's next 50 ms poll. The worker is never joined: the
    /// shutdown flag cuts a send's wait for the table at its next poll, the closed
    /// queue ends the thread after that job, and the job's reply closure
    /// still answers its caller from there. The daemon's own shutdown wait
    /// happens on whichever thread drops the last `DiscoveryService`
    /// reference, which is moved off this one.
    fn drop(&mut self) {
        // Subscribers hear an empty terminal list before their connection
        // ends, so a clean quit removes this host's rows at once (spec D11).
        self.publishers.farewell_all();
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(w) = self.watcher.as_mut() {
            w.stop();
        }
        for (_, info) in self.terminals.drain() {
            if let Some(inst) = &info.mdns_instance {
                let _ = self.discovery.unregister(inst);
            }
        }
        // Closing the queue ends the worker after its current job.
        self.jobs.take();
        if let Some(handle) = self.listener_thread.take() {
            let _ = handle.join();
        }
        // Detach the worker; it only holds the peer table now.
        self.worker_thread.take();
        // Raises the browse's stop flag and detaches it (never joins).
        self.browse.take();
        // Shut the daemon down (Goodbye for anything left, `DaemonStatus::
        // Shutdown` wait) away from this thread.
        let discovery =
            std::mem::replace(&mut self.discovery, Arc::new(DiscoveryService::disabled()));
        let spawned = thread::Builder::new()
            .name("noriba-messaging-shutdown".into())
            .spawn(move || drop(discovery));
        if let Err(e) = spawned {
            tracing::warn!("messaging: daemon shutdown runs inline: {e}");
        }
    }
}

/// Counts one peer being served; released when the worker ends, however it ends.
struct InflightSlot(Arc<AtomicUsize>);

impl InflightSlot {
    fn take(counter: &Arc<AtomicUsize>) -> Self {
        counter.fetch_add(1, Ordering::AcqRel);
        Self(counter.clone())
    }
}

impl Drop for InflightSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// One accepted peer: authenticate, read its single frame, queue it and wake
/// the app. Everything is bounded by `PEER_DEADLINE`.
fn serve_peer(
    stream: std::net::TcpStream,
    master_key: &MasterKey,
    queue: &Mutex<Vec<IncomingMessage>>,
    wake: &WakeFn,
    gate: &MirrorGate,
    slot: InflightSlot,
) {
    let _ = stream.set_nonblocking(false);
    let mut stream = DeadlineStream::new(stream, Instant::now() + PEER_DEADLINE);
    let (session_key, kind) = match server_handshake_any(&mut stream, master_key) {
        Ok(k) => k,
        Err(e) => {
            tracing::debug!("messaging handshake rejected: {e}");
            return;
        }
    };
    if kind == HandshakeKind::Mirror {
        // A subscriber lives on its own threads: free the in-flight slot now.
        drop(slot);
        gate.accept(stream.into_inner(), session_key);
        return;
    }
    let _slot = slot;
    let Ok(payload) = read_encrypted_frame(&mut stream, &session_key) else {
        return;
    };
    if let Ok(mut q) = queue.lock() {
        q.push(IncomingMessage {
            target_id: payload.target_id,
            target_role: payload.target_role,
            content: payload.content,
            no_enter: payload.no_enter,
            sender_host: payload.sender_host,
            sender_term: payload.sender_term,
            sender_role: payload.sender_role,
        });
        drop(q);
        wake();
    }
}

/// The join state of `tid` in whichever project host it joined.
pub fn info_for(
    hosts: &HashMap<ProjectId, MessagingHost>,
    tid: TerminalId,
) -> Option<&TerminalMessagingInfo> {
    hosts.values().find_map(|h| h.get_info(tid))
}

#[doc(hidden)]
pub fn gethostname() -> String {
    #[cfg(windows)]
    {
        std::env::var("COMPUTERNAME").unwrap_or_else(|_| "unknown-host".to_string())
    }
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        let res = unsafe { libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) };
        if res == 0 {
            let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            if let Ok(name) = std::str::from_utf8(&buf[..len]) {
                let trimmed = name.trim();
                let clean = trimmed.strip_suffix(".local").unwrap_or(trimmed);
                if !clean.is_empty() {
                    return clean.to_string();
                }
            }
        }
        std::env::var("HOSTNAME").unwrap_or_else(|_| "unknown-host".to_string())
    }
    #[cfg(not(any(windows, unix)))]
    {
        std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "unknown-host".to_string())
    }
}
