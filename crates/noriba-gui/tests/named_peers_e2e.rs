//! Named peers end to end without mDNS (#375, spec 5.3 / 5.4 / 5.5): two `MessagingHost`s of one process find
//! each other only through the named-peer service, over an in-memory datagram network (the lookup) and a connector
//! that maps the peer's `100.x` tunnel address to a loopback listener (the dial). Hermetic: no mDNS, no real UDP
//! port, no `100.x` connect, no user data. Every wait has a deadline.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use noriba_gui::app::{PeerLink, gather_peer_links, needs_attention};
use noriba_gui::messaging::guard::MismatchNotice;
use noriba_gui::messaging::named::test_net::{FakeBind, FakeResolver, Net};
use noriba_gui::messaging::named::{
    Intervals, LookupNameState, NamedConfig, NamedHub, NamedPeers, NamedSeams, PortState, TagLookup,
};
use noriba_gui::messaging::status_view::diagnostic_lines;
use noriba_gui::messaging::{MessagingHost, ProjectNet};
use noriba_gui::state::ids::TerminalId;
use noriba_messaging::crypto::project_tag;
use noriba_messaging::discovery::DiscoveryService;
use noriba_messaging::lookup::{Tag, tag_bytes};
use noriba_messaging::mirror::wire::{TerminalState, WireStatus};
use noriba_messaging::route::{Connector, IfaceV4, NetView};

const PROJECT: &str = "named-e2e";
const PASSCODE: &str = "correct horse battery staple";
const LOOKUP_PORT: u16 = 41100;
const DEADLINE: Duration = Duration::from_secs(10);
const A_IP: Ipv4Addr = Ipv4Addr::new(100, 68, 250, 16);
const B_IP: Ipv4Addr = Ipv4Addr::new(100, 120, 19, 84);

fn tag() -> Tag {
    tag_bytes(&project_tag(PROJECT)).expect("a project tag")
}

fn wait_until(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + DEADLINE;
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

/// Asserts that `f` keeps holding for `ms` milliseconds.
fn holds_for(ms: u64, what: &str, mut f: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < until {
        assert!(f(), "did not hold: {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn fast() -> Intervals {
    Intervals {
        resolve_tick: Duration::from_millis(20),
        re_resolve: Duration::from_millis(150),
        bind_backoff: [Duration::from_millis(20); 4],
        recv_timeout: Duration::from_millis(10),
        idle_turn: Duration::from_millis(20),
        target_refresh: Duration::from_millis(50),
    }
}

/// The interface table of a PC with one address and a prefix that can change; the route to a loopback address
/// does not exist, so no dial can look like an `OwnPc` one.
struct View {
    own: Ipv4Addr,
    prefix: AtomicU8,
}

impl View {
    fn new(own: Ipv4Addr) -> Arc<Self> {
        Arc::new(Self {
            own,
            prefix: AtomicU8::new(32),
        })
    }
}

impl NetView for View {
    fn interfaces(&self) -> io::Result<Vec<IfaceV4>> {
        Ok(vec![IfaceV4 {
            ip: self.own,
            prefix: self.prefix.load(Ordering::SeqCst),
        }])
    }

    fn source_for(&self, dest: SocketAddrV4) -> io::Result<Ipv4Addr> {
        if dest.ip().is_loopback() {
            return Err(io::Error::from(io::ErrorKind::NetworkUnreachable));
        }
        Ok(self.own)
    }
}

/// A connect step that maps `peer:p` to `127.0.0.1:p`, reports `own` as the local address and counts its dials.
fn connector(own: Ipv4Addr, peer: Ipv4Addr, dials: &Arc<AtomicUsize>) -> Arc<Connector> {
    let dials = dials.clone();
    Arc::new(move |dest: SocketAddrV4, timeout: Duration| {
        assert_eq!(*dest.ip(), peer, "only the named peer is ever connected");
        dials.fetch_add(1, Ordering::SeqCst);
        let real = SocketAddr::from((Ipv4Addr::LOCALHOST, dest.port()));
        Ok((TcpStream::connect_timeout(&real, timeout)?, own))
    })
}

/// One PC of a test: a host, its named-peer service and the hub between them.
struct Pc {
    host: MessagingHost,
    hub: Arc<NamedHub>,
    peers: NamedPeers,
    view: Arc<View>,
    dials: Arc<AtomicUsize>,
    /// The project state the app's project layer reads.
    project: ProjectNet,
}

struct PcSpec<'a> {
    own: Ipv4Addr,
    peer_ip: Ipv4Addr,
    /// The names this PC lists, and what the resolver answers for them.
    names: &'a [(&'a str, Ipv4Addr)],
    passcode: &'a str,
    /// The project name this PC runs.
    project: &'a str,
    /// Whether the lookup asks for the project's tag (a PC with no project passcode asks for none).
    asks_tags: bool,
    /// The interface table of the lookup service; `None` gives it the host's own table.
    lookup_view: Option<Arc<View>>,
}

