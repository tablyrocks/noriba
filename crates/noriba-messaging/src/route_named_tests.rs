//! Named peers over a /32 tunnel (#375): scope, tunnel-source route check and the dial through a connector.

use super::*;

const PEER: Ipv4Addr = Ipv4Addr::new(100, 120, 19, 84);
const TUNNEL_SRC: Ipv4Addr = Ipv4Addr::new(100, 68, 250, 16);

fn named_scope() -> NamedScope {
    NamedScope::new([PEER])
}

/// A LAN interface and a Tailscale-like /32 tunnel interface.
fn tunnel_table() -> Vec<IfaceV4> {
    vec![iface(192, 168, 1, 10, 24), iface(100, 68, 250, 16, 32)]
}

#[test]
fn a_named_ip_outside_the_own_subnets_routes_to_named() {
    let t = tunnel_table();
    let view = FakeNetView::new(t.clone()).source(PEER, TUNNEL_SRC);
    let cand = sa(100, 120, 19, 84, 51000);
    assert_eq!(
        named_route(cand, &t, &view, &named_scope()),
        Some(Ok(DialTarget::Named(cand)))
    );
}

#[test]
fn an_ip_outside_the_scope_is_still_refused() {
    let t = tunnel_table();
    let view = FakeNetView::new(t.clone()).source(ip(100, 99, 0, 1), TUNNEL_SRC);
    let cand = sa(100, 99, 0, 1, 51000);
    assert_eq!(named_route(cand, &t, &view, &named_scope()), None);
    assert_eq!(
        resolve_dial(cand, OWN_PORT, &t),
        Err(ScopeRefusal::OutsideOwnSubnets)
    );
    // The same named IP with an empty scope is refused as it always was.
    let named = sa(100, 120, 19, 84, 51000);
    assert_eq!(named_route(named, &t, &view, &NamedScope::default()), None);
    assert_eq!(
        resolve_dial(named, OWN_PORT, &t),
        Err(ScopeRefusal::OutsideOwnSubnets)
    );
}

#[test]
fn a_scope_entry_that_is_not_unicast_is_still_refused() {
    let t = tunnel_table();
    let view = FakeNetView::new(t.clone());
    let scope = NamedScope::new([ip(224, 0, 0, 251), ip(0, 1, 2, 3), ip(255, 255, 255, 255)]);
    for addr in [
        sa(224, 0, 0, 251, 5353),
        sa(0, 1, 2, 3, 1),
        sa(255, 255, 255, 255, 1),
    ] {
        assert_eq!(named_route(addr, &t, &view, &scope), None, "{addr}");
        assert_eq!(
            resolve_dial(addr, OWN_PORT, &t),
            Err(ScopeRefusal::NotUnicast),
            "{addr}"
        );
    }
}

#[test]
fn a_scope_entry_that_is_an_own_ip_keeps_the_own_pc_rules() {
    let t = tunnel_table();
    let view = FakeNetView::new(t.clone());
    let scope = NamedScope::new([TUNNEL_SRC]);
    let own = SocketAddrV4::new(TUNNEL_SRC, 51000);
    assert_eq!(named_route(own, &t, &view, &scope), None);
    assert_eq!(
        resolve_dial(own, OWN_PORT, &t),
        Ok(DialTarget::OwnPc(sa(127, 0, 0, 1, 51000)))
    );
    assert_eq!(
        resolve_dial(SocketAddrV4::new(TUNNEL_SRC, OWN_PORT), OWN_PORT, &t),
        Err(ScopeRefusal::OwnListener)
    );
}

#[test]
fn a_named_route_accepts_only_the_tunnel_source() {
    let t = tunnel_table();
    let dest = sa(100, 120, 19, 84, 51000);
    let view = FakeNetView::new(t.clone()).source(PEER, TUNNEL_SRC);
    assert_eq!(
        check_route(DialTarget::Named(dest), &t, &view),
        Ok(TUNNEL_SRC)
    );
}

#[test]
fn a_named_route_that_does_not_use_the_tunnel_leaves_the_tunnel() {
    let dest = sa(100, 120, 19, 84, 51000);
    // Carrier-grade NAT: the Wi-Fi's own address is in 100.64.0.0/10 (a /24 that does not hold the peer).
    let mut cgnat = tunnel_table();
    cgnat.push(iface(100, 70, 0, 5, 24));
    let sources = [
        // Tailscale is down: the default route leaves from the LAN interface.
        (tunnel_table(), ip(192, 168, 1, 10)),
        (cgnat, ip(100, 70, 0, 5)),
        (tunnel_table(), ip(127, 0, 0, 1)),
        // A source that is on no interface at all.
        (tunnel_table(), ip(203, 0, 113, 9)),
    ];
    for (t, src) in sources {
        let view = FakeNetView::new(t.clone()).source(PEER, src);
        assert_eq!(
            check_route(DialTarget::Named(dest), &t, &view),
            Err(RouteError::LeavesTunnel),
            "{src}"
        );
    }
}

