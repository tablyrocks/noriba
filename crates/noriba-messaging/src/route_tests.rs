use super::*;
use crate::named::NamedScope;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::net::{SocketAddr, TcpListener};
use std::sync::atomic::{AtomicBool, Ordering};

const OWN_PORT: u16 = 47000;

fn ip(a: u8, b: u8, c: u8, d: u8) -> Ipv4Addr {
    Ipv4Addr::new(a, b, c, d)
}

fn sa(a: u8, b: u8, c: u8, d: u8, port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(ip(a, b, c, d), port)
}

fn iface(a: u8, b: u8, c: u8, d: u8, prefix: u8) -> IfaceV4 {
    IfaceV4 {
        ip: ip(a, b, c, d),
        prefix,
    }
}

/// Interface table + per-destination source map + an "unavailable" switch.
struct FakeNetView {
    table: Vec<IfaceV4>,
    sources: HashMap<Ipv4Addr, Ipv4Addr>,
    unavailable: AtomicBool,
}

impl FakeNetView {
    fn new(table: Vec<IfaceV4>) -> Self {
        Self {
            table,
            sources: HashMap::new(),
            unavailable: AtomicBool::new(false),
        }
    }
    fn source(mut self, dest: Ipv4Addr, src: Ipv4Addr) -> Self {
        self.sources.insert(dest, src);
        self
    }
}

impl NetView for FakeNetView {
    fn interfaces(&self) -> io::Result<Vec<IfaceV4>> {
        if self.unavailable.load(Ordering::SeqCst) {
            return Err(io::Error::other("no interface table"));
        }
        Ok(self.table.clone())
    }
    fn source_for(&self, dest: SocketAddrV4) -> io::Result<Ipv4Addr> {
        self.sources
            .get(dest.ip())
            .copied()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NetworkUnreachable, "no route"))
    }
}

fn lan_table() -> Vec<IfaceV4> {
    vec![iface(127, 0, 0, 1, 8), iface(192, 168, 1, 5, 24)]
}

fn far() -> Instant {
    Instant::now() + Duration::from_secs(5)
}

// ---- resolve_dial -----------------------------------------------------------------

#[test]
fn multicast_broadcast_and_unspecified_are_not_unicast() {
    let t = lan_table();
    for addr in [
        sa(224, 0, 0, 251, 5353),
        sa(239, 255, 255, 250, 1900),
        sa(255, 255, 255, 255, 1),
        sa(192, 168, 1, 255, 1),
        sa(0, 0, 0, 0, 1),
    ] {
        assert_eq!(
            resolve_dial(addr, OWN_PORT, &t, &NamedScope::default()),
            Err(ScopeRefusal::NotUnicast),
            "{addr}"
        );
    }
}

#[test]
fn an_address_outside_every_own_subnet_is_refused() {
    let t = lan_table();
    for addr in [
        sa(192, 168, 2, 20, 1),
        sa(8, 8, 8, 8, 1),
        sa(169, 254, 3, 3, 1),
    ] {
        assert_eq!(
            resolve_dial(addr, OWN_PORT, &t, &NamedScope::default()),
            Err(ScopeRefusal::OutsideOwnSubnets),
            "{addr}"
        );
    }
}

#[test]
fn an_own_ip_or_a_loopback_address_dials_loopback() {
    let t = lan_table();
    let want = Ok(DialTarget::OwnPc(sa(127, 0, 0, 1, 51000)));
    assert_eq!(
        resolve_dial(
            sa(192, 168, 1, 5, 51000),
            OWN_PORT,
            &t,
            &NamedScope::default()
        ),
        want
    );
    assert_eq!(
        resolve_dial(
            sa(127, 0, 0, 1, 51000),
            OWN_PORT,
            &t,
            &NamedScope::default()
        ),
        want
    );
    assert_eq!(
        resolve_dial(
            sa(127, 3, 4, 5, 51000),
            OWN_PORT,
            &t,
            &NamedScope::default()
        ),
        want
    );
}

