//! Background messaging host: discovery, TCP listener, message receiving & sending.
//!
//! Threads: the listener thread accepts peers (handshake plus one frame each),
//! queues the payload and wakes the app so Phase A drains it; the network
//! worker runs the discovery / delivery jobs that Phase A submits and answers
//! through the job's reply closure. Nothing here blocks the UI thread, and a
//! job always answers inside `REPLY_TIMEOUT` (the IPC connection gives up at
//! that point), so `--wait` is clamped to `MAX_DISCOVERY_WAIT`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use noriba_messaging::crypto::{MasterKey, project_tag};
use noriba_messaging::discovery::{BrowseHandle, DiscoveryService};
use noriba_messaging::net::bind_dynamic_listener;
use noriba_messaging::peers::PeerTable;

use noriba_pty::WakeFn;
use noriba_viewer::protocol::IpcResponse;
use zeroize::Zeroizing;

use super::admission::Admission;
use super::directory::Directory;
use super::guard::ProjectGuard;
use super::host_cleanup::{self, CleanupEvent, CleanupSeams};
use super::host_parts::HostParts;
use super::mirror_publish::{MirrorGate, MirrorPublishers, hello_frame};
use super::mirror_watch::{MirrorWatcher, OwnHost, WatchTimings};
use super::registry::Registry;
use super::watch_targets::WatchTargets;
use crate::state::ids::{ProjectId, TerminalId};
use host_serve::{ServeCtx, accept_loop};
use net_jobs::NetContext;
pub use net_jobs::{NetJob, NetReply};
#[cfg(any(test, feature = "test-support"))]
pub use net_send::SendKit;
pub use net_send::{
    Destination, ID_PREFIX_MIN, Selection, SelectionKind, SendEnv, Sender, TriedKey, deliver_plan,
    full_uuid_match, job_expired, local_message, local_payload, plan_payloads, select,
    select_destinations, send_to,
};
pub use send_report::{
    Attempt, PlanReport, SendAnswer, SendFailure, SendReport, local_hhmm, paused_text,
};

/// How long `msg list` waits for a PC that may be about to appear (no other PC in the directory, a dial or claim pending).
pub const LIST_DISCOVERY_WAIT: Duration = Duration::from_millis(500);
/// How long `msg send` waits for a destination without `--wait`.
pub const DEFAULT_DISCOVERY_WAIT: Duration = Duration::from_secs(2);
/// Upper bound of `--wait`: discovery plus one delivery must fit in `REPLY_TIMEOUT`.
pub const MAX_DISCOVERY_WAIT: Duration = Duration::from_secs(3);
/// How long a dropped host's cleanup waits for the subscriber writers to flush the farewell before it ends the epoch.
const FAREWELL_FLUSH_WAIT: Duration = Duration::from_millis(500);
/// Jobs queued beyond this are refused at once instead of piling up.
const JOB_QUEUE_DEPTH: usize = 16;
/// Absolute budget for one peer's handshake plus its single frame, counted from the accept: a peer
/// that trickles bytes is cut here, not renewed per read. (Its msg1 has the admission's shorter limit.)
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
    /// The credential epoch the queue accepted it under (stamped by `IncomingQueue`, never by the producer): Phase A
    /// drops a message whose epoch is not the project's live one.
    pub epoch: u64,
}

pub struct MessagingHost {
    project_name: String,
    /// Wiped when the host drops (spec 4 item 13).
    passcode: Zeroizing<String>,
    project_tag: String,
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
    incoming_queue: Arc<IncomingQueue>,
    /// Random per host; a mirror peer announcing it is ourselves.
    instance: [u8; 16],
    pub(super) publishers: Arc<MirrorPublishers>,
    mirror_gate: Arc<MirrorGate>,
    /// The project's guard, admission and authenticated directory (they outlive this host) and the registry of
    /// this host's credential epoch.
    parts: HostParts,
    /// Peer threads the accept loop has started (`peer_threads_spawned`).
    peer_threads: Arc<AtomicUsize>,
    /// Connects to the other noriba processes in `peers` (`None` only for a host built without one).
    watcher: Option<MirrorWatcher>,
    /// Shared with the worker: how long `msg list` waits for a PC that may be about to appear.
    #[cfg(any(test, feature = "test-support"))]
    list_wait_ms: Arc<AtomicU64>,
    /// Shared with the worker: runs between the handshake and the body of every `msg send` (test seam).
    #[cfg(any(test, feature = "test-support"))]
    send_hook: net_jobs::SendHook,
    pub(crate) terminals: HashMap<TerminalId, TerminalMessagingInfo>,
}

