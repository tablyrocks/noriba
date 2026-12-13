//! Lookup answers as the fifth candidate source (#375, spec 5.3 "watch_targets").

use super::merge;
use crate::messaging::guard::{FakeClock, ProjectGuard};
use crate::messaging::watch_targets::{MAX_CANDIDATES, Sources, WatchTargets};
use noriba_messaging::discovery::DiscoveredPeer;
use std::net::{IpAddr, Ipv4Addr, SocketAddrV4};
use std::sync::Arc;

fn guard() -> ProjectGuard {
    let g = ProjectGuard::new(Arc::new(FakeClock::new()));
    g.set_own_instance([0x0F; 16]);
    g
}

/// `100.64.0.<host>:<port>`, a tailnet-looking address.
fn named(host: u8, port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(100, 64, 0, host), port)
}

fn mdns(ip: &str, port: u16) -> DiscoveredPeer {
    DiscoveredPeer {
        instance_name: format!("t_{ip}_{port}._noriba._tcp.local."),
        project_tag: "h".into(),
        terminal_id: "t".into(),
        role: "dev".into(),
        host: "host".into(),
        desc: None,
        port,
        addresses: vec![ip.parse::<IpAddr>().unwrap()],
    }
}

#[test]
fn a_named_answer_becomes_a_candidate_with_the_named_bit() {
    let g = guard();
    let mut t = WatchTargets::new();
    let addr = named(5, 4000);
    t.refresh(&[], &g, &[], &[addr]);
    let s = t.sources_of(addr).expect("a candidate");
    assert!(s.contains(Sources::NAMED));
    assert!(!s.contains(Sources::MDNS));
}

#[test]
fn the_same_address_from_mdns_carries_both_bits() {
    let g = guard();
    let mut t = WatchTargets::new();
    let addr = named(6, 5000);
    t.refresh(&[], &g, &[mdns("100.64.0.6", 5000)], &[addr]);
    let s = t.sources_of(addr).expect("a candidate");
    assert!(s.contains(Sources::NAMED) && s.contains(Sources::MDNS));
}

#[test]
fn a_named_candidate_survives_the_cap_while_unprotected_mdns_ones_go() {
    let g = guard();
    let mut t = WatchTargets::new();
    let addr = named(7, 4000);
    // The named candidate is the oldest of the table from here on.
    t.refresh(&[], &g, &[], &[addr]);
    let many: Vec<DiscoveredPeer> = (0..MAX_CANDIDATES + 10)
        .map(|k| mdns(&format!("10.9.{}.{}", k / 200, k % 200 + 1), 5000))
        .collect();
    t.refresh(&[], &g, &many, &[addr]);
    assert!(
        t.sources_of(addr).is_some(),
        "the named candidate is protected"
    );
    assert!(
        t.sources_of(SocketAddrV4::new(Ipv4Addr::new(10, 9, 0, 1), 5000))
            .is_none(),
        "the oldest unprotected mDNS candidate went instead"
    );
}

#[test]
fn an_answer_that_disappears_leaves_no_candidate_on_the_next_refresh() {
    let g = guard();
    let mut t = WatchTargets::new();
    let addr = named(8, 4000);
    t.refresh(&[], &g, &[], &[addr]);
    assert!(t.sources_of(addr).is_some());
    t.refresh(&[], &g, &[], &[]);
    assert!(t.sources_of(addr).is_none());
}

#[test]
fn merge_skips_port_zero_and_names_the_source() {
    let mut got: Vec<(SocketAddrV4, Sources)> = Vec::new();
    let mut add = |a: SocketAddrV4, s: Sources, claim: Option<_>| {
        assert!(claim.is_none(), "an answer names no instance");
        got.push((a, s));
    };
    merge(&mut add, &[named(9, 0), named(9, 4000)]);
    assert_eq!(got, vec![(named(9, 4000), Sources::NAMED)]);
}
