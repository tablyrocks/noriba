//! The PCs on this LAN that advertise a project's tag, kept per project (#375, spec 5.9).
//!
//! The mirror watcher owns the mDNS peer list; the UI thread builds the project's peer list from this snapshot
//! (host and addresses only, never bytes, keys or tags). Like the outcome table it belongs to the project's
//! `ProjectNet`, follows the guard's credential epoch (a watcher of an older epoch writes nothing) and is bounded.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::{IpAddr, SocketAddrV4};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use noriba_messaging::discovery::DiscoveredPeer;
use noriba_messaging::lookup::{Tag, tag_bytes};

use super::link_outcomes::{LinkOutcome, OutcomeKind};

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
/// addresses (records of one host merge). A record of `own_host` (this PC, or another noriba on it), a record with
/// no port, one with no dialable IPv4 address and one whose tag is not `tag` are left out. The TXT host is cleaned
/// of control and hidden format characters first (a peer's text, shown in the Edit project list).
///
/// The list is ordered so that the caps keep what matters when a LAN advertiser floods the record set: hosts that
/// are one of `live_hosts` (case-insensitive; authenticated, so no advertiser can reach this tier) first, then hosts
/// with a `BadTag` verdict on an address, then hosts with any other outcome, then the rest, each tier by host. Other
/// outcomes come free to an advertiser, so they rank below a real `BadTag`; a `BadTag` costs a counted guess per
/// address (up to 16 records, so 16 hosts, may share one address), which is why it ranks below a live host; within a host an address with a `BadTag` verdict comes first, then any other
/// address with an outcome, then the rest in mDNS order, before the cut to [`MAX_LAN_ADDRS`].
pub fn lan_peers_of(
    mdns: &[DiscoveredPeer],
    tag: &Tag,
    own_host: &str,
    outcomes: &[(SocketAddrV4, LinkOutcome)],
    live_hosts: &[&str],
) -> Vec<LanPeer> {
    // Keyed by the lowercased host (the own-host filter and the directory match ignore case too); the first
    // spelling seen labels the PC.
    let mut by_host: BTreeMap<String, (String, Vec<SocketAddrV4>, HashSet<SocketAddrV4>)> =
        Default::default();
    for peer in mdns {
        let host: String = peer
            .host
            .chars()
            .filter(|c| !(noriba_viewer::link::is_hidden_format_char(*c) || c.is_control()))
            .collect();
        let host = host.trim();
        if peer.port == 0
            || host.is_empty()
            || host.eq_ignore_ascii_case(own_host)
            || tag_bytes(&peer.project_tag).as_ref() != Some(tag)
        {
            continue;
        }
        let (_, addrs, seen) = by_host
            .entry(host.to_ascii_lowercase())
            .or_insert_with(|| (host.to_owned(), Vec::new(), HashSet::new()));
        for ip in &peer.addresses {
            let IpAddr::V4(v4) = ip else { continue };
            if super::watch_targets::undialable(*v4) {
                continue;
            }
            let addr = SocketAddrV4::new(*v4, peer.port);
            if seen.insert(addr) {
                addrs.push(addr);
            }
        }
    }
    // Built once: a BadTag verdict ranks 0, any other outcome 1, an address with none 2.
    let ranks: HashMap<SocketAddrV4, u8> = outcomes
        .iter()
        .map(|(a, o)| (*a, u8::from(o.verdict != Some(OutcomeKind::BadTag))))
        .collect();
    let rank = |addr: &SocketAddrV4| ranks.get(addr).copied().unwrap_or(2);
    let mut tiered: Vec<(u8, LanPeer)> = Vec::new();
    // `by_host` iterates by key, and the stable sort below keeps that order inside a tier.
    for (key, (host, mut addrs, _)) in by_host {
        if addrs.is_empty() {
            continue;
        }
        // A stable sort keeps the mDNS order inside a group.
        addrs.sort_by_key(rank);
        let tier = if live_hosts.iter().any(|h| h.eq_ignore_ascii_case(&key)) {
            0
        } else {
            rank(&addrs[0]) + 1
        };
        addrs.truncate(MAX_LAN_ADDRS);
        tiered.push((tier, LanPeer { host, addrs }));
    }
    tiered.sort_by_key(|(tier, _)| *tier);
    tiered.into_iter().map(|(_, peer)| peer).collect()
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
        let got = lan_peers_of(&mdns, &tag, "me", &[], &[]);
        let hosts: Vec<&str> = got.iter().map(|p| p.host.as_str()).collect();
        assert_eq!(hosts, ["alpha", "zeta"], "sorted, own PC and strangers out");
        assert_eq!(got[0].addrs.len(), 2, "two ports, deduplicated");
    }

    fn tag_of(name: &str) -> (String, Tag) {
        let hex = noriba_messaging::crypto::project_tag(name);
        let tag = tag_bytes(&hex).unwrap();
        (hex, tag)
    }

    fn v4(d: u8) -> IpAddr {
        IpAddr::V4(Ipv4Addr::new(192, 168, 1, d))
    }

    fn outcome(verdict: Option<OutcomeKind>) -> LinkOutcome {
        LinkOutcome {
            kind: verdict.unwrap_or(OutcomeKind::Silent),
            verdict,
            at: std::time::Instant::now(),
            verdict_at: std::time::Instant::now(),
            proved_at: None,
            failures_in_a_row: 1,
        }
    }

    #[test]
    fn hidden_format_characters_in_a_host_are_dropped() {
        let (hex, tag) = tag_of("proj");
        let mdns = vec![
            record("mac\u{200B}book\u{202E}", &hex, 4000, &[v4(1)]),
            record("\u{200B}me", &hex, 4000, &[v4(2)]),
            record("\u{200B}\u{202E}", &hex, 4000, &[v4(3)]),
            record("  \u{200B}", &hex, 4000, &[v4(4)]),
            record("lap\u{7}top\n", &hex, 4000, &[v4(5)]),
        ];
        let got = lan_peers_of(&mdns, &tag, "me", &[], &[]);
        let hosts: Vec<&str> = got.iter().map(|p| p.host.as_str()).collect();
        assert_eq!(
            hosts,
            ["laptop", "macbook"],
            "cleaned labels; own host and empties out"
        );
    }

    #[test]
    fn undialable_addresses_do_not_take_a_slot() {
        let (hex, tag) = tag_of("proj");
        let ips = [
            IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            IpAddr::V4(Ipv4Addr::new(224, 0, 0, 1)),
            IpAddr::V4(Ipv4Addr::BROADCAST),
            IpAddr::V4(Ipv4Addr::new(239, 1, 1, 1)),
            v4(7),
        ];
        let got = lan_peers_of(&[record("pc", &hex, 4000, &ips)], &tag, "me", &[], &[]);
        assert_eq!(got.len(), 1);
        assert_eq!(
            got[0].addrs,
            [SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 7), 4000)]
        );
        let only_bad = lan_peers_of(&[record("pc", &hex, 4000, &ips[..4])], &tag, "me", &[], &[]);
        assert!(
            only_bad.is_empty(),
            "a host with no dialable address is out"
        );
    }

    #[test]
    fn an_address_with_a_verdict_survives_the_address_cut() {
        let (hex, tag) = tag_of("proj");
        let ips: Vec<IpAddr> = (1..=6).map(v4).collect();
        let last = SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 6), 4000);
        let other = SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 5), 4000);
        let outcomes = [
            (other, outcome(Some(OutcomeKind::Unreachable))),
            (last, outcome(Some(OutcomeKind::BadTag))),
        ];
        let got = lan_peers_of(
            &[record("pc", &hex, 4000, &ips)],
            &tag,
            "me",
            &outcomes,
            &[],
        );
        assert_eq!(got[0].addrs.len(), MAX_LAN_ADDRS);
        assert_eq!(got[0].addrs[0], last, "BadTag first");
        assert_eq!(got[0].addrs[1], other, "then any other outcome");
        assert_eq!(
            got[0].addrs[2],
            SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 1), 4000),
            "then mDNS order"
        );
    }

    #[test]
    fn real_hosts_survive_a_flood_of_fake_ones() {
        let (hex, tag) = tag_of("proj");
        let mut mdns: Vec<DiscoveredPeer> = (0..MAX_LAN_PEERS)
            .map(|n| record(&format!("!a{n:03}"), &hex, 4000, &[v4(n as u8 + 10)]))
            .collect();
        mdns.push(record("macbook", &hex, 4000, &[v4(1)]));
        mdns.push(record("Livebox", &hex, 4000, &[v4(2)]));
        let bad = SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 1), 4000);
        let outcomes = [(bad, outcome(Some(OutcomeKind::BadTag)))];
        let mut got = lan_peers_of(&mdns, &tag, "me", &outcomes, &["livebox"]);
        got.truncate(MAX_LAN_PEERS);
        let hosts: Vec<&str> = got.iter().map(|p| p.host.as_str()).collect();
        assert!(hosts.contains(&"macbook"), "a host with an outcome stays");
        assert!(hosts.contains(&"Livebox"), "a live directory host stays");
        assert_eq!(hosts[..2], ["Livebox", "macbook"], "live, then BadTag");
    }

    /// 64 fake hosts named `!a..`, each with a non-BadTag outcome on its address (free for an advertiser).
    fn flooded(hex: &str) -> (Vec<DiscoveredPeer>, Vec<(SocketAddrV4, LinkOutcome)>) {
        let mut mdns = Vec::new();
        let mut outcomes = Vec::new();
        for n in 0..MAX_LAN_PEERS {
            let ip = Ipv4Addr::new(10, 0, 0, n as u8 + 10);
            mdns.push(record(&format!("!a{n:03}"), hex, 4000, &[IpAddr::V4(ip)]));
            let verdict = match n % 3 {
                0 => Some(OutcomeKind::Unreachable),
                1 => Some(OutcomeKind::Other),
                _ => Some(OutcomeKind::NoBudget),
            };
            outcomes.push((SocketAddrV4::new(ip, 4000), outcome(verdict)));
        }
        (mdns, outcomes)
    }

    #[test]
    fn a_flood_of_hosts_with_other_outcomes_does_not_push_a_badtag_host_out() {
        let (hex, tag) = tag_of("proj");
        let (mut mdns, mut outcomes) = flooded(&hex);
        mdns.push(record("macbook", &hex, 4000, &[v4(1)]));
        let bad = SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 1), 4000);
        outcomes.push((bad, outcome(Some(OutcomeKind::BadTag))));
        let mut got = lan_peers_of(&mdns, &tag, "me", &outcomes, &[]);
        got.truncate(MAX_LAN_PEERS);
        assert!(got.iter().any(|p| p.host == "macbook"), "BadTag host kept");
        assert_eq!(got[0].host, "macbook", "BadTag host first");
    }

    #[test]
    fn a_flood_of_hosts_with_other_outcomes_does_not_push_a_live_host_out() {
        let (hex, tag) = tag_of("proj");
        let (mut mdns, outcomes) = flooded(&hex);
        mdns.push(record("Livebox", &hex, 4000, &[v4(2)]));
        let mut got = lan_peers_of(&mdns, &tag, "me", &outcomes, &["livebox"]);
        got.truncate(MAX_LAN_PEERS);
        assert!(got.iter().any(|p| p.host == "Livebox"), "live host kept");
        assert_eq!(got[0].host, "Livebox", "live host first");
    }

    #[test]
    fn hosts_come_out_by_tier_then_by_host() {
        let (hex, tag) = tag_of("proj");
        // Key order is the reverse of the tier order: a < b < c < d.
        let mdns = vec![
            record("a-plain", &hex, 4000, &[v4(1)]),
            record("b-other", &hex, 4000, &[v4(2)]),
            record("c-badtag", &hex, 4000, &[v4(3)]),
            record("d-live", &hex, 4000, &[v4(4)]),
        ];
        let at = |d: u8| SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, d), 4000);
        let outcomes = [
            (at(2), outcome(Some(OutcomeKind::Unreachable))),
            (at(3), outcome(Some(OutcomeKind::BadTag))),
        ];
        let got = lan_peers_of(&mdns, &tag, "me", &outcomes, &["D-LIVE"]);
        let hosts: Vec<&str> = got.iter().map(|p| p.host.as_str()).collect();
        assert_eq!(hosts, ["d-live", "c-badtag", "b-other", "a-plain"]);
    }

    /// A BadTag is kept per address and 16 records may share one IP, so 4 bare guesses put 64 fake hosts in the
    /// BadTag tier; a live (authenticated) host must still stay.
    #[test]
    fn a_flood_of_badtag_hosts_does_not_push_a_live_host_out() {
        let (hex, tag) = tag_of("proj");
        let mut mdns = Vec::new();
        let mut outcomes = Vec::new();
        for ip in 0..4u8 {
            let addr = Ipv4Addr::new(10, 0, 0, ip + 10);
            outcomes.push((
                SocketAddrV4::new(addr, 4000),
                outcome(Some(OutcomeKind::BadTag)),
            ));
            for n in 0..16u8 {
                let name = format!("!b{ip}{n:02}");
                mdns.push(record(&name, &hex, 4000, &[IpAddr::V4(addr)]));
            }
        }
        mdns.push(record("Livebox", &hex, 4000, &[v4(2)]));
        let mut got = lan_peers_of(&mdns, &tag, "me", &outcomes, &["livebox"]);
        got.truncate(MAX_LAN_PEERS);
        assert_eq!(
            got[0].host, "Livebox",
            "a live host outranks any BadTag host"
        );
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