fn config(names: &[(&str, Ipv4Addr)]) -> NamedConfig {
    NamedConfig {
        peers: names.iter().map(|(n, _)| (*n).to_owned()).collect(),
        lookup_port: LOOKUP_PORT,
    }
}

fn pc(net: &Arc<Net>, spec: PcSpec<'_>) -> Pc {
    let hub = NamedHub::disabled();
    let view = View::new(spec.own);
    let dials = Arc::new(AtomicUsize::new(0));
    let mut project = ProjectNet::new().with_named(hub.clone());
    project.net = view.clone();
    project.connector = Some(connector(spec.own, spec.peer_ip, &dials));
    let wake: noriba_pty::WakeFn = Arc::new(|| {});
    let host = MessagingHost::new_with_discovery(
        spec.project,
        zeroize::Zeroizing::new(spec.passcode.to_string()),
        wake,
        DiscoveryService::disabled(),
        project.host_parts(),
    )
    .expect("messaging host");
    let resolver = FakeResolver::with(spec.names);
    let lookup_view: Arc<dyn NetView> = match spec.lookup_view {
        Some(v) => v,
        None => view.clone(),
    };
    let listener = host.listener_port();
    let own = tag_bytes(&project_tag(spec.project)).expect("a project tag");
    let asks_tags = spec.asks_tags;
    // `OWN_LISTENERS` is process-wide: a second host of the same project name would hand both services the
    // newest registration, so each service gets its own listener port injected.
    let seams = NamedSeams {
        resolver: resolver.clone(),
        net: lookup_view,
        bind: Arc::new(FakeBind::new(net, spec.own, 0)),
        own_tags: Arc::new(move || if asks_tags { vec![own] } else { Vec::new() }),
        port_of: Arc::new(move |t| (*t == own).then_some(listener)),
    };
    let peers = NamedPeers::start_with_intervals(hub.clone(), config(spec.names), seams, fast());
    Pc {
        host,
        hub,
        peers,
        view,
        dials,
        project,
    }
}

/// `host` joins a terminal and publishes it, so a peer that mirrors it gets a `Usable` row.
fn join(host: &mut MessagingHost) {
    let tid = TerminalId::new();
    host.join(tid, "worker", None, true, false, true)
        .expect("join");
    host.publish_terminals(
        vec![TerminalState {
            id: *tid.into_uuid().as_bytes(),
            name: "t".into(),
            role: "worker".into(),
            cols: 4,
            lines: 2,
            status: WireStatus::Idle,
            waiting: None,
            shares_screen: true,
        }],
        Vec::new(),
    );
}

fn lookup_state(p: &Pc) -> Option<LookupNameState> {
    p.hub.states().0.first().map(|n| n.lookup.clone())
}

/// What the lookup found for the project's tag on the first name.
fn tag_state(p: &Pc) -> Option<TagLookup> {
    p.hub
        .states()
        .0
        .first()
        .and_then(|n| n.tags.iter().find(|(t, _)| *t == tag()).map(|(_, l)| *l))
}

/// Whether `a`'s directory has a `Usable` row for `b`'s instance.
fn usable_row(a: &MessagingHost, b: &MessagingHost) -> bool {
    let instance = b.instance();
    a.directory()
        .snapshot()
        .iter()
        .any(|r| r.live && r.instance == instance)
}

/// A pair where each side names the other; B has a terminal to mirror.
fn pair(
    net: &Arc<Net>,
    b_passcode: &str,
    b_names_a: bool,
    a_lookup: Option<Arc<View>>,
) -> (Pc, Pc) {
    let b_names: &[(&str, Ipv4Addr)] = if b_names_a {
        &[("a.example", A_IP)]
    } else {
        // B names somebody else, so its socket is bound but A is outside its scope.
        &[("c.example", Ipv4Addr::new(100, 77, 0, 1))]
    };
    let mut b = pc(
        net,
        PcSpec {
            own: B_IP,
            peer_ip: A_IP,
            names: b_names,
            passcode: b_passcode,
            project: PROJECT,
            asks_tags: true,
            lookup_view: None,
        },
    );
    join(&mut b.host);
    let a = pc(
        net,
        PcSpec {
            own: A_IP,
            peer_ip: B_IP,
            names: &[("b.example", B_IP)],
            passcode: PASSCODE,
            project: PROJECT,
            asks_tags: true,
            lookup_view: a_lookup,
        },
    );
    (a, b)
}

