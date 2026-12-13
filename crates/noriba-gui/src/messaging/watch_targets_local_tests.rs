//! The same-PC rule of spec 5.4 ("つなぐアドレスの範囲": a record that names this PC is dialled at `127.0.0.1`).

use super::*;
use crate::messaging::guard::{Clock, FakeClock};
use std::net::{IpAddr, Ipv4Addr};

const OWN_PORT: u16 = 5000;

fn guard() -> ProjectGuard {
    let g = ProjectGuard::new(Arc::new(FakeClock::new()) as Arc<dyn Clock>);
    g.set_own_instance([0x0F; 16]);
    g
}

fn local() -> LocalPc {
    LocalPc {
        host: "MY-PC".into(),
        listen_port: OWN_PORT,
        addrs: ["192.168.0.12", "fe80::1", "240b:12::7"]
            .iter()
            .map(|a| a.parse::<IpAddr>().unwrap())
            .collect(),
    }
}

fn record(host: &str, port: u16, addrs: &[&str]) -> DiscoveredPeer {
    DiscoveredPeer {
        instance_name: format!("t_{host}_{port}._noriba._tcp.local."),
        project_tag: "h".into(),
        terminal_id: "t".into(),
        role: "dev".into(),
        host: host.into(),
        desc: None,
        port,
        addresses: addrs.iter().map(|a| a.parse().unwrap()).collect(),
    }
}

fn candidates_of(local: LocalPc, rec: DiscoveredPeer) -> Vec<SocketAddrV4> {
    let mut t = WatchTargets::new();
    t.set_local(local);
    t.refresh(&[], &guard(), &[rec], &[]);
    let mut v: Vec<_> = t.candidates.keys().copied().collect();
    v.sort();
    v
}

fn loopback(port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)
}

#[test]
fn a_record_with_only_own_ipv6_addresses_gives_the_loopback_candidate() {
    let got = candidates_of(local(), record("other", 4000, &["fe80::1", "240b:12::7"]));
    assert_eq!(got, vec![loopback(4000)]);
}

#[test]
fn a_record_with_only_the_ipv6_loopback_gives_the_loopback_candidate() {
    let got = candidates_of(local(), record("other", 4000, &["::1"]));
    assert_eq!(got, vec![loopback(4000)]);
}

#[test]
fn a_record_naming_the_local_host_gives_the_loopback_candidate_whatever_its_addresses() {
    let got = candidates_of(local(), record("my-pc", 4000, &["fd00::9"]));
    assert_eq!(got, vec![loopback(4000)]);
}

#[test]
fn an_own_ipv4_address_is_dialled_once_through_loopback_not_as_a_second_candidate() {
    let got = candidates_of(local(), record("other", 4000, &["192.168.0.12", "fe80::1"]));
    assert_eq!(got, vec![loopback(4000)]);
}

#[test]
fn a_foreign_address_of_a_record_that_names_this_pc_stays_a_candidate() {
    let got = candidates_of(local(), record("other", 4000, &["fe80::1", "192.168.0.40"]));
    assert_eq!(
        got,
        vec![
            loopback(4000),
            SocketAddrV4::new(Ipv4Addr::new(192, 168, 0, 40), 4000)
        ]
    );
}

#[test]
fn a_record_on_our_own_listener_port_gives_no_candidate() {
    let got = candidates_of(
        local(),
        record("my-pc", OWN_PORT, &["fe80::1", "192.168.0.12"]),
    );
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn a_foreign_ipv6_only_record_still_gives_none() {
    let got = candidates_of(local(), record("other", 4000, &["fd7a::5", "fe80::99"]));
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn a_foreign_record_keeps_its_ipv4_candidates() {
    let got = candidates_of(local(), record("other", 4000, &["192.168.0.40"]));
    assert_eq!(
        got,
        vec![SocketAddrV4::new(Ipv4Addr::new(192, 168, 0, 40), 4000)]
    );
}

#[test]
fn a_loopback_ipv4_address_of_the_record_stays_as_it_is_and_adds_no_second_loopback_candidate() {
    let got = candidates_of(local(), record("my-pc", 4000, &["127.0.0.9", "fe80::1"]));
    assert_eq!(
        got,
        vec![SocketAddrV4::new(Ipv4Addr::new(127, 0, 0, 9), 4000)]
    );
}

#[test]
fn a_loopback_record_on_our_own_listener_port_gives_no_candidate() {
    let got = candidates_of(local(), record("my-pc", OWN_PORT, &["127.0.0.1"]));
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn the_loopback_address_of_the_interface_table_is_not_folded_away() {
    let mut l = local();
    l.addrs.insert(IpAddr::V4(Ipv4Addr::LOCALHOST));
    let got = candidates_of(l, record("my-pc", 4000, &["127.0.0.1"]));
    assert_eq!(got, vec![loopback(4000)]);
}

/// #357 M2: another host of this process (another project) listens on 4731; a record that names this PC and
/// carries that port gives no candidate, as one on our own port does.
#[test]
fn a_record_on_another_listener_port_of_this_process_gives_no_candidate() {
    use noriba_messaging::route::register_own_listener;
    let _own = register_own_listener(OWN_PORT, "alpha");
    let other = register_own_listener(4731, "beta");
    let kept = candidates_of(local(), record("my-pc", 4732, &["fe80::1"]));
    assert_eq!(
        kept,
        vec![loopback(4732)],
        "a port nobody here owns is kept"
    );
    let got = candidates_of(local(), record("my-pc", 4731, &["fe80::1", "192.168.0.12"]));
    assert!(got.is_empty(), "{got:?}");
    let got = candidates_of(local(), record("my-pc", 4731, &["127.0.0.1"]));
    assert!(got.is_empty(), "{got:?}");
    drop(other);
    let got = candidates_of(local(), record("my-pc", 4731, &["fe80::1"]));
    assert_eq!(got, vec![loopback(4731)], "the port is free again");
}

/// #357 M3: forged records of this PC's host name on many ports synthesize at most `MAX_SYNTHESIZED_LOOPBACK`
/// loopback candidates; the same refresh still keeps a foreign record's own addresses.
#[test]
fn synthesized_loopback_candidates_are_capped() {
    let mut t = WatchTargets::new();
    t.set_local(local());
    let mut recs: Vec<_> = (0..40)
        .map(|i| record("my-pc", 6000 + i, &["fe80::1"]))
        .collect();
    recs.push(record("elsewhere", 7000, &["192.168.0.77"]));
    t.refresh(&[], &guard(), &recs, &[]);
    let loop_n = t.candidates.keys().filter(|a| a.ip().is_loopback()).count();
    assert_eq!(loop_n, MAX_SYNTHESIZED_LOOPBACK, "capped, and not fewer");
    assert!(
        t.candidates
            .contains_key(&"192.168.0.77:7000".parse().unwrap()),
        "an address that is not synthesized is not counted"
    );
}