#[test]
fn a_loopback_or_unspecified_slash_32_is_no_tunnel() {
    let dest = sa(100, 120, 19, 84, 51000);
    for src in [ip(127, 0, 0, 1), ip(0, 0, 0, 0)] {
        let t = vec![
            iface(192, 168, 1, 10, 24),
            IfaceV4 {
                ip: src,
                prefix: 32,
            },
        ];
        let view = FakeNetView::new(t.clone()).source(PEER, src);
        assert_eq!(
            tunnel_source(dest, &t, &view),
            Err(RouteError::LeavesTunnel),
            "{src}"
        );
    }
}

#[test]
fn a_named_route_with_no_route_or_no_source_leaves_the_tunnel() {
    let t = tunnel_table();
    let dest = sa(100, 120, 19, 84, 51000);
    // The fake view has no source for the destination: the UDP connect failed.
    let view = FakeNetView::new(t.clone());
    assert_eq!(
        tunnel_source(dest, &t, &view),
        Err(RouteError::LeavesTunnel)
    );
}

#[test]
fn a_named_dial_maps_to_a_listener_and_reports_the_tunnel_source() {
    let view = FakeNetView::new(tunnel_table()).source(PEER, TUNNEL_SRC);
    let seam = Seam::new();
    seam.reported.set(Some(TUNNEL_SRC));
    let cand = sa(100, 120, 19, 84, 51000);
    let (_stream, target) =
        dial_fake_named(cand, &view, &named_scope(), far(), &seam).expect("a named dial");
    assert_eq!(target, DialTarget::Named(cand));
    assert_eq!(seam.calls.get(), 1);
    assert_eq!(seam.last_addr.get(), Some(cand));
}

#[test]
fn a_named_dial_whose_stream_reports_another_source_is_reset() {
    use std::io::Read;
    let view = FakeNetView::new(tunnel_table()).source(PEER, TUNNEL_SRC);
    let seam = Seam::new();
    // The route check passed, but the connected socket left from the LAN interface.
    seam.reported.set(Some(ip(192, 168, 1, 10)));
    let err = dial_fake_named(
        sa(100, 120, 19, 84, 51000),
        &view,
        &named_scope(),
        far(),
        &seam,
    )
    .unwrap_err();
    assert!(matches!(err, DialError::Route(RouteError::SourceChanged)));
    let mut peer = seam.server.borrow_mut().take().expect("seam accepted");
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let mut buf = [0u8; 1];
    match peer.read(&mut buf) {
        Err(e) => assert_eq!(e.kind(), io::ErrorKind::ConnectionReset, "{e:?}"),
        Ok(n) => panic!("expected a reset, read {n} bytes"),
    }
}

#[test]
fn a_named_dial_refused_by_the_route_opens_no_connection() {
    // Tailscale down: the default route's source is the LAN interface.
    let view = FakeNetView::new(tunnel_table()).source(PEER, ip(192, 168, 1, 10));
    let seam = Seam::new();
    let err = dial_fake_named(
        sa(100, 120, 19, 84, 51000),
        &view,
        &named_scope(),
        far(),
        &seam,
    )
    .unwrap_err();
    assert!(matches!(err, DialError::Route(RouteError::LeavesTunnel)));
    assert_eq!(seam.calls.get(), 0);
}

#[test]
fn dial_lan_via_maps_a_named_ip_to_a_loopback_listener() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let view = FakeNetView::new(tunnel_table()).source(PEER, TUNNEL_SRC);
    let to_loopback = move |a: SocketAddrV4, t: Duration| -> io::Result<(TcpStream, Ipv4Addr)> {
        assert_eq!(*a.ip(), PEER);
        let s = TcpStream::connect_timeout(&sa(127, 0, 0, 1, a.port()).into(), t)?;
        Ok((s, TUNNEL_SRC))
    };
    let (stream, target) = dial_lan_via(
        sa(100, 120, 19, 84, port),
        OWN_PORT,
        &view,
        &named_scope(),
        far(),
        &to_loopback,
    )
    .expect("a named dial through the connector");
    assert_eq!(target, DialTarget::Named(sa(100, 120, 19, 84, port)));
    let (accepted, _) = listener.accept().unwrap();
    assert_eq!(accepted.peer_addr().unwrap(), stream.local_addr().unwrap());
    // Another reported source is a changed source.
    let other = move |a: SocketAddrV4, t: Duration| -> io::Result<(TcpStream, Ipv4Addr)> {
        let s = TcpStream::connect_timeout(&sa(127, 0, 0, 1, a.port()).into(), t)?;
        Ok((s, ip(192, 168, 1, 10)))
    };
    let err = dial_lan_via(
        sa(100, 120, 19, 84, port),
        OWN_PORT,
        &view,
        &named_scope(),
        far(),
        &other,
    )
    .unwrap_err();
    assert!(matches!(err, DialError::Route(RouteError::SourceChanged)));
}

