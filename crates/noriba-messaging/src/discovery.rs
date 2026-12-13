//! mDNS discovery and ZeroConf service registration for noriba-messaging.

use crate::peers::{PeerEvent, PeerTable};
use mdns_sd::{
    DaemonStatus, ResolvedService, ServiceDaemon, ServiceEvent, ServiceInfo, UnregisterStatus,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

pub const SERVICE_TYPE: &str = "_noriba._tcp.local.";

/// Hex characters of the project tag that form the DNS-SD subtype label
/// (spec §3.1). A DNS label holds at most 63 bytes, so the full 64-hex tag
/// (SHA-256, see `crypto::project_tag`) does not fit behind the leading `_`;
/// 32 hex (128 bits) still tells projects apart, and the TXT `project`
/// carries the full tag.
pub const SUBTYPE_TAG_LEN: usize = 32;

/// `_<project_tag[..32]>._sub._noriba._tcp.local.`: the subtype a terminal
/// registers under (spec §3.1), so a generic DNS-SD browser can narrow to
/// one project. noriba's own browse does NOT query it (see
/// [`DiscoveryService::browse_peers_continuous`]) and relies on the TXT `project`.
pub fn subtype_domain(project_tag: &str) -> String {
    let short: String = project_tag.chars().take(SUBTYPE_TAG_LEN).collect();
    format!("_{short}._sub.{SERVICE_TYPE}")
}

/// How long `unregister` / `shutdown` wait for the daemon thread to confirm.
/// The daemon handles a command on its next loop turn, so this is only hit
/// when the thread is wedged; the caller then carries on without the
/// confirmation rather than hanging the UI thread that drops a host.
pub const DAEMON_REPLY_WAIT: Duration = Duration::from_secs(1);

/// Properties of a discovered terminal peer.
#[derive(Debug, Clone, PartialEq)]
pub struct DiscoveredPeer {
    pub instance_name: String,
    pub project_tag: String,
    pub terminal_id: String,
    pub role: String,
    pub host: String,
    pub desc: Option<String>,
    pub port: u16,
    pub addresses: Vec<std::net::IpAddr>,
}

/// Longest TXT value kept per field (a UUID is 36 chars; hostnames are
/// capped at 63 per label anyway).
pub const MAX_TXT_VALUE_CHARS: usize = 64;

/// Clean one TXT value of a browsed record. Registering under a project
/// needs only its broadcast tag, so every value is text from an
/// unauthenticated LAN peer that `msg list` later writes into the
/// operator's terminal: drop every control character (ESC and the other
/// C0 controls, DEL, the C1 range incl. an 8-bit CSI) and cap the length.
pub fn txt_value(raw: &str) -> String {
    raw.chars()
        .filter(|&c| !is_control_char(c))
        .take(MAX_TXT_VALUE_CHARS)
        .collect()
}

/// C0 controls, DEL and the C1 range (incl. the 8-bit CSI): the characters
/// [`txt_value`] strips and [`validate_role`] refuses.
fn is_control_char(c: char) -> bool {
    c.is_control() || ('\u{80}'..='\u{9f}').contains(&c)
}

/// Checks a terminal role before it is advertised or stored (#44). A role
/// is one short token: non-empty, at most [`MAX_TXT_VALUE_CHARS`] characters,
/// no whitespace, no `@`, no `[` or `]`, and no control or C1 characters.
/// The `Err` text is a bare reason; callers add their own context.
pub fn validate_role(role: &str) -> Result<(), &'static str> {
    if role.is_empty() {
        return Err("must not be empty");
    }
    if role.chars().count() > MAX_TXT_VALUE_CHARS {
        return Err("must be at most 64 characters");
    }
    if role.chars().any(char::is_whitespace) {
        return Err("must not contain whitespace");
    }
    if role.contains('@') {
        return Err("must not contain \"@\"");
    }
    if role.contains(['[', ']']) {
        return Err("must not contain \"[\" or \"]\"");
    }
    if role.chars().any(is_control_char) {
        return Err("must not contain control characters");
    }
    Ok(())
}

/// `{terminal_id}_{port}` (spec §3.1).
fn instance_name(terminal_id: &str, port: u16) -> String {
    format!("{terminal_id}_{port}")
}