impl MessagingHost {
    /// Derives the project key (Argon2id, ~100 ms), binds the port-0 listener
    /// and starts the listener and worker threads. `wake` is called whenever a
    /// message is queued, exactly like the PTY reader's `WakeFn`.
    pub fn new(
        project_name: &str,
        passcode: Zeroizing<String>,
        wake: WakeFn,
        parts: HostParts,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::new_with_discovery(
            project_name,
            passcode,
            wake,
            DiscoveryService::new()?,
            parts,
        )
    }

    /// `new` with the mDNS service supplied, so a test or a host that must
    /// stay off the LAN can pass `DiscoveryService::disabled()`.
    pub fn new_with_discovery(
        project_name: &str,
        passcode: Zeroizing<String>,
        wake: WakeFn,
        discovery: DiscoveryService,
        parts: HostParts,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::build(
            project_name,
            passcode,
            wake,
            discovery,
            parts,
            bind_dynamic_listener,
        )
    }

    /// `new_with_discovery` listening on `port` instead of an ephemeral one: a test that restarts a peer at the
    /// address its neighbours already know (a restarted process gets a new instance but, here, the same address).
    /// Loopback only (127.0.0.1): a test seam, never reachable from the LAN.
    #[cfg(any(test, feature = "test-support"))]
    pub fn new_with_discovery_on_port(
        project_name: &str,
        passcode: Zeroizing<String>,
        wake: WakeFn,
        discovery: DiscoveryService,
        parts: HostParts,
        port: u16,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::build(project_name, passcode, wake, discovery, parts, move || {
            let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))?;
            let bound = listener.local_addr()?.port();
            Ok((listener, bound))
        })
    }

    /// The one constructor: `bind` supplies the listener and its port.
    fn build(
        project_name: &str,
        passcode: Zeroizing<String>,
        wake: WakeFn,
        discovery: DiscoveryService,
        parts: HostParts,
        bind: impl FnOnce() -> Result<(std::net::TcpListener, u16), Box<dyn std::error::Error>>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let master_key = MasterKey::derive(project_name, &passcode);
        let project_tag = project_tag(project_name);
        let discovery = Arc::new(discovery);
        let peers = PeerTable::new();
        // The table's caps spare the records that point at an address of the authenticated roster (spec 5.4).
        let roster = parts.directory.clone();
        peers.set_protected(Arc::new(move |addr| roster.holds_addr(addr)));
        let browse = discovery.browse_peers_continuous(&project_tag, peers.clone())?;
        let (listener, listener_port) = bind()?;
        listener.set_nonblocking(true)?;

        let shutdown = Arc::new(AtomicBool::new(false));
        let incoming_queue = Arc::new(IncomingQueue::new(wake.clone(), parts.guard.clone()));
        let instance = *uuid::Uuid::new_v4().as_bytes();
        // A guard that has no owner yet learns this host's instance. A guard that has one keeps it: tickets are bound
        // to the owner, and a host that is built but never installed (a rename superseded by a newer one) must not end
        // the installed host's tickets. The App hands the instance over when it installs the host (`adopt_instance`).
        parts.guard.set_own_instance_if_unset(instance);
        let publishers = Arc::new(MirrorPublishers::new(wake.clone()));
        let gate = Arc::new(MirrorGate {
            publishers: publishers.clone(),
            instance,
            hello: Mutex::new(hello_frame(instance, gethostname(), listener_port)),
            shutdown: shutdown.clone(),
            guard: parts.guard.clone(),
            net: parts.net.clone(),
            registry: parts.registry.clone(),
        });

        let watch_wake = wake.clone();
        let watch_key = master_key.clone();
        let peer_threads = Arc::new(AtomicUsize::new(0));
        let serve = Arc::new(ServeCtx {
            shutdown: shutdown.clone(),
            queue: incoming_queue.clone(),
            key: master_key.clone(),
            own: instance,
            wake: wake.clone(),
            mirror_gate: gate.clone(),
            guard: parts.guard.clone(),
            admission: parts.admission.clone(),
            registry: parts.registry.clone(),
            stall: host_cleanup::seams().listener_stall,
            spawned: peer_threads.clone(),
        });
        let own_port = noriba_messaging::route::register_own_listener(listener_port, project_name);
        let listener_thread = thread::Builder::new()
            .name("noriba-messaging-listener".into())
            .spawn(move || {
                // Registered for as long as the accept loop (and so the bound port) lives.
                let _own_port = own_port;
                accept_loop(listener, serve)
            })?;

        // The watcher fills this candidate table; the worker only reads counts from it (`msg list` footer).
        let candidates = Arc::new(Mutex::new(WatchTargets::new()));
        let list_wait_ms = Arc::new(AtomicU64::new(LIST_DISCOVERY_WAIT.as_millis() as u64));
        #[cfg(any(test, feature = "test-support"))]
        let send_hook = net_jobs::SendHook::default();
        let (jobs, job_rx) = mpsc::sync_channel::<(NetJob, NetReply)>(JOB_QUEUE_DEPTH);
        let worker_thread = {
            let ctx = NetContext {
                master_key,
                instance,
                listener_port,
                hostname: gethostname(),
                shutdown: shutdown.clone(),
                guard: parts.guard.clone(),
                net: parts.net.clone(),
                named: parts.named.clone(),
                #[cfg(feature = "test-support")]
                connector: parts.connector.clone(),
                directory: parts.directory.clone(),
                registry: parts.registry.clone(),
                wake: wake.clone(),
                incoming: incoming_queue.clone(),
                candidates: candidates.clone(),
                list_wait_ms: list_wait_ms.clone(),
                #[cfg(any(test, feature = "test-support"))]
                send_hook: send_hook.clone(),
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
        let watcher = MirrorWatcher::start_with_targets(
            peers.clone(),
            watch_key,
            OwnHost {
                instance,
                hostname: gethostname(),
                listen_port: listener_port,
                tag: noriba_messaging::lookup::tag_bytes(&project_tag).unwrap_or_default(),
            },
            watch_wake,
            shutdown.clone(),
            parts.clone(),
            WatchTimings::default(),
            candidates,
        );

        Ok(Self {
            project_name: project_name.to_string(),
            passcode,
            project_tag,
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
            parts,
            peer_threads,
            #[cfg(any(test, feature = "test-support"))]
            list_wait_ms,
            #[cfg(any(test, feature = "test-support"))]
            send_hook,
            watcher: Some(watcher),
            terminals: HashMap::new(),
        })
    }

    /// `new_with_discovery` with a plain `&str` passcode and the default standalone parts (tests).
    #[cfg(any(test, feature = "test-support"))]
    pub fn new_for_test(
        project_name: &str,
        passcode: &str,
        wake: WakeFn,
        discovery: DiscoveryService,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::new_with_discovery(
            project_name,
            Zeroizing::new(passcode.to_string()),
            wake,
            discovery,
            HostParts::standalone(),
        )
    }

    pub fn project_name(&self) -> &str {
        &self.project_name
    }

    pub fn passcode(&self) -> &str {
        &self.passcode
    }

    /// How many peer threads the accept loop has started: one per admitted connection, none for a refused one.
    pub fn peer_threads_spawned(&self) -> usize {
        self.peer_threads.load(Ordering::Relaxed)
    }

    /// The project's guard (the same state every host of the project shares).
    pub fn guard(&self) -> &ProjectGuard {
        &self.parts.guard
    }

    pub fn admission(&self) -> &Arc<Admission> {
        &self.parts.admission
    }

    /// The project's authenticated roster.
    pub fn directory(&self) -> &Arc<Directory> {
        &self.parts.directory
    }

    /// The registry of this host's credential epoch; `cutover` ends the epoch's transports.
    pub fn registry(&self) -> &Arc<Registry> {
        &self.parts.registry
    }

    /// Test seam: the `msg list` wait for a PC that may be about to appear (default `LIST_DISCOVERY_WAIT`), so a
    /// timing test can keep its outcomes a second apart.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_list_wait(&self, wait: Duration) {
        self.list_wait_ms
            .store(wait.as_millis() as u64, Ordering::Relaxed);
    }

    /// Test seam: `hook` runs between the handshake and the body of every `msg send` this host makes, so a test
    /// can let a peer's reset arrive before the first write (an `Unknown` that does not depend on buffering).
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_send_hook(&self, hook: impl Fn() + Send + Sync + 'static) {
        *self
            .send_hook
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Arc::new(hook));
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
            &self.project_tag,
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

    pub fn drain_incoming(&self) -> Vec<IncomingMessage> {
        self.incoming_queue.drain()
    }

    /// Queue a message from a terminal of this same host (spec 5.3 same-noriba): no TCP, no crypto, and the
    /// receiver's checks (UUID, requested role, sanitation, delivery queue) are the ones a network message
    /// gets in `sync_messaging_incoming`. `false` when the queue is full. Never waits.
    pub fn enqueue_local(&self, msg: IncomingMessage) -> bool {
        self.incoming_queue.push(msg)
    }

    /// Test seam: queues `msg` under an explicit credential epoch stamp, as a producer of that epoch would have.
    #[doc(hidden)]
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_push_incoming_at(&self, mut msg: IncomingMessage, epoch: u64) -> bool {
        msg.epoch = epoch;
        self.incoming_queue.push_stamped(msg)
    }

    /// How many incoming messages were dropped because the queue was full.
    pub fn incoming_dropped(&self) -> u64 {
        self.incoming_queue.dropped()
    }
}