#[test]
fn the_own_listener_is_never_dialled() {
    let t = lan_table();
    for addr in [
        sa(192, 168, 1, 5, OWN_PORT),
        sa(127, 0, 0, 1, OWN_PORT),
        sa(127, 9, 9, 9, OWN_PORT),
    ] {
        assert_eq!(
            resolve_dial(addr, OWN_PORT, &t, &NamedScope::default()),
            Err(ScopeRefusal::OwnListener),
            "{addr}"
        );
    }
    // The same port on another PC of the LAN is a different listener.
    assert_eq!(
        resolve_dial(
            sa(192, 168, 1, 20, OWN_PORT),
            OWN_PORT,
            &t,
            &NamedScope::default()
        ),
        Ok(DialTarget::Lan(sa(192, 168, 1, 20, OWN_PORT)))
    );
}

#[test]
fn a_peer_in_an_own_subnet_is_a_lan_target() {
    let t = lan_table();
    assert_eq!(
        resolve_dial(
            sa(192, 168, 1, 20, 51000),
            OWN_PORT,
            &t,
            &NamedScope::default()
        ),
        Ok(DialTarget::Lan(sa(192, 168, 1, 20, 51000)))
    );
    assert!(in_dial_scope(ip(192, 168, 1, 20), &t));
    assert!(!in_dial_scope(ip(192, 168, 2, 20), &t));
    assert!(!in_dial_scope(ip(224, 0, 0, 1), &t));
}

#[test]
fn the_dial_scope_keeps_own_pc_addresses_and_drops_non_unicast_ones() {
    let t = lan_table();
    for a in [ip(127, 0, 0, 1), ip(127, 3, 4, 5), ip(192, 168, 1, 5)] {
        assert!(in_dial_scope(a, &t), "{a}");
    }
    for a in [
        ip(224, 0, 0, 251),
        ip(255, 255, 255, 255),
        ip(192, 168, 1, 255),
        ip(192, 168, 1, 0),
        ip(0, 0, 0, 0),
        ip(8, 8, 8, 8),
    ] {
        assert!(!in_dial_scope(a, &t), "{a}");
    }
}

#[test]
fn a_subnet_network_address_is_not_unicast_but_only_for_prefixes_up_to_30() {
    let t = lan_table();
    assert_eq!(
        resolve_dial(sa(192, 168, 1, 0, 1), OWN_PORT, &t, &NamedScope::default()),
        Err(ScopeRefusal::NotUnicast)
    );
    // A /31 has no network or broadcast address: both ends are hosts.
    let p2p = vec![iface(10, 0, 0, 1, 31)];
    assert_eq!(
        resolve_dial(sa(10, 0, 0, 0, 1), OWN_PORT, &p2p, &NamedScope::default()),
        Ok(DialTarget::Lan(sa(10, 0, 0, 0, 1)))
    );
}

#[test]
fn link_local_needs_an_interface_with_a_link_local_address() {
    let mut t = lan_table();
    assert!(!in_dial_scope(ip(169, 254, 7, 7), &t));
    t.push(iface(169, 254, 1, 1, 16));
    assert_eq!(
        resolve_dial(
            sa(169, 254, 7, 7, 51000),
            OWN_PORT,
            &t,
            &NamedScope::default()
        ),
        Ok(DialTarget::Lan(sa(169, 254, 7, 7, 51000)))
    );
}

// ---- check_route ------------------------------------------------------------------

#[test]
fn wifi_and_ethernet_on_one_subnet_accept_either_source() {
    let t = vec![iface(192, 168, 1, 5, 24), iface(192, 168, 1, 6, 24)];
    let dest = sa(192, 168, 1, 20, 51000);
    for src in [ip(192, 168, 1, 5), ip(192, 168, 1, 6)] {
        let view = FakeNetView::new(t.clone()).source(*dest.ip(), src);
        assert_eq!(check_route(DialTarget::Lan(dest), &t, &view), Ok(src));
    }
}