// ---- the route order of a named IP (spec v3 5.4) -----------------------------------

const WIFI: Ipv4Addr = Ipv4Addr::new(100, 70, 0, 5);

/// A carrier-grade NAT Wi-Fi whose /10 holds the peer, and the tunnel /32.
fn cgnat_wide_table() -> Vec<IfaceV4> {
    vec![iface(100, 70, 0, 5, 10), iface(100, 68, 250, 16, 32)]
}

fn named_dial(
    cand: SocketAddrV4,
    view: &FakeNetView,
    scope: &NamedScope,
    seam: &Seam,
) -> Result<(TcpStream, DialTarget), DialError> {
    dial_fake_named(cand, view, scope, far(), seam)
}

#[test]
fn named_route_is_none_for_an_ip_outside_the_scope() {
    let t = tunnel_table();
    let view = FakeNetView::new(t.clone());
    assert_eq!(
        named_route(sa(100, 99, 0, 1, 1), &t, &view, &named_scope()),
        None
    );
    assert_eq!(
        named_route(sa(100, 120, 19, 84, 1), &t, &view, &NamedScope::default()),
        None
    );
}

#[test]
fn named_route_leaves_not_unicast_and_own_pc_to_the_generic_path() {
    let t = tunnel_table();
    let view = FakeNetView::new(t.clone());
    let scope = NamedScope::new([ip(224, 0, 0, 251), TUNNEL_SRC]);
    assert_eq!(named_route(sa(224, 0, 0, 251, 1), &t, &view, &scope), None);
    assert_eq!(
        named_route(SocketAddrV4::new(TUNNEL_SRC, 1), &t, &view, &scope),
        None
    );
}

#[test]
fn a_wide_cgnat_wifi_with_the_tunnel_up_dials_named() {
    let t = cgnat_wide_table();
    let view = FakeNetView::new(t).source(PEER, TUNNEL_SRC);
    let seam = Seam::new();
    seam.reported.set(Some(TUNNEL_SRC));
    let cand = sa(100, 120, 19, 84, 51000);
    let (_s, target) = named_dial(cand, &view, &named_scope(), &seam).expect("named");
    assert_eq!(target, DialTarget::Named(cand));
}

#[test]
fn a_wide_cgnat_wifi_with_the_tunnel_down_is_refused_without_connecting() {
    let t = cgnat_wide_table();
    // Tailscale is down: the OS sends from the Wi-Fi address, which holds the peer in its /10.
    let view = FakeNetView::new(t).source(PEER, WIFI);
    let seam = Seam::new();
    let err = named_dial(sa(100, 120, 19, 84, 51000), &view, &named_scope(), &seam).unwrap_err();
    assert!(
        matches!(err, DialError::Route(RouteError::LeavesTunnel)),
        "{err:?}"
    );
    assert_eq!(seam.calls.get(), 0);
}

#[test]
fn a_narrow_cgnat_wifi_with_the_tunnel_down_is_refused() {
    let t = vec![iface(100, 70, 0, 5, 24), iface(100, 68, 250, 16, 32)];
    let view = FakeNetView::new(t).source(PEER, WIFI);
    let seam = Seam::new();
    let err = named_dial(sa(100, 120, 19, 84, 51000), &view, &named_scope(), &seam).unwrap_err();
    assert!(
        matches!(err, DialError::Route(RouteError::LeavesTunnel)),
        "{err:?}"
    );
    assert_eq!(seam.calls.get(), 0);
}

#[test]
fn a_named_home_lan_ip_is_lan_unless_the_tunnel_carries_it() {
    let lan = sa(192, 168, 1, 20, 51000);
    let scope = NamedScope::new([ip(192, 168, 1, 20)]);
    let t = tunnel_table();
    // The OS sends from the LAN interface: the existing Lan rules apply.
    let via_lan = FakeNetView::new(t.clone()).source(*lan.ip(), ip(192, 168, 1, 10));
    assert_eq!(
        named_route(lan, &t, &via_lan, &scope),
        Some(Ok(DialTarget::Lan(lan)))
    );
    let seam = Seam::new();
    seam.reported.set(Some(ip(192, 168, 1, 10)));
    let (_s, target) = named_dial(lan, &via_lan, &scope, &seam).expect("lan");
    assert_eq!(target, DialTarget::Lan(lan));
    // The tunnel /32 carries it (a subnet route): Named, whatever the own subnets say.
    let via_tunnel = FakeNetView::new(t.clone()).source(*lan.ip(), TUNNEL_SRC);
    assert_eq!(
        named_route(lan, &t, &via_tunnel, &scope),
        Some(Ok(DialTarget::Named(lan)))
    );
}

