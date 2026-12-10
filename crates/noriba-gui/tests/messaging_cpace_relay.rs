//! Relays and the endpoint binding, end to end (#357, spec 5.2 / 5.4 / 5.7, section 4 items 3 / 5 / 9).
//!
//! The transcript of the handshake binds the initiator's and the responder's TCP endpoints, each as its own
//! socket sees them, so a byte-copying relay between two PCs makes the two views differ and the CPace fails
//! on both sides, with a bare try and with a ticket. Several `MessagingHost`s of one process (each with its own
//! guard, directory and an injected loopback-only `NetView`), a byte-copying TCP relay on 127.0.0.1 written
//! here, and, for the endpoint cases a host cannot reach (`dial_lan` maps every 127.x address to 127.0.0.1),
//! `initiate` / `respond` on raw sockets. Loopback only, ephemeral ports, every port held for the whole test.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddrV4, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use noriba_gui::messaging::admission::{Admission, AdmissionLimits};
use noriba_gui::messaging::guard::{ProjectGuard, SystemClock};
use noriba_gui::messaging::watch_targets::WatchTargets;
use noriba_gui::messaging::{Destination, MessagingHost, ProjectNet, SendEnv, send_to};
use noriba_gui::state::ids::TerminalId;
use noriba_messaging::cpace::CI_LAN;
use noriba_messaging::crypto::{MasterKey, project_tag};
use noriba_messaging::discovery::{DiscoveredPeer, DiscoveryService};
use noriba_messaging::handshake::{
    Endpoints, HandshakeError, HandshakeFailure, Kind, OfferPlan, Stage, initiate, respond,
};
use noriba_messaging::mirror::wire::{TerminalState, WireStatus};
use noriba_messaging::net::{NotSentReason, SendOutcome};
use noriba_messaging::peers::PeerEvent;
use noriba_messaging::protocol::{MessagePayload, WIRE_VERSION};
use noriba_messaging::route::{IfaceV4, NetView, SystemNetView};

const PROJECT: &str = "relay-test";
const PASSCODE: &str = "correct horse battery staple";
const SEND_TIMEOUT: Duration = Duration::from_secs(5);

fn loopback(port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)
}

fn key() -> MasterKey {
    MasterKey::derive(PROJECT, PASSCODE)
}