#[test]
fn a_route_through_a_vpn_with_a_wider_prefix_leaves_the_lan() {
    // VPN adapter 10.8.0.5/16 covers the LAN 10.8.1.0/24; the /24 is the longer prefix.
    let t = vec![iface(10, 8, 0, 5, 16), iface(10, 8, 1, 7, 24)];
    let dest = sa(10, 8, 1, 20, 51000);
    let via_vpn = FakeNetView::new(t.clone()).source(*dest.ip(), ip(10, 8, 0, 5));
    assert_eq!(
        check_route(DialTarget::Lan(dest), &t, &via_vpn),
        Err(RouteError::LeavesLan)
    );
    let via_lan = FakeNetView::new(t.clone()).source(*dest.ip(), ip(10, 8, 1, 7));
    assert_eq!(
        check_route(DialTarget::Lan(dest), &t, &via_lan),
        Ok(ip(10, 8, 1, 7))
    );
}

#[test]
fn a_source_on_an_interface_without_the_destination_subnet_leaves_the_lan() {
    let t = vec![iface(192, 168, 1, 5, 24), iface(172, 16, 0, 9, 24)];
    let dest = sa(192, 168, 1, 20, 51000);
    let view = FakeNetView::new(t.clone()).source(*dest.ip(), ip(172, 16, 0, 9));
    assert_eq!(
        check_route(DialTarget::Lan(dest), &t, &view),
        Err(RouteError::LeavesLan)
    );
    // An unknown source address (not one of ours at all) is no better.
    let view = FakeNetView::new(t.clone()).source(*dest.ip(), ip(203, 0, 113, 9));
    assert_eq!(
        check_route(DialTarget::Lan(dest), &t, &view),
        Err(RouteError::LeavesLan)
    );
}

#[test]
fn no_route_at_all_leaves_the_lan() {
    let t = lan_table();
    let view = FakeNetView::new(t.clone());
    assert_eq!(
        check_route(DialTarget::Lan(sa(192, 168, 1, 20, 1)), &t, &view),
        Err(RouteError::LeavesLan)
    );
}

#[test]
fn link_local_with_a_link_local_interface_is_accepted() {
    let t = vec![iface(169, 254, 1, 1, 16), iface(192, 168, 1, 5, 24)];
    let dest = sa(169, 254, 7, 7, 51000);
    let view = FakeNetView::new(t.clone()).source(*dest.ip(), ip(169, 254, 1, 1));
    assert_eq!(
        check_route(DialTarget::Lan(dest), &t, &view),
        Ok(ip(169, 254, 1, 1))
    );
}

#[test]
fn a_vpn_subnet_equal_to_the_lan_is_accepted_which_is_a_documented_limit() {
    // N1: an adapter whose prefix equals the LAN's ties with it, so the check cannot tell the
    // tunnel from the LAN. Such a route is out of LAN scope (like NAT); the endpoint binding
    // of the handshake is the backstop.
    let t = vec![iface(192, 168, 1, 5, 24), iface(192, 168, 1, 99, 24)];
    let dest = sa(192, 168, 1, 20, 51000);
    let view = FakeNetView::new(t.clone()).source(*dest.ip(), ip(192, 168, 1, 99));
    assert_eq!(
        check_route(DialTarget::Lan(dest), &t, &view),
        Ok(ip(192, 168, 1, 99))
    );
}

#[test]
fn an_own_pc_target_must_use_loopback() {
    let t = lan_table();
    let dest = sa(127, 0, 0, 1, 51000);
    let ok = FakeNetView::new(t.clone()).source(*dest.ip(), ip(127, 0, 0, 1));
    assert_eq!(
        check_route(DialTarget::OwnPc(dest), &t, &ok),
        Ok(ip(127, 0, 0, 1))
    );
    let bad = FakeNetView::new(t.clone()).source(*dest.ip(), ip(192, 168, 1, 5));
    assert_eq!(
        check_route(DialTarget::OwnPc(dest), &t, &bad),
        Err(RouteError::LeavesLan)
    );
}

// ---- dial_with (connect seam) -----------------------------------------------------

/// A connector that counts calls and hands back a real loopback stream.
struct Seam {
    calls: Cell<u32>,
    last_timeout: Cell<Duration>,
    listener: TcpListener,
    /// The server side of the last connection, accepted before the client stream is returned.
    server: RefCell<Option<TcpStream>>,
    /// The local IP the connector reports; the real local address of the stream when `None`.
    reported: Cell<Option<Ipv4Addr>>,
    /// The address the last connect was asked for.
    last_addr: Cell<Option<SocketAddrV4>>,
}