impl Drop for MessagingHost {
    /// Runs on the UI thread (a project rename / passcode change / delete in
    /// Phase A, or exit), so it keeps only bounded, short work here: the
    /// farewell and the flags, closing the job queue and detaching the
    /// worker, watcher and browse. The accept-thread join and the mDNS
    /// unregisters (each waits for the daemon's confirmation, up to
    /// `DAEMON_REPLY_WAIT`) plus the daemon's own shutdown wait run on a
    /// cleanup thread (`host_cleanup`); if that thread cannot be spawned the
    /// work is detached and logged, still without a wait. Only app exit waits
    /// for cleanups, with a short bound. The worker is never joined: the
    /// shutdown flag cuts a send's wait for the table at its next poll, the closed
    /// queue ends the thread after that job, and the job's reply closure
    /// still answers its caller from there.
    fn drop(&mut self) {
        // Subscribers hear an empty terminal list before their connection
        // ends, so a clean quit removes this host's rows at once (spec D11).
        self.publishers.farewell_all();
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(w) = self.watcher.as_mut() {
            w.stop();
        }
        // Closing the queue ends the worker after its current job.
        self.jobs.take();
        // Detach the worker; it only holds shared tables now.
        self.worker_thread.take();
        // Raises the browse's stop flag and detaches it (never joins).
        self.browse.take();
        let work = CleanupWork {
            listener: self.listener_thread.take(),
            instances: self
                .terminals
                .drain()
                .filter_map(|(_, info)| info.mdns_instance)
                .collect(),
            discovery: std::mem::replace(
                &mut self.discovery,
                Arc::new(DiscoveryService::disabled()),
            ),
            publishers: self.publishers.clone(),
            registry: self.parts.registry.clone(),
            seams: host_cleanup::seams(),
        };
        host_cleanup::tracker().spawn(work, CleanupWork::run, CleanupWork::detach);
    }
}