fn wait_until(what: &str, d: Duration, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + d;
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

/// The interface table of a PC that has only loopback and routes everything out of it: every dial of a test
/// peer on 127.0.0.1 passes the scope and the route check without reading the OS tables.
struct LoopbackNet;

impl NetView for LoopbackNet {
    fn interfaces(&self) -> io::Result<Vec<IfaceV4>> {
        Ok(vec![IfaceV4 {
            ip: Ipv4Addr::LOCALHOST,
            prefix: 8,
        }])
    }

    fn source_for(&self, _dest: SocketAddrV4) -> io::Result<Ipv4Addr> {
        Ok(Ipv4Addr::LOCALHOST)
    }
}

/// A host with a guard of its own (the default budgets, 5 guesses), the default admission limits widened for
/// the several connections of one IP every loopback peer makes, and the loopback-only interface table.
fn host() -> MessagingHost {
    let mut net = ProjectNet::for_tests(
        ProjectGuard::new(Arc::new(SystemClock)),
        AdmissionLimits {
            normal: 64,
            per_ip: 64,
            handshake: 64,
            threads: 128,
            ..AdmissionLimits::default()
        },
    );
    net.net = Arc::new(LoopbackNet);
    let wake: noriba_pty::WakeFn = Arc::new(|| {});
    MessagingHost::new_with_discovery(
        PROJECT,
        zeroize::Zeroizing::new(PASSCODE.to_string()),
        wake,
        DiscoveryService::disabled(),
        net.host_parts(),
    )
    .expect("messaging host")
}

/// The record of a listener on `port` as it would be browsed.
fn record(id: &str, role: &str, port: u16) -> DiscoveredPeer {
    DiscoveredPeer {
        instance_name: format!("{id}_{port}._noriba._tcp.local."),
        project_tag: project_tag(PROJECT),
        terminal_id: id.into(),
        role: role.into(),
        host: "another-host".into(),
        desc: None,
        port,
        addresses: vec!["127.0.0.1".parse().unwrap()],
    }
}

/// A receiver that has joined a terminal with `role` and published it. Answers the host and the terminal id.
fn receiver(role: &str) -> (MessagingHost, String) {
    let mut b = host();
    let tid = TerminalId::new();
    b.join(tid, role, None, true, false, true).expect("join");
    b.publish_terminals(
        vec![TerminalState {
            id: *tid.into_uuid().as_bytes(),
            name: "t".into(),
            role: role.into(),
            cols: 4,
            lines: 2,
            status: WireStatus::Idle,
            waiting: None,
            shares_screen: true,
        }],
        Vec::new(),
    );
    (b, tid.into_uuid().to_string())
}

/// A byte-copying TCP relay on 127.0.0.1: every connection to it is forwarded to `target` from a source port of
/// its own, in both directions, with a half-close passed on. It reads nothing of what it copies.
struct Relay {
    port: u16,
    accepted: Arc<AtomicUsize>,
    /// Copy directions that have ended (two per connection): a connection is closed on both sides of the relay
    /// once both of its directions have.
    ended: Arc<AtomicUsize>,
}

impl Relay {
    fn start(target: SocketAddrV4) -> Self {
        Self::start_from(target, None)
    }

    /// A relay whose connections to `target` leave from `source` (another IP of this PC), so the receiver sees a
    /// source IP that is not the initiator's, as it does with a relay on another PC.
    fn start_from(target: SocketAddrV4, source: Option<Ipv4Addr>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let accepted = Arc::new(AtomicUsize::new(0));
        let counter = accepted.clone();
        let ended = Arc::new(AtomicUsize::new(0));
        let ended_by_threads = ended.clone();
        thread::spawn(move || {
            while let Ok((from_a, _)) = listener.accept() {
                counter.fetch_add(1, Ordering::SeqCst);
                let Ok(to_b) = connect_from(target, source) else {
                    continue;
                };
                let (a_read, b_write) = (from_a.try_clone().unwrap(), to_b.try_clone().unwrap());
                let (e1, e2) = (ended_by_threads.clone(), ended_by_threads.clone());
                thread::spawn(move || {
                    copy(a_read, b_write);
                    e1.fetch_add(1, Ordering::SeqCst);
                });
                thread::spawn(move || {
                    copy(to_b, from_a);
                    e2.fetch_add(1, Ordering::SeqCst);
                });
            }
        });
        Self {
            port,
            accepted,
            ended,
        }
    }

    fn addr(&self) -> SocketAddrV4 {
        loopback(self.port)
    }

    fn connections(&self) -> usize {
        self.accepted.load(Ordering::SeqCst)
    }

    /// Connections that have ended in both directions.
    fn closed_connections(&self) -> usize {
        self.ended.load(Ordering::SeqCst) / 2
    }
}

fn connect_from(target: SocketAddrV4, source: Option<Ipv4Addr>) -> io::Result<TcpStream> {
    let socket = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None)?;
    if let Some(ip) = source {
        socket.bind(&SocketAddrV4::new(ip, 0).into())?;
    }
    socket.connect(&target.into())?;
    Ok(socket.into())
}

/// Another IP of this PC than 127.0.0.1: 127.0.0.2 on Windows, on macOS the host's own non-loopback IPv4.
/// `None` (the test logs and returns) when there is none: such a relay would share the initiator's IP, and
/// the receiver's per-IP backoff would then also hit the initiator's direct retry.
fn other_local_ip() -> Option<Ipv4Addr> {
    if cfg!(windows) {
        return Some(Ipv4Addr::new(127, 0, 0, 2));
    }
    let found = SystemNetView
        .interfaces()
        .ok()
        .and_then(|all| all.into_iter().map(|i| i.ip).find(|ip| !ip.is_loopback()));
    if found.is_none() {
        eprintln!(
            "no non-loopback IPv4 address on this host: a relay with an IP of its own is not run"
        );
    }
    found
}

