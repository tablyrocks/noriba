//! The PCs on this LAN that advertise a project's tag, kept per project (#375, spec 5.9).
//!
//! The mirror watcher owns the mDNS peer list; the UI thread builds the project's peer list from this snapshot
//! (host and addresses only, never bytes, keys or tags). Like the outcome table it belongs to the project's
//! `ProjectNet`, follows the guard's credential epoch (a watcher of an older epoch writes nothing) and is bounded.

use std::net::{IpAddr, SocketAddrV4};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use noriba_messaging::discovery::DiscoveredPeer;
use noriba_messaging::lookup::{Tag, tag_bytes};

/// How many LAN PCs the snapshot keeps.
pub const MAX_LAN_PEERS: usize = 64;

/// How many addresses of one PC the snapshot keeps.
pub const MAX_LAN_ADDRS: usize = 4;

/// One LAN PC that advertises the project's tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanPeer {
    /// The PC's host name from the record's TXT `host`.
    pub host: String,
    /// Where its listener answers (IPv4 only, bounded by [`MAX_LAN_ADDRS`]).
    pub addrs: Vec<SocketAddrV4>,
}

/// The LAN PCs among `mdns` that advertise `tag`, by TXT `host`: one entry per host with its IPv4 listener
/// addresses (records of one host merge), sorted by host. A record of `own_host` (this PC, or another noriba on it),
/// a record with no port, one with no IPv4 address and one whose tag is not `tag` are left out.
pub fn lan_peers_of(mdns: &[DiscoveredPeer], tag: &Tag, own_host: &str) -> Vec<LanPeer> {
    // Keyed by the lowercased host (the own-host filter and the directory match ignore case too); the first
    // spelling seen labels the PC.
    let mut by_host: std::collections::BTreeMap<String, (String, Vec<SocketAddrV4>)> =
        Default::default();
    for peer in mdns {
        if peer.port == 0
            || peer.host.is_empty()
            || peer.host.eq_ignore_ascii_case(own_host)
            || tag_bytes(&peer.project_tag).as_ref() != Some(tag)
        {
            continue;
        }
        let (_, addrs) = by_host
            .entry(peer.host.to_ascii_lowercase())
            .or_insert_with(|| (peer.host.clone(), Vec::new()));
        for ip in &peer.addresses {
            let IpAddr::V4(v4) = ip else { continue };
            let addr = SocketAddrV4::new(*v4, peer.port);
            if addrs.len() < MAX_LAN_ADDRS && !addrs.contains(&addr) {
                addrs.push(addr);
            }
        }
    }
    by_host
        .into_values()
        .filter(|(_, addrs)| !addrs.is_empty())
        .map(|(host, addrs)| LanPeer { host, addrs })
        .collect()
}

/// The per-project snapshot. Clone = the same snapshot. Locks are short and never held across I/O.
#[derive(Clone, Default)]
pub struct LanPeers {
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    /// The credential epoch the snapshot belongs to.
    epoch: u64,
    peers: Vec<LanPeer>,
}

impl LanPeers {
    /// An empty snapshot.
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Replaces the snapshot with `peers` (cut to [`MAX_LAN_PEERS`]). A write of an older epoch is dropped; a newer
    /// epoch is adopted. Returns whether the stored snapshot changed.
    pub fn set(&self, epoch: u64, mut peers: Vec<LanPeer>) -> bool {
        peers.truncate(MAX_LAN_PEERS);
        let mut state = self.lock();
        if epoch < state.epoch {
            return false;
        }
        if epoch == state.epoch && state.peers == peers {
            return false;
        }
        state.epoch = epoch;
        state.peers = peers;
        true
    }

    /// The PCs as a copy.
    pub fn snapshot(&self) -> Vec<LanPeer> {
        self.lock().peers.clone()
    }

    /// The credential epoch moved on to `epoch`: the old snapshot goes and a later write of an older epoch is
    /// dropped. A call with the epoch already current changes nothing.
    pub fn begin_epoch(&self, epoch: u64) {
        let mut state = self.lock();
        if state.epoch != epoch {
            state.epoch = epoch;
            state.peers.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn peer(host: &str, d: u8) -> LanPeer {
        LanPeer {
            host: host.into(),
            addrs: vec![SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, d), 4000)],
        }
    }

    fn record(host: &str, tag_hex: &str, port: u16, ips: &[IpAddr]) -> DiscoveredPeer {
        DiscoveredPeer {
            instance_name: format!("{host}-{port}"),
            project_tag: tag_hex.into(),
            terminal_id: String::new(),
            role: String::new(),
            host: host.into(),
            desc: None,
            port,
            addresses: ips.to_vec(),
        }
    }

    #[test]
    fn only_records_of_the_tag_with_ipv4_and_a_port_are_listed_by_host() {
        let hex = noriba_messaging::crypto::project_tag("proj");
        let tag = tag_bytes(&hex).unwrap();
        let other = noriba_messaging::crypto::project_tag("other");
        let v4 = |d: u8| IpAddr::V4(Ipv4Addr::new(192, 168, 1, d));
        let mdns = vec![
            record("zeta", &hex, 4000, &[v4(9)]),
            record(
                "alpha",
                &hex,
                4000,
                &[v4(1), IpAddr::V6("fe80::1".parse().unwrap())],
            ),
            record("alpha", &hex, 4001, &[v4(1)]),
            record("alpha", &hex, 4000, &[v4(1)]),
            record("wrong", &other, 4000, &[v4(2)]),
            record("noport", &hex, 0, &[v4(3)]),
            record(
                "v6only",
                &hex,
                4000,
                &[IpAddr::V6("fe80::2".parse().unwrap())],
            ),
            record("ME", &hex, 4000, &[v4(4)]),
        ];
        let got = lan_peers_of(&mdns, &tag, "me");
        let hosts: Vec<&str> = got.iter().map(|p| p.host.as_str()).collect();
        assert_eq!(hosts, ["alpha", "zeta"], "sorted, own PC and strangers out");
        assert_eq!(got[0].addrs.len(), 2, "two ports, deduplicated");
    }

    #[test]
    fn set_reports_a_change_only_when_the_snapshot_differs() {
        let l = LanPeers::new();
        assert!(!l.set(0, Vec::new()), "empty over empty is no change");
        assert!(l.set(0, vec![peer("a", 1)]));
        assert!(!l.set(0, vec![peer("a", 1)]));
        assert!(l.set(0, vec![peer("a", 1), peer("b", 2)]));
        assert_eq!(l.snapshot().len(), 2);
    }

    #[test]
    fn the_snapshot_is_bounded() {
        let l = LanPeers::new();
        let many: Vec<LanPeer> = (0..100).map(|n| peer(&format!("h{n}"), n as u8)).collect();
        l.set(0, many);
        assert_eq!(l.snapshot().len(), MAX_LAN_PEERS);
    }

    #[test]
    fn a_new_epoch_clears_and_an_older_write_is_dropped() {
        let l = LanPeers::new();
        let shared = l.clone();
        l.set(3, vec![peer("a", 1)]);
        assert_eq!(shared.snapshot().len(), 1, "a clone is the same snapshot");
        shared.begin_epoch(4);
        assert!(l.snapshot().is_empty());
        assert!(!l.set(3, vec![peer("a", 1)]), "epoch 3 is over");
        assert!(l.snapshot().is_empty());
        assert!(l.set(4, vec![peer("b", 2)]));
        l.begin_epoch(4);
        assert_eq!(l.snapshot().len(), 1, "the current epoch changes nothing");
    }
}