impl Seam {
    fn new() -> Self {
        Self {
            calls: Cell::new(0),
            last_timeout: Cell::new(Duration::ZERO),
            listener: TcpListener::bind("127.0.0.1:0").unwrap(),
            server: RefCell::new(None),
            reported: Cell::new(None),
            last_addr: Cell::new(None),
        }
    }
    fn connect(&self, addr: SocketAddrV4, t: Duration) -> io::Result<(TcpStream, Ipv4Addr)> {
        self.calls.set(self.calls.get() + 1);
        self.last_timeout.set(t);
        self.last_addr.set(Some(addr));
        let client = TcpStream::connect(self.listener.local_addr().unwrap())?;
        // Accept now, so the test never depends on how an OS treats an RST that lands before
        // accept().
        *self.server.borrow_mut() = Some(self.listener.accept()?.0);
        let local = match client.local_addr()? {
            SocketAddr::V4(a) => *a.ip(),
            SocketAddr::V6(_) => Ipv4Addr::UNSPECIFIED,
        };
        Ok((client, self.reported.get().unwrap_or(local)))
    }
}

fn dial_fake(
    cand: SocketAddrV4,
    view: &FakeNetView,
    deadline: Instant,
    seam: &Seam,
) -> Result<(TcpStream, DialTarget), DialError> {
    dial_fake_named(cand, view, &NamedScope::default(), deadline, seam)
}

fn dial_fake_named(
    cand: SocketAddrV4,
    view: &FakeNetView,
    named: &NamedScope,
    deadline: Instant,
    seam: &Seam,
) -> Result<(TcpStream, DialTarget), DialError> {
    dial_with(cand, OWN_PORT, view, named, deadline, &|a, t| {
        seam.connect(a, t)
    })
}

#[test]
fn no_refusal_opens_a_tcp_connection() {
    let t = vec![
        iface(127, 0, 0, 1, 8),
        iface(192, 168, 1, 5, 24),
        iface(10, 8, 0, 5, 16),
        iface(10, 8, 1, 7, 24),
    ];
    let view = FakeNetView::new(t)
        .source(ip(10, 8, 1, 20), ip(10, 8, 0, 5))
        .source(ip(127, 0, 0, 1), ip(192, 168, 1, 5));
    let seam = Seam::new();
    type Case = (SocketAddrV4, fn(&DialError) -> bool);
    let cases: [Case; 6] = [
        (sa(224, 0, 0, 251, 1), |e| {
            matches!(e, DialError::Scope(ScopeRefusal::NotUnicast))
        }),
        (sa(8, 8, 8, 8, 1), |e| {
            matches!(e, DialError::Scope(ScopeRefusal::OutsideOwnSubnets))
        }),
        (sa(192, 168, 1, 5, OWN_PORT), |e| {
            matches!(e, DialError::Scope(ScopeRefusal::OwnListener))
        }),
        (sa(10, 8, 1, 20, 51000), |e| {
            matches!(e, DialError::Route(RouteError::LeavesLan))
        }),
        (sa(127, 0, 0, 1, 51000), |e| {
            matches!(e, DialError::Route(RouteError::LeavesLan))
        }),
        (sa(192, 168, 1, 77, 51000), |e| {
            matches!(e, DialError::Route(RouteError::LeavesLan))
        }),
    ];
    for (cand, is_expected) in cases {
        let err = dial_fake(cand, &view, far(), &seam).unwrap_err();
        assert!(is_expected(&err), "{cand}: {err:?}");
    }
    assert_eq!(seam.calls.get(), 0, "a refusal must not open TCP");
}

#[test]
fn an_unreadable_interface_table_refuses_without_connecting() {
    let view = FakeNetView::new(lan_table());
    view.unavailable.store(true, Ordering::SeqCst);
    let seam = Seam::new();
    let err = dial_fake(sa(192, 168, 1, 20, 51000), &view, far(), &seam).unwrap_err();
    assert!(matches!(
        err,
        DialError::Route(RouteError::InterfacesUnavailable)
    ));
    assert_eq!(seam.calls.get(), 0);
}