/// The SRV host of one daemon (spec §5.1): `noriba-<8 hex>.local.`, random per
/// daemon, so it never claims the OS hostname (the OS's own mDNS responder
/// owns that) nor collides with a PC of the same name. TXT `host` keeps the
/// display name.
fn new_host_label() -> String {
    format!("noriba-{:08x}.local.", rand::random::<u32>())
}

/// The service record of one terminal: base type `SERVICE_TYPE`, the
/// project's subtype, the daemon's `host_label` as SRV host, TXT `project` /
/// `id` / `role` / `host` / `desc`.
fn terminal_service_info(
    project_tag: &str,
    terminal_id: &str,
    role: &str,
    host_name: &str,
    host_label: &str,
    desc: Option<&str>,
    port: u16,
) -> Result<ServiceInfo, Box<dyn std::error::Error>> {
    let mut properties = HashMap::new();
    properties.insert("project".to_string(), project_tag.to_string());
    properties.insert("id".to_string(), terminal_id.to_string());
    properties.insert("role".to_string(), role.to_string());
    properties.insert("host".to_string(), host_name.to_string());
    if let Some(d) = desc {
        properties.insert("desc".to_string(), d.to_string());
    }
    let mut info = ServiceInfo::new(
        &subtype_domain(project_tag),
        &instance_name(terminal_id, port),
        host_label,
        "",
        port,
        properties,
    )?
    .enable_addr_auto();
    // #237: a probe makes mdns-sd 0.21.5 rename the service when it hears its
    // own announcement after a network change (it does not filter its own
    // packets), and a browser then loses the old name 120 s later. The
    // instance name carries the terminal UUID and the host label is random,
    // so there is nothing to defend by probing.
    info.set_requires_probe(false);
    Ok(info)
}

/// Converts a resolved record into a peer. A record of another project (TXT
/// `project` missing or different) is `None`; every TXT value goes through
/// [`txt_value`].
pub(crate) fn peer_from_resolved(
    info: &ResolvedService,
    project_tag: &str,
) -> Option<DiscoveredPeer> {
    let tag = info.get_property_val_str("project")?;
    if tag != project_tag {
        return None;
    }
    Some(DiscoveredPeer {
        instance_name: info.get_fullname().to_string(),
        project_tag: tag.to_string(),
        terminal_id: txt_value(info.get_property_val_str("id").unwrap_or("?")),
        role: txt_value(info.get_property_val_str("role").unwrap_or("?")),
        host: txt_value(info.get_property_val_str("host").unwrap_or("?")),
        desc: info.get_property_val_str("desc").map(txt_value),
        port: info.get_port(),
        addresses: info
            .get_addresses()
            .iter()
            .map(|a| a.to_ip_addr())
            .collect(),
    })
}

/// The browse thread re-issues its browse when this long has passed since the
/// last one (#237 spec §5.2). mdns-sd's own re-query backs off to 3600 s, so
/// without it a peer whose announcements were lost can stay unseen for an hour.
pub const REQUERY_EVERY: Duration = Duration::from_secs(5 * 60);

/// A wall-clock step at least this large between two turns of the browse
/// loop (at most 150 ms apart) means the process was suspended, i.e. the host
/// slept: the browse is re-issued at once. A forward clock correction of 30 s
/// or more counts too and only costs one extra browse. Same code on Windows
/// and macOS.
pub const CLOCK_JUMP: Duration = Duration::from_secs(30);

/// When the browse thread re-issues its browse; tests shorten it.
#[derive(Clone)]
pub(crate) struct BrowseTiming {
    pub(crate) requery_every: Duration,
    pub(crate) clock_jump: Duration,
    pub(crate) now_wall: Arc<dyn Fn() -> SystemTime + Send + Sync>,
}

impl Default for BrowseTiming {
    fn default() -> Self {
        Self {
            requery_every: REQUERY_EVERY,
            clock_jump: CLOCK_JUMP,
            now_wall: Arc::new(SystemTime::now),
        }
    }
}

/// Why the loop re-issues the browse now, if it should: `wake` when the wall
/// clock stepped `clock_jump` or more since the previous turn (`None` = it went
/// back, which is no wake), else `interval` once `requery_every` has passed.
fn requery_reason(
    since_browse: Duration,
    wall_step: Option<Duration>,
    timing: &BrowseTiming,
) -> Option<&'static str> {
    if wall_step.is_some_and(|step| step >= timing.clock_jump) {
        Some("wake")
    } else if since_browse >= timing.requery_every {
        Some("interval")
    } else {
        None
    }
}

