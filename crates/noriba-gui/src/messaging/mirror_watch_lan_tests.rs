//! The watcher's publication of the LAN PCs of its project (#375, spec 5.9): the records of its tag become the
//! project's `LanPeers` snapshot, a removed record leaves it, and a record of another tag never enters.

use super::fake::*;
use super::*;
use noriba_messaging::peers::PeerEvent;

fn lan_record(
    name: &str,
    host: &str,
    tag_hex: &str,
) -> noriba_messaging::discovery::DiscoveredPeer {
    // A loopback port nobody listens on: listed by the snapshot, and a dial to it just fails (loopback only).
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut r = record(name, [127, 0, 0, 1], port);
    r.host = host.into();
    r.project_tag = tag_hex.into();
    r
}

#[test]
fn the_watcher_publishes_the_lan_pcs_of_its_tag_and_drops_a_removed_one() {
    let tag_hex = noriba_messaging::crypto::project_tag("proj");
    let tag = noriba_messaging::lookup::tag_bytes(&tag_hex).unwrap();
    let parts = HostParts::many_sessions();
    parts.guard.set_own_instance(OWN);
    let lan = parts.lan_peers.clone();
    let peers = PeerTable::new();
    let _watcher = MirrorWatcher::start_with_timings(
        peers.clone(),
        key(),
        OwnHost {
            instance: OWN,
            hostname: "me".into(),
            listen_port: 9,
            tag,
        },
        Arc::new(|| {}),
        Arc::new(AtomicBool::new(false)),
        parts,
        WatchTimings::default(),
    );
    peers.apply(PeerEvent::Resolved(lan_record("a", "penkichi", &tag_hex)));
    peers.apply(PeerEvent::Resolved(lan_record(
        "b",
        "stranger",
        &noriba_messaging::crypto::project_tag("other"),
    )));
    wait_until("the snapshot", Duration::from_secs(5), || {
        !lan.snapshot().is_empty()
    });
    let hosts: Vec<String> = lan.snapshot().into_iter().map(|p| p.host).collect();
    assert_eq!(hosts, ["penkichi"], "only a record of the project's tag");
    peers.apply(PeerEvent::Removed {
        fullname: "a".into(),
    });
    wait_until("the snapshot to empty", Duration::from_secs(5), || {
        lan.snapshot().is_empty()
    });
}

#[test]
fn a_watcher_of_an_older_epoch_publishes_nothing_after_the_credentials_moved_on() {
    let tag_hex = noriba_messaging::crypto::project_tag("proj");
    let tag = noriba_messaging::lookup::tag_bytes(&tag_hex).unwrap();
    let parts = HostParts::many_sessions();
    parts.guard.set_own_instance(OWN);
    let lan = parts.lan_peers.clone();
    let guard = parts.guard.clone();
    let peers = PeerTable::new();
    let _watcher = MirrorWatcher::start_with_timings(
        peers.clone(),
        key(),
        OwnHost {
            instance: OWN,
            hostname: "me".into(),
            listen_port: 9,
            tag,
        },
        Arc::new(|| {}),
        Arc::new(AtomicBool::new(false)),
        parts,
        WatchTimings::default(),
    );
    // The credentials move on right after the start: the epoch was fixed when the watcher started, so it must not
    // adopt the new one.
    let epoch = guard.advance_epoch();
    lan.begin_epoch(epoch);
    peers.apply(PeerEvent::Resolved(lan_record("a", "penkichi", &tag_hex)));
    thread::sleep(Duration::from_millis(800));
    assert!(lan.snapshot().is_empty(), "{:?}", lan.snapshot());
}