#[test]
fn a_passed_deadline_is_a_timeout_without_connecting() {
    let view = FakeNetView::new(lan_table()).source(ip(192, 168, 1, 20), ip(192, 168, 1, 5));
    let seam = Seam::new();
    let deadline = Instant::now() - Duration::from_millis(1);
    match dial_fake(sa(192, 168, 1, 20, 51000), &view, deadline, &seam).unwrap_err() {
        DialError::Io(e) => assert_eq!(e.kind(), io::ErrorKind::TimedOut),
        other => panic!("{other:?}"),
    }
    assert_eq!(seam.calls.get(), 0);
}

#[test]
fn the_connect_gets_the_remaining_time() {
    let view = FakeNetView::new(lan_table()).source(ip(192, 168, 1, 20), ip(192, 168, 1, 5));
    let seam = Seam::new();
    // The fake stream is loopback so the source check fails afterwards; only the timeout matters.
    let _ = dial_fake(
        sa(192, 168, 1, 20, 51000),
        &view,
        Instant::now() + Duration::from_secs(3),
        &seam,
    );
    assert_eq!(seam.calls.get(), 1);
    let t = seam.last_timeout.get();
    assert!(
        t > Duration::from_secs(2) && t <= Duration::from_secs(3),
        "{t:?}"
    );
}

#[test]
fn a_changed_source_after_connecting_resets_the_connection() {
    use std::io::Read;
    // The fake route says the source is 192.168.1.5, but the stream the seam returns is a
    // loopback one: local_addr() differs from the expected source.
    let view = FakeNetView::new(lan_table()).source(ip(192, 168, 1, 20), ip(192, 168, 1, 5));
    let seam = Seam::new();
    let err = dial_fake(sa(192, 168, 1, 20, 51000), &view, far(), &seam).unwrap_err();
    assert!(matches!(err, DialError::Route(RouteError::SourceChanged)));
    // SO_LINGER 0 turns the drop into an RST: the peer reads a reset, not a clean EOF.
    let mut peer = seam.server.borrow_mut().take().expect("seam accepted");
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let mut buf = [0u8; 1];
    let r = peer.read(&mut buf);
    match r {
        Err(e) => assert_eq!(e.kind(), io::ErrorKind::ConnectionReset, "{e:?}"),
        Ok(n) => panic!("expected a reset, read {n} bytes"),
    }
}

// ---- named peers over a /32 tunnel (#375) -----------------------------------------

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
fn a_named_ip_outside_the_own_subnets_resolves_to_named() {
    let t = tunnel_table();
    assert_eq!(
        resolve_dial(sa(100, 120, 19, 84, 51000), OWN_PORT, &t, &named_scope()),
        Ok(DialTarget::Named(sa(100, 120, 19, 84, 51000)))
    );
}

#[test]
fn an_ip_outside_the_scope_is_still_refused() {
    let t = tunnel_table();
    assert_eq!(
        resolve_dial(sa(100, 99, 0, 1, 51000), OWN_PORT, &t, &named_scope()),
        Err(ScopeRefusal::OutsideOwnSubnets)
    );
    // The same named IP with an empty scope is refused as it always was.
    assert_eq!(
        resolve_dial(
            sa(100, 120, 19, 84, 51000),
            OWN_PORT,
            &t,
            &NamedScope::default()
        ),
        Err(ScopeRefusal::OutsideOwnSubnets)
    );
}

#[test]
fn a_scope_entry_inside_an_own_subnet_stays_lan() {
    let t = tunnel_table();
    let scope = NamedScope::new([ip(192, 168, 1, 20)]);
    assert_eq!(
        resolve_dial(sa(192, 168, 1, 20, 51000), OWN_PORT, &t, &scope),
        Ok(DialTarget::Lan(sa(192, 168, 1, 20, 51000)))
    );
}