/// A relay to `target` that leaves from its own IP, for the host-level tests.
fn relay_with_own_ip(target: SocketAddrV4) -> Option<Relay> {
    let ip = other_local_ip()?;
    // A probe of the outgoing connect against a listener of its own (never the receiver, whose per-IP backoff a
    // silent connection would touch): when this PC cannot connect from that IP, log and return instead of timing out.
    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = match probe.local_addr().unwrap() {
        std::net::SocketAddr::V4(v4) => v4,
        std::net::SocketAddr::V6(_) => unreachable!("an IPv4 listener"),
    };
    if let Err(e) = connect_from(to, Some(ip)) {
        eprintln!(
            "cannot connect from {ip} to 127.0.0.1 on this host ({e}): a relay with an IP of its own is not run"
        );
        return None;
    }
    Some(Relay::start_from(target, Some(ip)))
}

fn copy(mut from: TcpStream, mut to: TcpStream) {
    let mut buf = [0u8; 4096];
    loop {
        match from.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if to.write_all(&buf[..n]).is_err() {
                    break;
                }
            }
        }
    }
    let _ = to.shutdown(Shutdown::Write);
}

fn payload(content: &str, target_id: &str) -> MessagePayload {
    MessagePayload {
        v: WIRE_VERSION,
        sender_host: "a-host".into(),
        sender_term: None,
        sender_role: None,
        target_id: Some(target_id.into()),
        target_role: None,
        content: content.into(),
        no_enter: false,
    }
}

fn destination(b: &MessagingHost, addr: SocketAddrV4, id: &str) -> Destination {
    Destination {
        instance: b.instance(),
        terminal: *uuid::Uuid::parse_str(id).unwrap().as_bytes(),
        role: "worker".into(),
        host: "another-host".into(),
        addr,
        live: true,
        session: 0,
    }
}

/// `msg send` of `content` from `a` to `dest`, through the production send path of the host's own guard,
/// directory and registry (a fresh candidate table: nothing of the watcher's backoffs is shared).
fn send(a: &MessagingHost, dest: &Destination, content: &str) -> SendOutcome {
    let targets = Mutex::new(WatchTargets::new());
    let wake: noriba_pty::WakeFn = Arc::new(|| {});
    let key = key();
    let env = SendEnv {
        key: &key,
        instance: a.instance(),
        listener_port: a.listener_port(),
        guard: a.guard(),
        directory: a.directory(),
        targets: &targets,
        net: &LoopbackNet,
        registry: a.registry(),
        wake: &wake,
        after_handshake: None,
    };
    send_to(
        dest,
        &env,
        &payload(content, &uuid::Uuid::from_bytes(dest.terminal).to_string()),
        SEND_TIMEOUT,
    )
}