/// What a dropped host leaves for its cleanup thread: everything that waits.
struct CleanupWork {
    listener: Option<JoinHandle<()>>,
    /// The mDNS instances of the joined terminals.
    instances: Vec<String>,
    /// The last reference normally; dropping it shuts the daemon down (with its wait).
    discovery: Arc<DiscoveryService>,
    /// The subscribers the farewell went to, and the registry of this host's credential epoch: the epoch is cut over
    /// once the farewell is flushed (a host dropped after a cutover finds nothing to flush).
    publishers: Arc<MirrorPublishers>,
    registry: Arc<Registry>,
    seams: CleanupSeams,
}

impl CleanupWork {
    /// On the cleanup thread: let the subscribers' farewell leave (at most `FAREWELL_FLUSH_WAIT`), cut the
    /// epoch over, join the accept thread, say Goodbye for each terminal, then let the daemon shut down.
    fn run(self) {
        let probe = |ev: CleanupEvent| {
            if let Some(p) = &self.seams.probe {
                let _ = p.send(ev);
            }
        };
        // The farewell leaves before the epoch ends: a write after a cutover is refused, so a host dropped for an
        // exit or a deleted project says goodbye first (a passcode change cuts over before the drop and says none).
        // The wait is bounded; the cutover then ends every transport of the epoch whatever is left.
        self.publishers
            .wait_writers_idle(self.seams.farewell_flush.unwrap_or(FAREWELL_FLUSH_WAIT));
        self.registry.cutover();
        if let Some(handle) = self.listener {
            let _ = handle.join();
            probe(CleanupEvent::Joined(thread::current().id()));
        }
        if !self.seams.unregister_stall.is_zero() {
            thread::sleep(self.seams.unregister_stall);
        }
        for inst in &self.instances {
            let _ = self.discovery.unregister(inst);
        }
        probe(CleanupEvent::Unregistered(thread::current().id()));
        drop(self.discovery);
    }

    /// On the dropping thread, when no cleanup thread could be spawned: nothing here may wait.
    /// The accept thread is detached (it ends at its next poll, the shutdown flag is up) and the
    /// daemon is told to stop without waiting for its confirmation.
    fn detach(self) {
        // No thread to wait on: the epoch ends at once and the farewell may not have gone out.
        self.registry.cutover();
        drop(self.listener);
        if let Ok(mut discovery) = Arc::try_unwrap(self.discovery) {
            discovery.shutdown_without_wait();
        }
        if let Some(p) = &self.seams.probe {
            let _ = p.send(CleanupEvent::Detached);
        }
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

#[path = "host_mirror.rs"]
mod host_mirror;
#[path = "incoming.rs"]
mod incoming;
pub use incoming::{INCOMING_QUEUE_CAP, IncomingQueue};
#[path = "host_serve.rs"]
mod host_serve;
#[cfg(test)]
#[path = "incoming_tests.rs"]
mod incoming_tests;
#[path = "net_jobs.rs"]
mod net_jobs;
#[path = "net_send.rs"]
mod net_send;
#[path = "send_report.rs"]
mod send_report;