#[test]
fn two_pcs_that_name_each_other_mirror_without_mdns() {
    let net = Net::new();
    let (a, b) = pair(&net, PASSCODE, true, None);
    wait_until("a Usable row for B in A's directory", || {
        usable_row(&a.host, &b.host)
    });
    assert_eq!(
        a.hub.proved().get("b.example").cloned(),
        Some(std::iter::once(b.host.instance()).collect()),
        "the handshake proved B's instance under the name that answered"
    );
    let b_addr = SocketAddrV4::new(B_IP, b.host.listener_port());
    assert_eq!(
        a.hub.answers_for(&tag()).1,
        vec![(b_addr, "b.example".to_owned())]
    );
    assert!(
        a.dials.load(Ordering::SeqCst) >= 1,
        "the row came from a dial to the named address"
    );
    assert_eq!(a.hub.states().1, PortState::Listening);
    let row = a
        .host
        .directory()
        .snapshot()
        .into_iter()
        .find(|r| r.instance == b.host.instance())
        .expect("B's row");
    assert_eq!(row.addr, b_addr, "the row's address is the named one");
}

#[test]
fn a_wrong_passcode_is_answered_but_never_becomes_a_row() {
    let net = Net::new();
    let (a, b) = pair(&net, "another passcode entirely", true, None);
    let b_addr = SocketAddrV4::new(B_IP, b.host.listener_port());
    wait_until("A answered by B and its guess recorded", || {
        tag_state(&a) == Some(TagLookup::Answered)
            && a.host
                .guard()
                .status()
                .paused
                .iter()
                .any(|(p, _)| *p == b_addr)
    });
    let dials = a.dials.load(Ordering::SeqCst);
    // The notice is taken only after the window, so its count covers the whole window (taking it first would hold
    // `has_notice` false for 30 minutes and hide a second guess). The window stays well under B's own 2 s re-ask
    // (the real back-off step, not covered by `Intervals`), so B's responder-side end cannot land in it.
    holds_for(700, "no row and no further dial", || {
        a.host.directory().snapshot().is_empty() && a.dials.load(Ordering::SeqCst) == dials
    });
    assert_eq!(
        a.host.guard().take_notice(),
        Some(MismatchNotice::Verified { ip: B_IP, count: 1 }),
        "exactly one bare BadTag, as the initiator, at B's named address"
    );
    assert!(
        net.tag_queries_to(B_IP) >= 1,
        "the named dial asked B with a tag"
    );
    assert_eq!(tag_state(&a), Some(TagLookup::Answered));
    assert_eq!(lookup_state(&a), Some(LookupNameState::Reachable));
    assert!(a.hub.proved().is_empty());
}

#[test]
fn a_peer_that_does_not_name_us_stays_silent_and_is_never_dialled() {
    let net = Net::new();
    let (a, b) = pair(&net, PASSCODE, false, None);
    // A second ask at once instead of waiting out the 2 s back-off.
    wait_until("A bound", || a.hub.states().1 == PortState::Listening);
    a.peers.reconfigure(config(&[("b.example", B_IP)]));
    wait_until("NoAnswer", || {
        lookup_state(&a) == Some(LookupNameState::NoAnswer)
    });
    assert!(a.hub.answers_for(&tag()).1.is_empty());
    assert!(b.hub.answers_for(&tag()).1.is_empty());
    assert_eq!(a.dials.load(Ordering::SeqCst), 0, "nothing to dial");
    assert!(a.host.directory().snapshot().is_empty());
}

#[test]
fn a_view_that_leaves_the_tunnel_refuses_the_redial_and_says_so() {
    let net = Net::new();
    // The lookup keeps its own /32 table, so the answers stay while the host's table changes.
    let lookup_view = View::new(A_IP);
    let (a, b) = pair(&net, PASSCODE, true, Some(lookup_view));
    wait_until("a Usable row for B", || usable_row(&a.host, &b.host));
    let b_addr = SocketAddrV4::new(B_IP, b.host.listener_port());
    // A's host now sees a source that is no /32 tunnel, and the session goes away.
    a.view.prefix.store(24, Ordering::SeqCst);
    let before = a.dials.load(Ordering::SeqCst);
    drop(b.host);
    let line = format!("Route-Refused: {b_addr} (route leaves the tunnel)");
    wait_until("the refusal in msg status", || {
        diagnostic_lines(&a.host.guard().status(), 0).contains(&line)
    });
    holds_for(500, "no new dial after the refusal", || {
        a.dials.load(Ordering::SeqCst) == before
    });
}