#[test]
fn a_scope_entry_that_is_not_unicast_is_still_refused() {
    let t = tunnel_table();
    let scope = NamedScope::new([ip(224, 0, 0, 251), ip(0, 1, 2, 3), ip(255, 255, 255, 255)]);
    for addr in [
        sa(224, 0, 0, 251, 5353),
        sa(0, 1, 2, 3, 1),
        sa(255, 255, 255, 255, 1),
    ] {
        assert_eq!(
            resolve_dial(addr, OWN_PORT, &t, &scope),
            Err(ScopeRefusal::NotUnicast),
            "{addr}"
        );
    }
}

#[test]
fn a_scope_entry_that_is_an_own_ip_keeps_the_own_pc_rules() {
    let t = tunnel_table();
    let scope = NamedScope::new([TUNNEL_SRC]);
    assert_eq!(
        resolve_dial(SocketAddrV4::new(TUNNEL_SRC, 51000), OWN_PORT, &t, &scope),
        Ok(DialTarget::OwnPc(sa(127, 0, 0, 1, 51000)))
    );
    assert_eq!(
        resolve_dial(
            SocketAddrV4::new(TUNNEL_SRC, OWN_PORT),
            OWN_PORT,
            &t,
            &scope
        ),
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
    // Carrier-grade NAT: the Wi-Fi's own address is in 100.64.0.0/10, and so is the peer.
    let mut cgnat = tunnel_table();
    cgnat.push(iface(100, 70, 0, 5, 10));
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

// ---- real dial / SystemNetView ----------------------------------------------------

#[test]
fn dial_lan_reaches_a_loopback_listener_with_the_system_view() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let SocketAddr::V4(addr) = listener.local_addr().unwrap() else {
        panic!("not v4")
    };
    let (stream, target) =
        dial_lan(addr, 0, &SystemNetView, &NamedScope::default(), far()).unwrap();
    assert_eq!(target, DialTarget::OwnPc(addr));
    let (accepted, _) = listener.accept().unwrap();
    assert_eq!(accepted.peer_addr().unwrap(), stream.local_addr().unwrap());
}

#[test]
fn dial_lan_never_dials_its_own_listener_port() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let SocketAddr::V4(addr) = listener.local_addr().unwrap() else {
        panic!("not v4")
    };
    let err = dial_lan(
        addr,
        addr.port(),
        &SystemNetView,
        &NamedScope::default(),
        far(),
    )
    .unwrap_err();
    assert!(matches!(err, DialError::Scope(ScopeRefusal::OwnListener)));
}

#[test]
fn the_system_view_reports_ipv4_interfaces_with_valid_prefixes() {
    let ifaces = SystemNetView.interfaces().unwrap();
    assert!(ifaces.iter().all(|i| i.prefix <= 32));
    let src = SystemNetView.source_for(sa(127, 0, 0, 1, 9)).unwrap();
    assert!(src.is_loopback());
}

#[test]
fn a_netmask_converts_to_a_prefix_and_a_non_contiguous_one_is_rejected() {
    assert_eq!(prefix_of(ip(255, 255, 255, 0)), Some(24));
    assert_eq!(prefix_of(ip(255, 255, 255, 255)), Some(32));
    assert_eq!(prefix_of(ip(0, 0, 0, 0)), Some(0));
    assert_eq!(prefix_of(ip(255, 0, 255, 0)), None);
}

// ---- the listener ports of this process (#357 M2) ---------------------------------

#[test]
fn another_projects_listener_port_of_the_process_is_refused_on_the_own_pc_only() {
    let t = lan_table();
    let (mine, theirs, same) = (53110, 53111, 53113);
    let _own = register_own_listener(mine, "alpha");
    let _other = register_own_listener(theirs, "beta");
    let _sibling = register_own_listener(same, "alpha");
    for addr in [sa(127, 0, 0, 1, theirs), sa(192, 168, 1, 5, theirs)] {
        assert_eq!(
            resolve_dial(addr, mine, &t, &NamedScope::default()),
            Err(ScopeRefusal::OwnListener),
            "{addr}"
        );
    }
    assert_eq!(
        resolve_dial(
            sa(192, 168, 1, 20, theirs),
            mine,
            &t,
            &NamedScope::default()
        ),
        Ok(DialTarget::Lan(sa(192, 168, 1, 20, theirs))),
        "another PC's port is its own business"
    );
    assert!(
        resolve_dial(
            sa(127, 0, 0, 1, theirs + 5),
            mine,
            &t,
            &NamedScope::default()
        )
        .is_ok()
    );
    assert!(
        resolve_dial(sa(127, 0, 0, 1, same), mine, &t, &NamedScope::default()).is_ok(),
        "a listener of the same project is a peer"
    );
    assert!(
        resolve_dial(sa(127, 0, 0, 1, theirs), 0, &t, &NamedScope::default()).is_ok(),
        "a caller with no host here has no project"
    );
}