fn incoming(host: &MessagingHost, wait: Duration) -> Vec<String> {
    let end = Instant::now() + wait;
    loop {
        let got: Vec<String> = host
            .drain_incoming()
            .into_iter()
            .map(|m| m.content)
            .collect();
        if !got.is_empty() || Instant::now() >= end {
            return got;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// Everything a relayed handshake must have left no trace in, on one host: no ticket, no verified listener
/// address, no dial hint and no directory row at `relay`, and no reserve hint at all.
fn assert_no_trace_of(host: &MessagingHost, relay: SocketAddrV4, what: &str) {
    assert!(
        host.guard()
            .verified_listeners()
            .iter()
            .all(|(_, addr)| *addr != relay),
        "{what}: the relay's address became a verified listener"
    );
    assert!(
        host.guard()
            .dial_hints()
            .iter()
            .all(|(_, addr)| addr.port() != relay.port()),
        "{what}: the relay's address became a dial hint"
    );
    assert!(
        host.directory()
            .snapshot()
            .iter()
            .all(|row| row.addr.port() != relay.port()),
        "{what}: the relay's address became a directory row"
    );
}

/// A authenticates B directly (a mirror session through the peer table), so both hold tickets for each other.
/// Answers when A lists B's terminal.
fn authenticate_directly(a: &MessagingHost, b: &MessagingHost, id: &str) {
    a.peers()
        .apply(PeerEvent::Resolved(record(id, "worker", b.listener_port())));
    wait_until("A to list B", Duration::from_secs(15), || {
        a.directory()
            .snapshot()
            .iter()
            .any(|row| row.instance == b.instance() && row.live)
            && a.guard().has_tickets(&b.instance())
    });
}

// ---- relay between two hosts ----

/// B's receive budget as (available, held).
fn receive_counts(b: &MessagingHost) -> (u32, u32) {
    b.guard().budget_counts().1
}

/// Waits until B has counted the failed guess of a bare relayed connection: one spent and none held. That is
/// the positive proof that B's side of the connection ended in a failure.
fn wait_for_b_to_count_a_guess(b: &MessagingHost, before: (u32, u32)) {
    wait_until(
        "B to count the failed guess",
        Duration::from_secs(10),
        || receive_counts(b) == (before.0 - 1, 0),
    );
}

/// Whether A has stopped its attempts at `addr` (spec 5.7: a bare try that ends in `BadTag` pauses the address).
fn paused(a: &MessagingHost, addr: SocketAddrV4) -> bool {
    a.guard().status().paused.iter().any(|(p, _)| *p == addr)
}

#[test]
fn a_relay_between_a_and_b_fails_a_bare_connection_on_both_sides_and_leaves_no_trace() {
    let (b, id) = receiver("worker");
    let a = host();
    let Some(relay) = relay_with_own_ip(loopback(b.listener_port())) else {
        return;
    };
    let before_a = a.guard().budgets().0;
    // The mirror watcher of A finds B only at the relay's address (a record of the relay's port).
    a.peers()
        .apply(PeerEvent::Resolved(record(&id, "worker", relay.port)));
    // Positive signals first: the relay carried a connection and A counted the failed guess (the one bare try).
    wait_until(
        "the relay to carry a connection",
        Duration::from_secs(10),
        || relay.connections() >= 1,
    );
    wait_until(
        "A to count the failed guess",
        Duration::from_secs(10),
        || a.guard().budgets().0 < before_a,
    );
    wait_until(
        "B to count the failed handshake",
        Duration::from_secs(10),
        || b.guard().status().source_backoffs >= 1,
    );
    assert!(
        a.directory().snapshot().is_empty(),
        "A has no authenticated row"
    );
    assert!(
        b.directory().snapshot().is_empty(),
        "B has no authenticated row"
    );
    assert!(a.guard().ticket_ids().is_empty(), "A holds no ticket");
    assert!(b.guard().ticket_ids().is_empty(), "B holds no ticket");
    assert_no_trace_of(&a, relay.addr(), "A");
    assert_no_trace_of(&b, relay.addr(), "B");
    let relay_ip = other_local_ip().unwrap();
    assert!(
        !a.guard().is_reserve_hinted(relay_ip),
        "the relay's IP is no reserve hint of A"
    );
    assert!(
        !b.guard().is_reserve_hinted(relay_ip),
        "the relay's IP is no reserve hint of B"
    );
    assert_eq!(a.guard().status().reserve_hints, 0, "A has no reserve hint");
    assert_eq!(b.guard().status().reserve_hints, 0, "B has no reserve hint");
}

#[test]
fn a_bare_send_through_a_relay_is_not_sent_and_b_receives_nothing() {
    let (b, id) = receiver("worker");
    let a = host();
    let Some(relay) = relay_with_own_ip(loopback(b.listener_port())) else {
        return;
    };
    let b_before = receive_counts(&b);
    let outcome = send(&a, &destination(&b, relay.addr(), &id), "through the relay");
    assert_eq!(
        outcome,
        SendOutcome::NotSent(NotSentReason::Handshake(HandshakeError::BadTag))
    );
    assert!(relay.connections() >= 1);
    // The positive signal on B first, then the absences.
    wait_for_b_to_count_a_guess(&b, b_before);
    assert!(
        paused(&a, relay.addr()),
        "a bare BadTag stops the attempts at the relay's address"
    );
    assert!(
        !paused(&a, loopback(b.listener_port())),
        "B's real address is not paused"
    );
    assert!(
        incoming(&b, Duration::from_millis(500)).is_empty(),
        "B was given no message"
    );
    assert_no_trace_of(&a, relay.addr(), "A");
    assert_no_trace_of(&b, relay.addr(), "B");
}

#[test]
fn a_relay_fails_a_ticketed_connection_and_a_still_reaches_b_directly_afterwards() {
    let (b, id) = receiver("worker");
    let a = host();
    authenticate_directly(&a, &b, &id);
    let real = loopback(b.listener_port());
    let tickets_before = a.guard().ticket_ids();
    assert!(!tickets_before.is_empty(), "A holds a ticket of B");

    // The ticketed offer meets the relay: a ticket carries no secret that reaches the wire, and the proof
    // over the transcript differs on the two sides.
    let Some(relay) = relay_with_own_ip(real) else {
        return;
    };
    let budget_before = a.guard().budgets().0;
    let b_before = b.guard().budget_counts();
    let outcome = send(&a, &destination(&b, relay.addr(), &id), "ticketed, relayed");
    assert!(
        matches!(outcome, SendOutcome::NotSent(NotSentReason::Handshake(_))),
        "{outcome:?}"
    );
    assert!(relay.connections() >= 1, "the relay carried the attempt");
    // A ticketed connection touches no budget, so the positive signal that B's side ended is the relay's: the
    // connection is closed in both directions.
    wait_until(
        "the relayed connection to close",
        Duration::from_secs(10),
        || relay.closed_connections() >= 1,
    );
    assert_eq!(
        b.guard().budget_counts(),
        b_before,
        "a ticketed connection stays outside B's receive budget"
    );
    assert!(
        a.guard().status().address_backoffs >= 1,
        "a ticketed failure is a wait (an address backoff)"
    );
    assert!(
        !paused(&a, relay.addr()),
        "a ticketed failure stops no attempts at the address"
    );
    assert!(
        incoming(&b, Duration::from_millis(500)).is_empty(),
        "B was given no message"
    );
    assert_eq!(
        a.guard().budgets().0,
        budget_before,
        "a ticketed failure spends no send budget"
    );
    assert_no_trace_of(&a, relay.addr(), "A");
    assert_no_trace_of(&b, relay.addr(), "B");
    let relay_ip = other_local_ip().unwrap();
    assert!(
        !a.guard().is_reserve_hinted(relay_ip),
        "the relay's IP is no reserve hint of A"
    );
    assert!(
        !b.guard().is_reserve_hinted(relay_ip),
        "the relay's IP is no reserve hint of B"
    );
    assert!(
        b.guard().is_reserve_hinted(Ipv4Addr::LOCALHOST),
        "B's hint of the direct session is still there"
    );

    // Directly again: B's real address, the same ticket table.
    let outcome = send(&a, &destination(&b, real, &id), "direct afterwards");
    assert_eq!(outcome, SendOutcome::Written);
    assert_eq!(
        incoming(&b, Duration::from_secs(3)),
        vec!["direct afterwards".to_string()]
    );
    assert!(
        a.guard()
            .verified_listeners()
            .iter()
            .any(|(peer, addr)| *peer == b.instance() && *addr == real),
        "B's real listener is the verified address"
    );
}

#[test]
fn a_bare_attempt_through_a_relay_does_not_stop_a_direct_bare_send_afterwards() {
    let (b, id) = receiver("worker");
    let a = host();
    let Some(relay) = relay_with_own_ip(loopback(b.listener_port())) else {
        return;
    };
    let b_before = receive_counts(&b);
    let outcome = send(&a, &destination(&b, relay.addr(), &id), "relayed");
    assert!(matches!(
        outcome,
        SendOutcome::NotSent(NotSentReason::Handshake(HandshakeError::BadTag))
    ));
    wait_for_b_to_count_a_guess(&b, b_before);
    assert!(paused(&a, relay.addr()), "the relay's address is paused");
    let outcome = send(
        &a,
        &destination(&b, loopback(b.listener_port()), &id),
        "direct",
    );
    assert_eq!(
        outcome,
        SendOutcome::Written,
        "the real address was never paused"
    );
    assert_eq!(
        incoming(&b, Duration::from_secs(3)),
        vec!["direct".to_string()]
    );
}

// ---- the binding, at the handshake level ----

/// What a raw responder saw: the end of each connection it answered.
type Seen = mpsc::Receiver<Result<(), HandshakeFailure>>;

/// A responder on `bind` that answers each connection with `respond` and reports its end; the listener is
/// held by the serving thread for the life of the test process.
fn raw_responder(bind: &str, instance: [u8; 16]) -> (u16, Seen) {
    let listener = TcpListener::bind(bind).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    let guard = ProjectGuard::with_budget_cap(Arc::new(SystemClock), 64);
    guard.set_own_instance(instance);
    let key = key();
    thread::spawn(move || {
        while let Ok((mut s, _)) = listener.accept() {
            // One thread per connection: a silent connection (a socket the test only reads endpoints from)
            // must not hold up the next one.
            let (tx, guard, key) = (tx.clone(), guard.clone(), key.clone());
            thread::spawn(move || {
                let ends = Endpoints::of_responder(&s).unwrap();
                let admission = Admission::new(AdmissionLimits {
                    per_ip: 64,
                    normal: 64,
                    handshake: 64,
                    threads: 128,
                    ..AdmissionLimits::default()
                });
                let ip = match s.peer_addr().unwrap() {
                    std::net::SocketAddr::V4(v4) => *v4.ip(),
                    std::net::SocketAddr::V6(_) => unreachable!("an IPv4 listener"),
                };
                let Some(mut gate) = admission.admit(ip, &guard) else {
                    return;
                };
                let end = respond(
                    &mut s,
                    ends,
                    &key,
                    CI_LAN,
                    &[Kind::Message],
                    instance,
                    &guard,
                    &mut gate,
                )
                .map(|_| ());
                let _ = tx.send(end);
            });
        }
    });
    (port, rx)
}

/// The initiator of one bare connection over `stream`, the endpoints taken from `ends_from` (the socket the
/// handshake runs on, or another one).
fn raw_initiate(
    stream: &mut TcpStream,
    ends: Endpoints,
    guard: &ProjectGuard,
    expect: [u8; 16],
) -> Result<(), HandshakeFailure> {
    let lease = guard.try_send_lease().expect("a send lease");
    initiate(
        stream,
        ends,
        &key(),
        CI_LAN,
        Kind::Message,
        [0xAA; 16],
        Some(expect),
        OfferPlan::Bare(lease),
        guard,
    )
    .map(|_| ())
}

fn a_guard() -> ProjectGuard {
    let guard = ProjectGuard::with_budget_cap(Arc::new(SystemClock), 64);
    guard.set_own_instance([0xAA; 16]);
    guard
}

#[test]
fn a_relay_that_keeps_bs_address_towards_a_but_not_as_source_port_towards_b_fails_on_both_sides() {
    let instance = [0xBB; 16];
    let (b_port, seen) = raw_responder("127.0.0.1:0", instance);
    let b_addr = loopback(b_port);
    let relay = Relay::start(b_addr);
    let guard = a_guard();

    // A's view of the endpoints is (its source port, B's address). The socket it reads that from is a
    // direct connection to B (held open for the whole test, so its source port stays A's), while the
    // handshake itself runs over the relay: B sees the relay's source port instead of A's, and the
    // responder's address is the same on both sides, so only the initiator's port tells the two apart.
    let direct = TcpStream::connect(b_addr).unwrap();
    let a_view = Endpoints::of_initiator(&direct).unwrap();
    let mut via_relay = TcpStream::connect(relay.addr()).unwrap();
    assert_ne!(
        direct.local_addr().unwrap().port(),
        via_relay.local_addr().unwrap().port()
    );
    let a_end = raw_initiate(&mut via_relay, a_view, &guard, instance);
    assert_eq!(
        a_end.expect_err("A's side fails").error,
        HandshakeError::BadTag
    );
    // A failed on B's tag and never sent its own, so B ends when the relayed connection closes: it started
    // msg2 and got no valid Ta, which is the failure (and the counted guess) of a relayed connection.
    drop(via_relay);
    let b_end = seen.recv_timeout(Duration::from_secs(10)).expect("B's end");
    let b_failure = b_end.expect_err("B's side fails");
    assert_eq!(b_failure.stage, Stage::AfterMsg1);
    assert!(!b_failure.tags_verified, "B never verified a tag of A");
    drop(direct);
}

#[test]
fn the_same_handshake_without_a_relay_passes_when_the_views_agree() {
    // The control of the case above: the endpoints read from the very socket the handshake runs on.
    let instance = [0xBB; 16];
    let (b_port, seen) = raw_responder("127.0.0.1:0", instance);
    let guard = a_guard();
    let mut s = TcpStream::connect(loopback(b_port)).unwrap();
    let ends = Endpoints::of_initiator(&s).unwrap();
    raw_initiate(&mut s, ends, &guard, instance).expect("A passes");
    seen.recv_timeout(Duration::from_secs(10))
        .expect("B's end")
        .expect("B passes");
}

#[test]
fn a_same_pc_process_over_loopback_passes_through_the_host_path() {
    let (b, id) = receiver("worker");
    let a = host();
    let real = loopback(b.listener_port());
    let outcome = send(&a, &destination(&b, real, &id), "same pc");
    assert_eq!(outcome, SendOutcome::Written);
    assert_eq!(
        incoming(&b, Duration::from_secs(3)),
        vec!["same pc".to_string()]
    );
}

#[test]
fn a_responder_with_several_ips_passes_when_dialled_on_the_one_the_initiator_used() {
    // The listener is bound to every address; the endpoints of both sides come from the accepted socket, so
    // the IP the initiator dialled is the one the responder reports. `dial_lan` maps every 127.x to
    // 127.0.0.1, hence the raw sockets here.
    let ip = if cfg!(windows) {
        Ipv4Addr::new(127, 0, 0, 2)
    } else {
        // macOS: another address of this PC, when it has one besides loopback.
        match SystemNetView
            .interfaces()
            .ok()
            .and_then(|all| all.into_iter().map(|i| i.ip).find(|ip| !ip.is_loopback()))
        {
            Some(ip) => ip,
            None => {
                eprintln!(
                    "no non-loopback IPv4 address on this host: the multi-IP case is not run"
                );
                return;
            }
        }
    };
    let instance = [0xBB; 16];
    let (b_port, seen) = raw_responder("0.0.0.0:0", instance);
    let guard = a_guard();
    let mut s = TcpStream::connect(SocketAddrV4::new(ip, b_port)).unwrap();
    assert_eq!(s.peer_addr().unwrap().ip(), std::net::IpAddr::V4(ip));
    let ends = Endpoints::of_initiator(&s).unwrap();
    raw_initiate(&mut s, ends, &guard, instance).expect("A passes");
    seen.recv_timeout(Duration::from_secs(10))
        .expect("B's end")
        .expect("B passes");
}
