//! The watcher's wiring of the same-PC rule (spec 5.4 "つなぐアドレスの範囲"): it tells `WatchTargets` which PC it
//! runs on, so a record that names this PC only by host name or by IPv6 addresses is still dialled at `127.0.0.1`.

use super::fake::*;
use super::*;
use noriba_messaging::peers::PeerEvent;
use std::net::IpAddr;

/// A record of host `host` that lists only the IPv6 `addrs` (no IPv4 address) on `port`.
fn v6_record(
    name: &str,
    host: &str,
    addrs: &[&str],
    port: u16,
) -> noriba_messaging::discovery::DiscoveredPeer {
    let mut r = record(name, [0, 0, 0, 0], port);
    r.host = host.into();
    r.addresses = addrs.iter().map(|a| a.parse::<IpAddr>().unwrap()).collect();
    r
}

/// A watcher whose host is `me` and whose own listener port is `listen_port`.
fn watcher_on(listen_port: u16) -> (Arc<PeerTable>, MirrorWatcher) {
    let parts = HostParts::many_sessions();
    parts.guard.set_own_instance(OWN);
    let peers = PeerTable::new();
    let watcher = MirrorWatcher::start_with_timings(
        peers.clone(),
        key(),
        OwnHost {
            instance: OWN,
            hostname: "me".into(),
            listen_port,
            tag: [0; 32],
        },
        Arc::new(|| {}),
        Arc::new(AtomicBool::new(false)),
        parts,
        WatchTimings::default(),
    );
    (peers, watcher)
}

#[test]
fn a_record_naming_this_pc_by_host_name_and_a_foreign_ipv6_address_is_dialled_over_loopback() {
    // No IPv4 address and no own address: only the watcher's `set_local` (host "me") makes it a candidate.
    let f = fake(PEER);
    let (peers, _watcher) = watcher_on(1);
    peers.apply(PeerEvent::Resolved(v6_record(
        "a",
        "me",
        &["fd7a::5"],
        f.port,
    )));
    wait_until(
        "the fake to see a connection",
        Duration::from_secs(5),
        || !f.conns().is_empty(),
    );
}

#[test]
fn a_foreign_host_with_only_a_foreign_ipv6_address_is_never_dialled() {
    let f = fake(PEER);
    let (peers, _watcher) = watcher_on(1);
    peers.apply(PeerEvent::Resolved(v6_record(
        "a",
        "elsewhere",
        &["fd7a::5"],
        f.port,
    )));
    thread::sleep(Duration::from_millis(1500));
    assert!(f.conns().is_empty(), "{:?}", f.conns());
}

#[test]
fn a_record_on_the_watchers_own_listener_port_is_never_dialled() {
    // Both records name this PC (host "me", IPv6 only); one is on the watcher's own listener port.
    let own = fake(PEER);
    let other = fake([0xB2; 16]);
    let (peers, _watcher) = watcher_on(own.port);
    peers.apply(PeerEvent::Resolved(v6_record(
        "own",
        "me",
        &["fd7a::5"],
        own.port,
    )));
    peers.apply(PeerEvent::Resolved(v6_record(
        "other",
        "me",
        &["fd7a::6"],
        other.port,
    )));
    wait_until(
        "the other record to be dialled",
        Duration::from_secs(5),
        || !other.conns().is_empty(),
    );
    thread::sleep(Duration::from_millis(1000));
    assert!(own.conns().is_empty(), "{:?}", own.conns());
}