#[test]
fn a_port_leaves_the_set_when_its_registration_drops_and_stays_while_one_is_left() {
    let t = lan_table();
    let _own = register_own_listener(53120, "alpha");
    let (a, b) = (
        register_own_listener(53122, "beta"),
        register_own_listener(53122, "beta"),
    );
    drop(a);
    assert_eq!(
        resolve_dial(sa(127, 0, 0, 1, 53122), 53120, &t, &NamedScope::default()),
        Err(ScopeRefusal::OwnListener)
    );
    drop(b);
    assert!(resolve_dial(sa(127, 0, 0, 1, 53122), 53120, &t, &NamedScope::default()).is_ok());
}

fn tag_of(project: &str) -> crate::lookup::Tag {
    crate::lookup::tag_bytes(&crate::crypto::project_tag(project)).expect("a project tag is 64 hex")
}

#[test]
fn a_handover_answers_with_the_newer_port_even_after_the_older_drops() {
    let p = "tag-handover-project";
    let old = register_own_listener(53201, p);
    let new = register_own_listener(53202, p);
    assert_eq!(listener_for_tag(&tag_of(p)), Some(53202));
    drop(old);
    assert_eq!(listener_for_tag(&tag_of(p)), Some(53202));
    drop(new);
    assert_eq!(listener_for_tag(&tag_of(p)), None);
}

#[test]
fn the_newest_registration_wins_even_when_the_older_is_registered_with_a_higher_port() {
    let p = "tag-order-project";
    let old = register_own_listener(53210, p);
    let new = register_own_listener(53205, p);
    assert_eq!(listener_for_tag(&tag_of(p)), Some(53205));
    drop((old, new));
}

#[test]
fn a_swap_remove_of_another_entry_keeps_the_newest_registration() {
    let p = "tag-swap-project";
    let first = register_own_listener(53220, "tag-swap-filler");
    let old = register_own_listener(53221, p);
    let new = register_own_listener(53222, p);
    // Dropping the first entry swap_removes it, moving the last entry into its slot.
    drop(first);
    assert_eq!(listener_for_tag(&tag_of(p)), Some(53222));
    drop((old, new));
}

#[test]
fn an_unknown_tag_has_no_listener() {
    let _own = register_own_listener(53230, "tag-known-project");
    assert_eq!(listener_for_tag(&tag_of("tag-never-registered")), None);
    assert_eq!(listener_for_tag(&[0u8; 32]), None);
}

#[test]
fn another_projects_tag_gives_that_projects_port_only() {
    let (a, b) = (
        register_own_listener(53240, "tag-proj-a"),
        register_own_listener(53241, "tag-proj-b"),
    );
    assert_eq!(listener_for_tag(&tag_of("tag-proj-a")), Some(53240));
    assert_eq!(listener_for_tag(&tag_of("tag-proj-b")), Some(53241));
    drop((a, b));
}

#[test]
fn own_listener_tags_lists_each_project_once_during_a_handover() {
    let p = "tag-list-project";
    let (old, new) = (
        register_own_listener(53250, p),
        register_own_listener(53251, p),
    );
    let other = register_own_listener(53252, "tag-list-other");
    let tags = own_listener_tags();
    assert_eq!(tags.iter().filter(|t| **t == tag_of(p)).count(), 1);
    assert_eq!(
        tags.iter()
            .filter(|t| **t == tag_of("tag-list-other"))
            .count(),
        1
    );
    drop((old, new, other));
}
