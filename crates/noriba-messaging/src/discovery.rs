//! mDNS discovery and ZeroConf service registration for noriba-messaging.

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const SERVICE_TYPE: &str = "_noriba._tcp.local.";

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

pub struct DiscoveryService {
    daemon: ServiceDaemon,
}

impl DiscoveryService {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let daemon = ServiceDaemon::new()?;
        Ok(Self { daemon })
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
        let instance_name = format!("{}_{}", terminal_id, port);

        let mut properties = HashMap::new();
        properties.insert("project".to_string(), project_hash.to_string());
        properties.insert("id".to_string(), terminal_id.to_string());
        properties.insert("role".to_string(), role.to_string());
        properties.insert("host".to_string(), host_name.to_string());
        if let Some(d) = desc {
            properties.insert("desc".to_string(), d.to_string());
        }

        let subtype = format!("_{}._sub.{}", project_hash, SERVICE_TYPE);
        let service_type_with_sub = format!("{},{}", SERVICE_TYPE, subtype);
        let host_label = format!("{}.local.", host_name.replace(' ', "-"));

        let service_info = ServiceInfo::new(
            &service_type_with_sub,
            &instance_name,
            &host_label,
            "",
            port,
            properties,
        )?
        .enable_addr_auto();

        self.daemon.register(service_info)?;
        Ok(instance_name)
    }

    /// Unregisters an active service (sends Goodbye with TTL=0).
    pub fn unregister(&self, instance_name: &str) -> Result<(), Box<dyn std::error::Error>> {
        let full_service_name = format!("{}.{}", instance_name, SERVICE_TYPE);
        self.daemon.unregister(&full_service_name)?;
        Ok(())
    }

    /// Browses matching peers on LAN filtered by `project_hash`.
    pub fn browse_peers(
        &self,
        project_hash: &str,
        timeout: Duration,
    ) -> Result<Vec<DiscoveredPeer>, Box<dyn std::error::Error>> {
        let receiver = self.daemon.browse(SERVICE_TYPE)?;
        let start = Instant::now();
        let mut peers: std::collections::BTreeMap<String, DiscoveredPeer> =
            std::collections::BTreeMap::new();

        while start.elapsed() < timeout {
            let event = match receiver.recv_timeout(Duration::from_millis(150)) {
                Ok(ServiceEvent::ServiceResolved(info)) => info,
                _ => continue,
            };

            let Some(hash) = event.get_property_val_str("project") else {
                continue;
            };

            if hash != project_hash {
                continue;
            }

            let terminal_id = event.get_property_val_str("id").unwrap_or("?").to_string();
            let role = event
                .get_property_val_str("role")
                .unwrap_or("?")
                .to_string();
            let host = event
                .get_property_val_str("host")
                .unwrap_or("?")
                .to_string();
            let desc = event.get_property_val_str("desc").map(|s| s.to_string());
            let port = event.get_port();
            let addresses: Vec<std::net::IpAddr> = event
                .get_addresses()
                .iter()
                .map(|a| a.to_ip_addr())
                .collect();

            let instance_name = event.get_fullname().to_string();
            if let Some(existing) = peers.get_mut(&instance_name) {
                for addr in addresses {
                    if !existing.addresses.contains(&addr) {
                        existing.addresses.push(addr);
                    }
                }
            } else {
                peers.insert(
                    instance_name.clone(),
                    DiscoveredPeer {
                        instance_name,
                        project_hash: hash.to_string(),
                        terminal_id,
                        role,
                        host,
                        desc,
                        port,
                        addresses,
                    },
                );
            }
        }

        Ok(peers.into_values().collect())
    }
}