/// The project's "Other PCs" rows of `p`, built as the app builds them for the sidebar and the project's panel.
fn rows_of(p: &Pc, project: &str) -> Vec<noriba_gui::app::PeerLinkRow> {
    gather_peer_links(&p.project, &p.hub, project)
}

fn state_of(p: &Pc, project: &str, label: &str) -> Option<PeerLink> {
    rows_of(p, project)
        .into_iter()
        .find(|r| r.label == label)
        .map(|r| r.state)
}

#[test]
fn different_passcodes_show_a_mismatch_on_both_sides_and_mark_the_project() {
    let net = Net::new();
    let (a, b) = pair(&net, "another passcode entirely", true, None);
    wait_until("PasscodeMismatch for the other PC on each side", || {
        state_of(&a, PROJECT, "b.example") == Some(PeerLink::PasscodeMismatch)
            && state_of(&b, PROJECT, "a.example") == Some(PeerLink::PasscodeMismatch)
    });
    assert!(
        needs_attention(&rows_of(&a, PROJECT)),
        "A's project is marked"
    );
    assert!(
        needs_attention(&rows_of(&b, PROJECT)),
        "B's project is marked"
    );
    assert!(a.host.directory().snapshot().is_empty());
    assert!(b.host.directory().snapshot().is_empty());
}

#[test]
fn a_project_the_other_pc_lacks_is_not_there_and_does_not_mark_the_project() {
    let net = Net::new();
    let b = pc(
        &net,
        PcSpec {
            own: B_IP,
            peer_ip: A_IP,
            names: &[("a.example", A_IP)],
            passcode: PASSCODE,
            project: "another-project-b-runs",
            asks_tags: true,
            lookup_view: None,
        },
    );
    let a = pc(
        &net,
        PcSpec {
            own: A_IP,
            peer_ip: B_IP,
            names: &[("b.example", B_IP)],
            passcode: PASSCODE,
            project: PROJECT,
            asks_tags: true,
            lookup_view: None,
        },
    );
    // The probe is answered while the project's tag never is.
    wait_until("NotThere", || {
        state_of(&a, PROJECT, "b.example") == Some(PeerLink::NotThere)
    });
    assert_eq!(lookup_state(&a), Some(LookupNameState::Reachable));
    assert_eq!(tag_state(&a), Some(TagLookup::NotThere));
    assert!(
        net.tag_queries_to(B_IP) >= 1,
        "NotThere came after the tag was actually asked"
    );
    holds_for(300, "NotThere stays and the project is not marked", || {
        state_of(&a, PROJECT, "b.example") == Some(PeerLink::NotThere)
            && !needs_attention(&rows_of(&a, PROJECT))
    });
    assert_eq!(a.dials.load(Ordering::SeqCst), 0, "nothing to dial");
    drop(b);
}

#[test]
fn a_pc_with_no_project_passcode_is_still_reachable_and_asks_no_tag() {
    let net = Net::new();
    let b = pc(
        &net,
        PcSpec {
            own: B_IP,
            peer_ip: A_IP,
            names: &[("a.example", A_IP)],
            passcode: PASSCODE,
            project: PROJECT,
            asks_tags: true,
            lookup_view: None,
        },
    );
    // A runs no project of its own that the lookup could ask about.
    let a = pc(
        &net,
        PcSpec {
            own: A_IP,
            peer_ip: B_IP,
            names: &[("b.example", B_IP)],
            passcode: PASSCODE,
            project: PROJECT,
            asks_tags: false,
            lookup_view: None,
        },
    );
    wait_until("A's Network row for B is Reachable", || {
        lookup_state(&a) == Some(LookupNameState::Reachable)
    });
    holds_for(300, "Reachable stays and no tag is ever asked", || {
        lookup_state(&a) == Some(LookupNameState::Reachable)
            && net.tag_queries_to(B_IP) == 0
            && a.hub.states().0.iter().all(|n| n.tags.is_empty())
    });
    assert!(
        net.probes_to(B_IP) >= 1,
        "the probe is what made it Reachable"
    );
    assert_eq!(net.tag_queries_to(B_IP), 0, "nothing asked with a tag");
    assert!(a.hub.answers_for(&tag()).1.is_empty());
    assert_eq!(a.dials.load(Ordering::SeqCst), 0, "nothing to dial");
    drop(b);
}