/// Applies one browse event to the table: a resolved record of this project is
/// merged in, an evicted one removed, everything else is ignored.
fn apply_event(event: ServiceEvent, project_tag: &str, table: &PeerTable) {
    match event {
        ServiceEvent::ServiceResolved(info) => {
            if let Some(peer) = peer_from_resolved(&info, project_tag) {
                table.apply(PeerEvent::Resolved(peer));
            }
        }
        ServiceEvent::ServiceRemoved(_, fullname) => {
            table.apply(PeerEvent::Removed { fullname });
        }
        _ => {}
    }
}

/// Applies every event `next` yields until it returns `None`.
fn drain_events(
    mut next: impl FnMut() -> Option<ServiceEvent>,
    project_tag: &str,
    table: &PeerTable,
) {
    while let Some(event) = next() {
        apply_event(event, project_tag, table);
    }
}

/// Re-issues the browse: the receiver being retired is kept in `old` rather
/// than dropped, because events the daemon addressed to it (above all a
/// `ServiceRemoved`, which no cache replay brings back) may still be queued or
/// still on their way. An `old` still held from an earlier re-issue is drained
/// first. On error nothing changes.
fn swap_browse(
    daemon: &ServiceDaemon,
    receiver: &mut mdns_sd::Receiver<ServiceEvent>,
    old: &mut Option<mdns_sd::Receiver<ServiceEvent>>,
    project_tag: &str,
    table: &PeerTable,
) -> mdns_sd::Result<()> {
    let next = daemon.browse(SERVICE_TYPE)?;
    if let Some(held) = old.take() {
        drain_events(|| held.try_recv().ok(), project_tag, table);
    }
    *old = Some(std::mem::replace(receiver, next));
    Ok(())
}

/// A running continuous browse.
pub struct BrowseHandle {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    requeries: Arc<AtomicU64>,
}

impl BrowseHandle {
    /// How many times the thread re-issued its browse (interval or wake).
    pub fn requery_count(&self) -> u64 {
        self.requeries.load(Ordering::Relaxed)
    }

    /// Ends the browse thread and waits for it (at most one 150 ms receive
    /// turn). Meant for tests and non-UI threads: `Drop` never joins. The
    /// daemon's browse is left running, see
    /// [`DiscoveryService::browse_peers_continuous`].
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for BrowseHandle {
    /// Only raises the stop flag and detaches the thread, which exits within
    /// one receive turn: a host owning the handle is dropped on the UI
    /// thread, which must never join.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        drop(self.thread.take());
    }
}

pub struct DiscoveryService {
    /// `None`: a disabled service that registers nothing and finds nobody
    /// (tests, or a host that must stay off the LAN).
    daemon: Option<ServiceDaemon>,
    /// The SRV host every terminal of this daemon registers under (see
    /// [`new_host_label`]); one daemon, one host name (a process runs one
    /// daemon per passcoded project).
    host_label: String,
}

