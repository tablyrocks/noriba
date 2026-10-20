//! mDNS discovery and ZeroConf service registration for noriba-messaging.

use crate::peers::{PeerEvent, PeerTable};
use mdns_sd::{
    DaemonStatus, ResolvedService, ServiceDaemon, ServiceEvent, ServiceInfo, UnregisterStatus,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const SERVICE_TYPE: &str = "_noriba._tcp.local.";

/// Hex characters of the project hash that form the DNS-SD subtype label
/// (spec §3.1). A DNS label holds at most 63 bytes, so the full 64-hex hash
/// does not fit behind the leading `_`; 32 hex (128 bits) still tells
/// projects apart, and the TXT `project` carries the full hash.
pub const SUBTYPE_HASH_LEN: usize = 32;

/// `_<project_hash[..32]>._sub._noriba._tcp.local.`: the subtype a terminal
/// registers under (spec §3.1), so a generic DNS-SD browser can narrow to
/// one project. noriba's own browse does NOT query it (see
/// [`DiscoveryService::browse_peers_until`]) and relies on the TXT `project`.
pub fn subtype_domain(project_hash: &str) -> String {
    let short: String = project_hash.chars().take(SUBTYPE_HASH_LEN).collect();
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
    pub project_hash: String,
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
/// needs only its broadcast hash, so every value is text from an
/// unauthenticated LAN peer that `msg list` later writes into the
/// operator's terminal: drop every control character (ESC and the other
/// C0 controls, DEL, the C1 range incl. an 8-bit CSI) and cap the length.
pub fn txt_value(raw: &str) -> String {
    raw.chars()
        .filter(|&c| !(c.is_control() || ('\u{80}'..='\u{9f}').contains(&c)))
        .take(MAX_TXT_VALUE_CHARS)
        .collect()
}

/// `{terminal_id}_{port}` (spec §3.1).
fn instance_name(terminal_id: &str, port: u16) -> String {
    format!("{terminal_id}_{port}")
}

/// The service record of one terminal: base type `SERVICE_TYPE`, the
/// project's subtype, TXT `project` / `id` / `role` / `host` / `desc`.
fn terminal_service_info(
    project_hash: &str,
    terminal_id: &str,
    role: &str,
    host_name: &str,
    desc: Option<&str>,
    port: u16,
) -> Result<ServiceInfo, Box<dyn std::error::Error>> {
    let mut properties = HashMap::new();
    properties.insert("project".to_string(), project_hash.to_string());
    properties.insert("id".to_string(), terminal_id.to_string());
    properties.insert("role".to_string(), role.to_string());
    properties.insert("host".to_string(), host_name.to_string());
    if let Some(d) = desc {
        properties.insert("desc".to_string(), d.to_string());
    }
    let host_label = format!("{}.local.", host_name.replace(' ', "-"));
    let info = ServiceInfo::new(
        &subtype_domain(project_hash),
        &instance_name(terminal_id, port),
        &host_label,
        "",
        port,
        properties,
    )?
    .enable_addr_auto();
    Ok(info)
}

/// Converts a resolved record into a peer. A record of another project (TXT
/// `project` missing or different) is `None`; every TXT value goes through
/// [`txt_value`].
pub(crate) fn peer_from_resolved(
    info: &ResolvedService,
    project_hash: &str,
) -> Option<DiscoveredPeer> {
    let hash = info.get_property_val_str("project")?;
    if hash != project_hash {
        return None;
    }
    Some(DiscoveredPeer {
        instance_name: info.get_fullname().to_string(),
        project_hash: hash.to_string(),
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

/// A running continuous browse.
pub struct BrowseHandle {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl BrowseHandle {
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
}

impl DiscoveryService {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let daemon = ServiceDaemon::new()?;
        Ok(Self {
            daemon: Some(daemon),
        })
    }

    /// A service that never touches the network: `register_terminal` hands
    /// back the instance name without announcing it, `unregister` is a no-op
    /// and browsing finds nobody.
    pub fn disabled() -> Self {
        Self { daemon: None }
    }

    pub fn is_enabled(&self) -> bool {
        self.daemon.is_some()
    }

    /// Registers a terminal as an mDNS service on LAN.
    pub fn register_terminal(
        &self,
        project_hash: &str,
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
        let service_info =
            terminal_service_info(project_hash, terminal_id, role, host_name, desc, port)?;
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

    /// Browses this project's peers (the base type, filtered by the TXT
    /// `project`) for the whole `timeout`.
    pub fn browse_peers(
        &self,
        project_hash: &str,
        timeout: Duration,
    ) -> Result<Vec<DiscoveredPeer>, Box<dyn std::error::Error>> {
        self.browse_peers_until(project_hash, timeout, |_| false)
    }

    /// Like [`browse_peers`](Self::browse_peers), but returns as soon as `stop`
    /// answers `true` for the peers found so far (e.g. the destination of a
    /// `send` showed up), so a caller does not sit out the whole wait. `stop`
    /// is also asked every 150 ms while nothing arrives, so a predicate that
    /// turns true on its own (the host is shutting down) ends the browse.
    ///
    /// The query goes to the base `SERVICE_TYPE`, never to the project's
    /// subtype: mdns-sd (0.21.5) answers a subtype PTR question with the
    /// base-type PTR in the answer section and the subtype PTR only among
    /// the additionals, and a browsing daemon ignores a reply whose answers
    /// name none of its queries, so a subtype browse found a peer only when
    /// it happened to catch that peer's unsolicited announcement (v0.5.4:
    /// `msg list` was empty on both OSes). The TXT `project` match below is
    /// what keeps other projects out.
    pub fn browse_peers_until(
        &self,
        project_hash: &str,
        timeout: Duration,
        stop: impl Fn(&[DiscoveredPeer]) -> bool,
    ) -> Result<Vec<DiscoveredPeer>, Box<dyn std::error::Error>> {
        let Some(daemon) = &self.daemon else {
            return Ok(Vec::new());
        };
        let domain = SERVICE_TYPE;
        let receiver = daemon.browse(domain)?;
        let start = Instant::now();
        let mut peers: std::collections::BTreeMap<String, DiscoveredPeer> =
            std::collections::BTreeMap::new();

        while start.elapsed() < timeout {
            let event = match receiver.recv_timeout(Duration::from_millis(150)) {
                Ok(ServiceEvent::ServiceResolved(info)) => info,
                Err(mdns_sd::RecvTimeoutError::Disconnected) => {
                    // The daemon thread is gone: nothing more will arrive, so
                    // do not spin on an instant error until the timeout.
                    return Err("mDNS daemon stopped while browsing".into());
                }
                Ok(ServiceEvent::ServiceRemoved(_, fullname)) => {
                    // The daemon evicted the peer: its Goodbye (TTL = 0)
                    // arrived and the one-second grace of RFC 6762 §10.1
                    // passed. A Wi-Fi access point can reflect a peer's last
                    // announcement back tens of ms after its Goodbye, so a
                    // resolve and this removal may both arrive inside one
                    // browse; the peer is gone, whatever was resolved before.
                    peers.remove(&fullname);
                    continue;
                }
                _ => {
                    // Nothing new: ask `stop` anyway, so a caller whose
                    // predicate turns true on its own (a host shutting down)
                    // is not kept waiting for the next event or the timeout.
                    let found: Vec<DiscoveredPeer> = peers.values().cloned().collect();
                    if stop(&found) {
                        break;
                    }
                    continue;
                }
            };

            let Some(peer) = peer_from_resolved(&event, project_hash) else {
                continue;
            };
            if let Some(existing) = peers.get_mut(&peer.instance_name) {
                for addr in peer.addresses {
                    if !existing.addresses.contains(&addr) {
                        existing.addresses.push(addr);
                    }
                }
            } else {
                peers.insert(peer.instance_name.clone(), peer);
            }

            let found: Vec<DiscoveredPeer> = peers.values().cloned().collect();
            if stop(&found) {
                break;
            }
        }

        // Each `browse` schedules a repeating query in the daemon; end it now
        // rather than leaving it to time out on its own.
        let _ = daemon.stop_browse(domain);
        Ok(peers.into_values().collect())
    }

    /// Browses this project's peers for as long as the handle lives, feeding
    /// `table`: a resolved record is applied (addresses merge per fullname)
    /// and an evicted one removed. Same query rules as
    /// [`browse_peers_until`](Self::browse_peers_until): base `SERVICE_TYPE`,
    /// filtered on the TXT `project`.
    ///
    /// Unlike that one-off browse this never calls `stop_browse`: ending it
    /// empties the daemon's cache, and the point here is to keep what was
    /// learned. The browse ends with the daemon (shutdown or drop of this
    /// service) or when the handle is stopped. A disabled service returns a
    /// handle that does nothing. If another browse of the same type on this
    /// daemon ends with `stop_browse`, the query is issued again.
    pub fn browse_peers_continuous(
        &self,
        project_hash: &str,
        table: Arc<PeerTable>,
    ) -> Result<BrowseHandle, Box<dyn std::error::Error>> {
        let stop = Arc::new(AtomicBool::new(false));
        let Some(daemon) = &self.daemon else {
            return Ok(BrowseHandle { stop, thread: None });
        };
        let mut receiver = daemon.browse(SERVICE_TYPE)?;
        let daemon = daemon.clone();
        let project_hash = project_hash.to_string();
        let flag = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("noriba-mdns-browse".into())
            .spawn(move || {
                while !flag.load(Ordering::Relaxed) {
                    match receiver.recv_timeout(Duration::from_millis(150)) {
                        Ok(ServiceEvent::ServiceResolved(info)) => {
                            if let Some(peer) = peer_from_resolved(&info, &project_hash) {
                                table.apply(PeerEvent::Resolved(peer));
                            }
                        }
                        Ok(ServiceEvent::ServiceRemoved(_, fullname)) => {
                            table.apply(PeerEvent::Removed { fullname });
                        }
                        Ok(ServiceEvent::SearchStopped(_)) => {
                            // Someone called `stop_browse` for this type on
                            // the same daemon (a one-off browse ends that
                            // way): the query is dead while the receiver is
                            // still connected, so ask again.
                            tracing::debug!("mDNS browse stopped by the daemon; re-issuing it");
                            match daemon.browse(SERVICE_TYPE) {
                                Ok(next) => receiver = next,
                                Err(e) => {
                                    tracing::warn!("mDNS browse could not be re-issued: {e}");
                                    break;
                                }
                            }
                        }
                        Ok(_) | Err(mdns_sd::RecvTimeoutError::Timeout) => {}
                        Err(mdns_sd::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })?;
        Ok(BrowseHandle {
            stop,
            thread: Some(thread),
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
mod tests {
    use super::*;

    const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    /// Gate 2 re-review C: anyone on the LAN who knows the broadcast hash
    /// can advertise a record, so its TXT values are untrusted text that
    /// `msg list` writes into the operator's terminal.
    #[test]
    fn txt_values_lose_control_characters_and_are_capped() {
        assert_eq!(
            txt_value("\x1b]0;owned\x07wor\u{9b}ker\r\n\t"),
            "]0;ownedworker"
        );
        assert_eq!(txt_value("\x7f"), "");
        let uuid = "7a1b3c5d-9e0f-4a2b-8c6d-1e2f3a4b5c6d";
        assert_eq!(txt_value(uuid), uuid);
        assert_eq!(txt_value("札幌-mac"), "札幌-mac");
        let long = "x".repeat(MAX_TXT_VALUE_CHARS + 10);
        assert_eq!(txt_value(&long).chars().count(), MAX_TXT_VALUE_CHARS);
    }

    #[test]
    fn the_subtype_label_is_a_short_hash_that_fits_a_dns_label() {
        let domain = subtype_domain(HASH);
        assert_eq!(
            domain,
            "_0123456789abcdef0123456789abcdef._sub._noriba._tcp.local."
        );
        let label = domain.split('.').next().unwrap();
        assert!(label.len() <= 63, "DNS label limit: {label}");
        assert_eq!(subtype_domain("abc"), "_abc._sub._noriba._tcp.local.");
    }

    #[test]
    fn the_registered_service_carries_the_subtype_under_the_base_type() {
        let info = terminal_service_info(HASH, "term-1", "dev", "my host", None, 4000)
            .expect("service info");
        assert_eq!(info.get_type(), SERVICE_TYPE);
        assert_eq!(
            info.get_subtype().as_deref(),
            Some(subtype_domain(HASH).as_str())
        );
        assert_eq!(info.get_fullname(), "term-1_4000._noriba._tcp.local.");
        assert_eq!(info.get_hostname(), "my-host.local.");
        assert_eq!(info.get_property_val_str("project"), Some(HASH));
    }

    /// `stop_browse` for the type ends the daemon's query and sends the
    /// listener `SearchStopped`; the continuous browse asks again and keeps
    /// receiving.
    #[test]
    fn a_continuous_browse_survives_a_stop_browse_on_the_same_daemon() {
        const PROJECT: &str = "3333333333333333333333333333333333333333333333333333333333333333";
        let browser = DiscoveryService::new().expect("daemon");
        let table = PeerTable::new();
        let mut handle = browser
            .browse_peers_continuous(PROJECT, Arc::clone(&table))
            .expect("browse");
        browser
            .daemon
            .as_ref()
            .expect("enabled")
            .stop_browse(SERVICE_TYPE)
            .expect("stop_browse");
        // Let the thread see SearchStopped and re-issue before the peer joins.
        std::thread::sleep(Duration::from_millis(500));

        let registrar = DiscoveryService::new().expect("daemon");
        let instance = registrar
            .register_terminal(PROJECT, "term-after-stop", "dev", "h", None, 4325)
            .expect("register");
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline
            && !table
                .snapshot()
                .iter()
                .any(|p| p.terminal_id == "term-after-stop")
        {
            table.wait_for_change(Duration::from_millis(200));
        }
        handle.stop();
        registrar.unregister(&instance).expect("goodbye");
        assert!(
            table
                .snapshot()
                .iter()
                .any(|p| p.terminal_id == "term-after-stop"),
            "the continuous browse still receives: {:?}",
            table.snapshot()
        );
    }
}
