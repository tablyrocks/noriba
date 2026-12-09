//! The mirror watcher's session state in the project (Task 21b): what the host wires around the watcher.
//! Own binary, like `messaging_watch`: these tests are timing-bound.

use std::net::{IpAddr, Ipv4Addr, SocketAddrV4};
use std::sync::Arc;

use noriba_gui::messaging::{HostParts, MessagingHost};
use noriba_messaging::discovery::{DiscoveredPeer, DiscoveryService};
use noriba_messaging::peers::{MAX_RECORDS_PER_IP, PeerEvent};
use noriba_pty::WakeFn;

fn host() -> MessagingHost {
    let wake: WakeFn = Arc::new(|| {});
    MessagingHost::new_with_discovery(
        "watch-session-test",
        zeroize::Zeroizing::new("correct horse battery staple".to_string()),
        wake,
        DiscoveryService::disabled(),
        HostParts::many_sessions(),
    )
    .expect("messaging host")
}

fn record(name: &str, ip: [u8; 4], port: u16) -> DiscoveredPeer {
    DiscoveredPeer {
        instance_name: name.into(),
        project_tag: "t".into(),
        terminal_id: "t".into(),
        role: "dev".into(),
        host: name.into(),
        desc: None,
        port,
        addresses: vec![IpAddr::V4(Ipv4Addr::from(ip))],
    }
}

/// Spec 5.4: the peer table's caps spare the records that point at a roster address, so a flood of
/// records on one IP cannot push the roster's address out of the table.
#[test]
fn the_peer_table_spares_the_addresses_of_the_roster() {
    let b = host();
    let roster_addr = SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 3), 4000);
    b.directory()
        .claim([0xA1; 16], roster_addr, "")
        .expect("a claim");
    b.peers()
        .apply(PeerEvent::Resolved(record("roster", [192, 0, 2, 3], 4000)));
    for n in 0..(MAX_RECORDS_PER_IP * 2) {
        b.peers().apply(PeerEvent::Resolved(record(
            &format!("flood-{n}"),
            [192, 0, 2, 3],
            5000 + n as u16,
        )));
    }
    let names: Vec<String> = b
        .peers()
        .snapshot()
        .into_iter()
        .map(|p| p.instance_name)
        .collect();
    assert!(names.contains(&"roster".to_string()), "{names:?}");
    assert!(names.len() <= MAX_RECORDS_PER_IP, "{names:?}");
}