impl DiscoveryService {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let daemon = ServiceDaemon::new()?;
        Ok(Self {
            daemon: Some(daemon),
            host_label: new_host_label(),
        })
    }

    /// A service that never touches the network: `register_terminal` hands
    /// back the instance name without announcing it, `unregister` is a no-op
    /// and browsing finds nobody.
    pub fn disabled() -> Self {
        Self {
            daemon: None,
            host_label: new_host_label(),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.daemon.is_some()
    }

    /// Registers a terminal as an mDNS service on LAN.
    pub fn register_terminal(
        &self,
        project_tag: &str,
        terminal_id: &str,
        role: &str,
        host_name: &str,
        desc: Option<&str>,
        port: u16,
    ) -> Result<String, Box<dyn std::error::Error>> {
        let instance_name = instance_name(terminal_id, port);
        let Some(daemon) = &self.daemon else {
            return Ok(instance_name);
        };
        let service_info = terminal_service_info(
            project_tag,
            terminal_id,
            role,
            host_name,
            &self.host_label,
            desc,
            port,
        )?;
        daemon.register(service_info)?;
        Ok(instance_name)
    }

    /// Unregisters an active service and returns once the daemon has sent
    /// the Goodbye (TTL = 0) for it; the daemon repeats that Goodbye once
    /// 120 ms later on its own. An instance the daemon does not know is an
    /// error, as is a daemon that stays silent for `DAEMON_REPLY_WAIT`.
    pub fn unregister(&self, instance_name: &str) -> Result<(), Box<dyn std::error::Error>> {
        let Some(daemon) = &self.daemon else {
            return Ok(());
        };
        let full_service_name = format!("{}.{}", instance_name, SERVICE_TYPE);
        let status = daemon.unregister(&full_service_name)?;
        match status.recv_timeout(DAEMON_REPLY_WAIT) {
            Ok(UnregisterStatus::OK) => Ok(()),
            Ok(UnregisterStatus::NotFound) => {
                Err(format!("mDNS service {full_service_name} is not registered").into())
            }
            Err(_) => Err("mDNS daemon did not acknowledge the unregister".into()),
        }
    }

    /// Stops the daemon thread: it says Goodbye for every service still
    /// registered, ends its browses and releases the mDNS socket. Waits up to
    /// `DAEMON_REPLY_WAIT` for the confirmation. Afterwards the service
    /// behaves like `disabled()`; a second call is a no-op. `Drop` calls this.
    pub fn shutdown(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let Some(daemon) = self.daemon.take() else {
            return Ok(());
        };
        let status = daemon.shutdown()?;
        match status.recv_timeout(DAEMON_REPLY_WAIT) {
            Ok(DaemonStatus::Shutdown) => Ok(()),
            Ok(_) => Err("mDNS daemon reports it is still running".into()),
            Err(_) => Err("mDNS daemon did not acknowledge the shutdown".into()),
        }
    }

    /// `shutdown` for a thread that must not wait (a host dropped on the UI thread whose cleanup
    /// thread could not be spawned): asks the daemon to stop and returns at once, so the Goodbye for
    /// every registered service still goes out on the daemon's own thread. Afterwards the service
    /// behaves like `disabled()`.
    pub fn shutdown_without_wait(&mut self) {
        if let Some(daemon) = self.daemon.take() {
            // The confirmation receiver is dropped unread; the daemon ignores a closed reply.
            let _ = daemon.shutdown();
        }
    }

    /// Browses this project's peers for as long as the handle lives, feeding
    /// `table`: a resolved record is applied (addresses merge per fullname)
    /// and an evicted one removed.
    ///
    /// The query goes to the base `SERVICE_TYPE`, never to the project's
    /// subtype: mdns-sd (0.21.5) answers a subtype PTR question with the
    /// base-type PTR in the answer section and the subtype PTR only among
    /// the additionals, and a browsing daemon ignores a reply whose answers
    /// name none of its queries, so a subtype browse found a peer only when
    /// it happened to catch that peer's unsolicited announcement (v0.5.4:
    /// `msg list` was empty on both OSes). The TXT `project` match is what
    /// keeps other projects out.
    ///
    /// The browse never calls `stop_browse`: ending it empties the daemon's
    /// cache, and the point here is to keep what was learned. It ends with
    /// the daemon (shutdown or drop of this service) or when the handle is
    /// stopped. A disabled service returns a handle that does nothing.
    ///
    /// A daemon supports one browse per service type: mdns-sd keeps a single
    /// listener for it, so a second browse of `SERVICE_TYPE` on the same
    /// daemon replaces that listener and would starve this one. Call this
    /// once per daemon and never browse the type another way.
    ///
    /// The thread itself re-issues the browse every `REQUERY_EVERY` and right
    /// after a `CLOCK_JUMP` (the host woke from sleep), by replacing its own
    /// receiver, so the one-browse-per-daemon rule still holds.
    pub fn browse_peers_continuous(
        &self,
        project_tag: &str,
        table: Arc<PeerTable>,
    ) -> Result<BrowseHandle, Box<dyn std::error::Error>> {
        self.browse_with(project_tag, table, BrowseTiming::default())
    }

    /// [`Self::browse_peers_continuous`] with the re-issue timing injected.
    pub(crate) fn browse_with(
        &self,
        project_tag: &str,
        table: Arc<PeerTable>,
        timing: BrowseTiming,
    ) -> Result<BrowseHandle, Box<dyn std::error::Error>> {
        let stop = Arc::new(AtomicBool::new(false));
        let requeries = Arc::new(AtomicU64::new(0));
        let Some(daemon) = &self.daemon else {
            return Ok(BrowseHandle {
                stop,
                thread: None,
                requeries,
            });
        };
        let mut receiver = daemon.browse(SERVICE_TYPE)?;
        let daemon = daemon.clone();
        let project_tag = project_tag.to_string();
        let flag = Arc::clone(&stop);
        let counter = Arc::clone(&requeries);
        let thread = std::thread::Builder::new()
            .name("noriba-mdns-browse".into())
            .spawn(move || {
                let mut last_browse = Instant::now();
                let mut prev_wall = (timing.now_wall)();
                // The receiver retired by the latest re-issue. The daemon
                // delivers to a listener with a BLOCKING send on a bounded(10)
                // channel, so it must be drained on every turn: left unread
                // it would stall the whole daemon thread after 10 events.
                let mut old: Option<mdns_sd::Receiver<ServiceEvent>> = None;
                while !flag.load(Ordering::Relaxed) {
                    if let Some(retired) = &old {
                        drain_events(|| retired.try_recv().ok(), &project_tag, &table);
                    }
                    let wall = (timing.now_wall)();
                    let step = wall.duration_since(prev_wall).ok();
                    prev_wall = wall;
                    if let Some(reason) = requery_reason(last_browse.elapsed(), step, &timing) {
                        // A new browse replaces the daemon's listener for the
                        // type and restarts its query backoff; once the retired
                        // receiver is dropped its re-query chain ends. The cache
                        // is kept (no `stop_browse`).
                        match swap_browse(&daemon, &mut receiver, &mut old, &project_tag, &table) {
                            Ok(()) => {
                                tracing::debug!("mDNS browse re-issued ({reason})");
                                last_browse = Instant::now();
                                counter.fetch_add(1, Ordering::Relaxed);
                            }
                            Err(mdns_sd::Error::DaemonShutdown) => break,
                            Err(e) => {
                                // Transient (a full command queue, a signal
                                // socket): keep the current receiver and try
                                // again one interval later.
                                tracing::warn!("mDNS browse could not be re-issued: {e}");
                                last_browse = Instant::now();
                            }
                        }
                    }
                    match receiver.recv_timeout(Duration::from_millis(150)) {
                        Ok(ServiceEvent::SearchStarted(_)) => {
                            // The daemon sends `SearchStarted` to a new listener
                            // and installs it in the same call on its single
                            // thread, so once it shows up here no more peer
                            // events are addressed to the retired receiver
                            // (its old re-query chain may still send it one
                            // `SearchStarted`, which is ignored) and every
                            // peer event meant for it is already queued: drain
                            // it once more and drop it.
                            if let Some(retired) = old.take() {
                                drain_events(|| retired.try_recv().ok(), &project_tag, &table);
                            }
                        }
                        Ok(ServiceEvent::SearchStopped(_)) => {
                            // Someone called `stop_browse` for this type on
                            // the same daemon (a one-off browse ends that
                            // way): the query is dead while the receiver is
                            // still connected, so ask again.
                            tracing::debug!("mDNS browse stopped by the daemon; re-issuing it");
                            match swap_browse(
                                &daemon,
                                &mut receiver,
                                &mut old,
                                &project_tag,
                                &table,
                            ) {
                                Ok(()) => last_browse = Instant::now(),
                                Err(mdns_sd::Error::DaemonShutdown) => break,
                                Err(e) => {
                                    tracing::warn!("mDNS browse could not be re-issued: {e}");
                                    last_browse = Instant::now();
                                }
                            }
                        }
                        Ok(event) => apply_event(event, &project_tag, &table),
                        Err(mdns_sd::RecvTimeoutError::Timeout) => {}
                        Err(mdns_sd::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })?;
        Ok(BrowseHandle {
            stop,
            thread: Some(thread),
            requeries,
        })
    }
}

impl Drop for DiscoveryService {
    fn drop(&mut self) {
        // Best effort: a wedged daemon must not keep the dropping thread
        // (the UI thread, when a project loses its passcode) waiting longer
        // than `DAEMON_REPLY_WAIT`.
        let _ = self.shutdown();
    }
}

#[cfg(test)]
#[path = "discovery_tests.rs"]
mod tests;