#[test]
fn a_named_ip_outside_the_subnets_without_a_tunnel_is_refused() {
    let t = tunnel_table();
    let cand = sa(8, 8, 8, 8, 1);
    let view = FakeNetView::new(t.clone()).source(*cand.ip(), ip(192, 168, 1, 10));
    assert_eq!(
        named_route(cand, &t, &view, &NamedScope::new([*cand.ip()])),
        Some(Err(RouteError::LeavesTunnel))
    );
}

#[test]
fn a_non_named_ip_inside_the_cgnat_subnet_is_still_lan() {
    let t = cgnat_wide_table();
    let view = FakeNetView::new(t.clone()).source(PEER, WIFI);
    let cand = sa(100, 120, 19, 84, 51000);
    // Not in the scope: exactly today's behaviour.
    assert_eq!(named_route(cand, &t, &view, &NamedScope::default()), None);
    assert_eq!(resolve_dial(cand, OWN_PORT, &t), Ok(DialTarget::Lan(cand)));
    let seam = Seam::new();
    seam.reported.set(Some(WIFI));
    let (_s, target) = named_dial(cand, &view, &NamedScope::default(), &seam).expect("lan");
    assert_eq!(target, DialTarget::Lan(cand));
}

#[test]
fn in_cgnat_covers_exactly_100_64_0_0_to_100_127_255_255() {
    for (addr, want) in [
        (ip(100, 63, 255, 255), false),
        (ip(100, 64, 0, 0), true),
        (ip(100, 127, 255, 255), true),
        (ip(100, 128, 0, 0), false),
        (ip(101, 64, 0, 1), false),
        (ip(99, 64, 0, 1), false),
    ] {
        assert_eq!(in_cgnat(addr), want, "{addr}");
    }
}

#[test]
fn a_named_ip_just_outside_the_cgnat_range_in_an_own_subnet_stays_lan() {
    // 100.128.0.1 is not carrier-grade NAT, so the normal own-subnet rule applies with the tunnel down.
    let t = vec![iface(100, 0, 0, 5, 8), iface(100, 68, 250, 16, 32)];
    let cand = sa(100, 128, 0, 1, 51000);
    let view = FakeNetView::new(t.clone()).source(*cand.ip(), ip(100, 0, 0, 5));
    assert_eq!(
        named_route(cand, &t, &view, &NamedScope::new([*cand.ip()])),
        Some(Ok(DialTarget::Lan(cand)))
    );
}

/// S1 (#375): a named IP in 100.64.0.0/10 needs a tunnel source that is itself in 100.64.0.0/10.
#[test]
fn a_cgnat_named_ip_with_a_non_cgnat_slash_32_source_leaves_the_tunnel() {
    let cand = sa(100, 120, 19, 84, 51000);
    let sources = [
        // Cloudflare WARP-like adapter.
        ip(172, 16, 0, 2),
        // A PPP-like adapter holding a public /32.
        ip(203, 0, 113, 9),
    ];
    for src in sources {
        let t = vec![iface(192, 168, 1, 10, 24), iface_ip(src, 32)];
        let view = FakeNetView::new(t.clone()).source(PEER, src);
        assert_eq!(
            named_route(cand, &t, &view, &named_scope()),
            Some(Err(RouteError::LeavesTunnel)),
            "{src}"
        );
        assert_eq!(
            check_route(DialTarget::Named(cand), &t, &view),
            Err(RouteError::LeavesTunnel),
            "{src}"
        );
    }
}

#[test]
fn a_cgnat_named_ip_with_a_cgnat_slash_32_source_is_named() {
    let t = tunnel_table();
    let view = FakeNetView::new(t.clone()).source(PEER, TUNNEL_SRC);
    let cand = sa(100, 120, 19, 84, 51000);
    assert_eq!(
        named_route(cand, &t, &view, &named_scope()),
        Some(Ok(DialTarget::Named(cand)))
    );
}

#[test]
fn a_non_cgnat_named_ip_keeps_the_any_slash_32_rule() {
    let peer = ip(10, 99, 0, 7);
    let src = ip(172, 16, 0, 2);
    let t = vec![iface(192, 168, 1, 10, 24), iface_ip(src, 32)];
    let view = FakeNetView::new(t.clone()).source(peer, src);
    let cand = SocketAddrV4::new(peer, 51000);
    let scope = NamedScope::new([peer]);
    assert_eq!(
        named_route(cand, &t, &view, &scope),
        Some(Ok(DialTarget::Named(cand)))
    );
    assert_eq!(check_route(DialTarget::Named(cand), &t, &view), Ok(src));
}

fn iface_ip(ip: Ipv4Addr, prefix: u8) -> IfaceV4 {
    IfaceV4 { ip, prefix }
}
