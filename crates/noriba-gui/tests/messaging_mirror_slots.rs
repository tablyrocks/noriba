//! Mirror publisher slots (#357, Task 22): a slot per authenticated instance, reserved before the `Hello` is
//! read, committed with the first roster, the ticket / dial hint / mirror-alive recorded at the commit, and the
//! order of the farewell and the cutover. Loopback only, ephemeral ports.

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use noriba_gui::messaging::admission::AdmissionLimits;
use noriba_gui::messaging::guard::{ProjectGuard, SystemClock};
use noriba_gui::messaging::host_cleanup::{CleanupEvent, CleanupSeams, set_cleanup_seams};
use noriba_gui::messaging::mirror_test_client::TestMirrorClient;
use noriba_gui::messaging::{HostParts, MessagingHost, ProjectNet};
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::discovery::DiscoveryService;
use noriba_messaging::mirror::{MirrorFrame, TerminalState, WireStatus};
use noriba_pty::WakeFn;

const PROJECT: &str = "slots-test";
const PASSCODE: &str = "correct horse battery staple";

/// Derived once per process: Argon2id costs far more than the connections that use it, and a deadline in a test
/// must not run down while a key is made.
fn key() -> MasterKey {
    static KEY: std::sync::OnceLock<MasterKey> = std::sync::OnceLock::new();
    KEY.get_or_init(|| MasterKey::derive(PROJECT, PASSCODE))
        .clone()
}

fn host_on(parts: HostParts) -> MessagingHost {
    let count = Arc::new(AtomicUsize::new(0));
    let wake: WakeFn = Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    });
    MessagingHost::new_with_discovery(
        PROJECT,
        zeroize::Zeroizing::new(PASSCODE.to_string()),
        wake,
        DiscoveryService::disabled(),
        parts,
    )
    .expect("messaging host")
}

/// Several bare sessions at once from one IP: more budget and room than a project starts with.
fn host() -> MessagingHost {
    host_on(HostParts::many_sessions())
}

/// A project state that lets many bare sessions of one IP in (as `HostParts::many_sessions`), but whose guard the
/// test can read.
fn slots_net() -> ProjectNet {
    ProjectNet::for_tests(
        ProjectGuard::with_budget_cap(Arc::new(SystemClock), 64),
        AdmissionLimits {
            normal: 64,
            per_ip: 64,
            handshake: 64,
            threads: 128,
            ..AdmissionLimits::default()
        },
    )
}

fn wait_until(what: &str, d: Duration, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + d;
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn state(id: [u8; 16]) -> TerminalState {
    TerminalState {
        id,
        name: "t".into(),
        role: "dev".into(),
        cols: 4,
        lines: 2,
        status: WireStatus::Idle,
        waiting: None,
        shares_screen: true,
    }
}

fn is_list(f: &MirrorFrame) -> bool {
    matches!(
        f,
        MirrorFrame::Terminals { .. } | MirrorFrame::TerminalsV2 { .. }
    )
}

fn is_hello(f: &MirrorFrame) -> bool {
    matches!(f, MirrorFrame::Hello { .. })
}

/// Drains `c` until it ends (`true`) or `d` passes (`false`).
fn ends_within(c: &mut TestMirrorClient, d: Duration) -> bool {
    c.frames_until_closed(d).1
}

#[test]
fn a_subscriber_is_sent_the_current_list_once_even_when_it_is_empty() {
    let host = host();
    let mut c = TestMirrorClient::connect(host.listener_port(), &key(), [7; 16]);
    assert!(
        c.recv_timeout(Duration::from_secs(3))
            .is_some_and(|f| is_hello(&f))
    );
    match c.wait_for(Duration::from_secs(3), is_list) {
        Some(MirrorFrame::Terminals { all }) => assert!(all.is_empty()),
        other => panic!("an empty list was due, got {other:?}"),
    }
    assert!(
        c.wait_for(Duration::from_secs(1), is_list).is_none(),
        "the list was sent more than once"
    );
}

#[test]
fn the_publisher_says_nothing_until_it_has_read_the_subscribers_hello() {
    let host = host();
    let mut c = TestMirrorClient::connect_silent(host.listener_port(), &key(), [7; 16]);
    assert!(
        c.recv_timeout(Duration::from_millis(700)).is_none(),
        "the publisher wrote before the subscriber's Hello"
    );
    c.send_hello([7; 16], 0);
    assert!(
        c.recv_timeout(Duration::from_secs(3))
            .is_some_and(|f| is_hello(&f))
    );
}

#[test]
fn a_subscriber_registers_with_the_epoch_registry_and_keeps_that_registration() {
    let host = host();
    let _c = TestMirrorClient::connect(host.listener_port(), &key(), [7; 16]);
    wait_until("one viewer", Duration::from_secs(3), || host.viewers() == 1);
    assert_eq!(
        host.registry().registered(),
        1,
        "the connection's registration is handed to the subscriber, not dropped and not doubled"
    );
}

#[test]
fn a_cutover_ends_the_subscribers_transport_and_no_list_follows() {
    let host = host();
    let mut c = TestMirrorClient::connect(host.listener_port(), &key(), [7; 16]);
    wait_until("one viewer", Duration::from_secs(3), || host.viewers() == 1);
    assert!(c.wait_for(Duration::from_secs(3), is_list).is_some());
    host.registry().cutover();
    host.publish_terminals(vec![state([1; 16])], Vec::new());
    assert!(
        c.wait_for(Duration::from_millis(600), is_list).is_none(),
        "a list went out after the cutover"
    );
    assert!(ends_within(&mut c, Duration::from_secs(3)));
}

#[test]
fn the_cap_is_32_instances_and_a_reconnect_of_one_of_them_still_passes() {
    let host = host();
    let port = host.listener_port();
    let mut clients: Vec<TestMirrorClient> = (0..32u8)
        .map(|i| TestMirrorClient::connect(port, &key(), [i + 1; 16]))
        .collect();
    wait_until("32 viewers", Duration::from_secs(15), || {
        host.viewers() == 32
    });
    let mut extra = TestMirrorClient::connect(port, &key(), [99; 16]);
    assert!(
        extra.recv_timeout(Duration::from_secs(2)).is_none(),
        "the 33rd instance is closed before any frame"
    );
    assert_eq!(host.viewers(), 32);

    // Its own slot: a reconnect of instance 5 passes while the table is full.
    let mut again = TestMirrorClient::connect(port, &key(), [5; 16]);
    assert!(
        again
            .recv_timeout(Duration::from_secs(3))
            .is_some_and(|f| is_hello(&f))
    );
    assert!(again.wait_for(Duration::from_secs(3), is_list).is_some());
    assert!(ends_within(&mut clients[4], Duration::from_secs(3)));
    wait_until("the replacement", Duration::from_secs(3), || {
        host.viewers() == 32
    });
}

#[test]
fn a_connection_that_has_not_said_hello_never_evicts_a_subscriber() {
    let host = host();
    let mut first = TestMirrorClient::connect(host.listener_port(), &key(), [5; 16]);
    wait_until("one viewer", Duration::from_secs(3), || host.viewers() == 1);
    assert!(first.wait_for(Duration::from_secs(3), is_list).is_some());

    let _pending = TestMirrorClient::connect_silent(host.listener_port(), &key(), [5; 16]);
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(host.viewers(), 1);
    host.publish_terminals(vec![state([2; 16])], Vec::new());
    assert!(
        first.wait_for(Duration::from_secs(3), is_list).is_some(),
        "the subscriber kept receiving while a newer connection was still pending"
    );
}

#[test]
fn eight_connections_may_wait_for_their_hello_beside_the_subscribers_and_a_ninth_is_closed() {
    let host = host();
    let port = host.listener_port();
    // Eight subscribers fill what the old cap allowed; the pending ones are counted apart.
    let _subs: Vec<TestMirrorClient> = (0..8u8)
        .map(|i| TestMirrorClient::connect(port, &key(), [i + 1; 16]))
        .collect();
    wait_until("eight viewers", Duration::from_secs(5), || {
        host.viewers() == 8
    });
    let mut waiting: Vec<TestMirrorClient> = (0..8u8)
        .map(|i| TestMirrorClient::connect_silent(port, &key(), [100 + i; 16]))
        .collect();
    let mut ninth = TestMirrorClient::connect_silent(port, &key(), [200; 16]);
    ninth.send_hello([200; 16], 0);
    assert!(
        ninth.recv_timeout(Duration::from_secs(2)).is_none(),
        "the ninth pending connection is closed"
    );
    for (i, c) in waiting.iter_mut().enumerate() {
        c.send_hello([100 + i as u8; 16], 0);
        assert!(
            c.recv_timeout(Duration::from_secs(3))
                .is_some_and(|f| is_hello(&f)),
            "pending connection {i} was served"
        );
    }
    wait_until("sixteen viewers", Duration::from_secs(5), || {
        host.viewers() == 16
    });
}

#[test]
fn a_newer_pending_connection_replaces_an_older_pending_one_of_the_same_instance() {
    let host = host();
    let mut older = TestMirrorClient::connect_silent(host.listener_port(), &key(), [5; 16]);
    let mut newer = TestMirrorClient::connect_silent(host.listener_port(), &key(), [5; 16]);
    assert!(
        ends_within(&mut older, Duration::from_secs(3)),
        "the older pending connection is closed"
    );
    newer.send_hello([5; 16], 0);
    assert!(
        newer
            .recv_timeout(Duration::from_secs(3))
            .is_some_and(|f| is_hello(&f))
    );
    wait_until("one viewer", Duration::from_secs(3), || host.viewers() == 1);
}

#[test]
fn the_ticket_is_installed_at_the_commit_and_only_for_the_connection_that_commits() {
    let net = slots_net();
    let host = host_on(net.host_parts());
    let guard = net.guard.clone();
    let mut older = TestMirrorClient::connect_silent(host.listener_port(), &key(), [5; 16]);
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        !guard.has_tickets(&[5; 16]),
        "a ticket was installed before the commit"
    );
    // A newer connection of the instance replaces the pending one: the older never commits.
    let mut newer = TestMirrorClient::connect_silent(host.listener_port(), &key(), [5; 16]);
    assert!(ends_within(&mut older, Duration::from_secs(3)));
    newer.send_hello([5; 16], 0);
    assert!(newer.wait_for(Duration::from_secs(3), is_list).is_some());
    wait_until("the ticket", Duration::from_secs(3), || {
        guard.has_tickets(&[5; 16])
    });
    assert_eq!(
        guard.ticket_ids().len(),
        1,
        "only the committing connection made one"
    );
}

#[test]
fn a_dial_hint_and_the_mirror_count_are_recorded_at_the_commit() {
    let net = slots_net();
    let host = host_on(net.host_parts());
    let guard = net.guard.clone();
    // The port the peer says it listens on is a real one of this machine, never a fixed number.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let listen_port = listener.local_addr().unwrap().port();
    let c =
        TestMirrorClient::connect_listening_on(host.listener_port(), &key(), [5; 16], listen_port);
    let expected = std::net::SocketAddrV4::new(Ipv4Addr::LOCALHOST, listen_port);
    wait_until("the dial hint", Duration::from_secs(3), || {
        guard.dial_hints().contains(&([5; 16], expected))
    });
    assert!(guard.mirror_alive_ip(std::net::Ipv4Addr::LOCALHOST));
    drop(c);
    wait_until("the mirror ending", Duration::from_secs(5), || {
        !guard.mirror_alive_ip(std::net::Ipv4Addr::LOCALHOST)
    });
}

#[test]
fn a_hello_without_a_listen_port_leaves_no_dial_hint() {
    let net = slots_net();
    let host = host_on(net.host_parts());
    let _c = TestMirrorClient::connect(host.listener_port(), &key(), [5; 16]);
    wait_until("the mirror", Duration::from_secs(3), || {
        net.guard.mirror_alive_ip(std::net::Ipv4Addr::LOCALHOST)
    });
    assert!(net.guard.dial_hints().is_empty());
}

#[test]
fn dropping_a_host_says_goodbye_before_the_epoch_is_cut_over() {
    // The farewell has to leave within the flush wait; give the writer far more than the production 500 ms.
    set_cleanup_seams(CleanupSeams {
        farewell_flush: Some(Duration::from_secs(5)),
        ..CleanupSeams::default()
    });
    let host = host();
    let registry = host.registry().clone();
    let mut c = TestMirrorClient::connect(host.listener_port(), &key(), [7; 16]);
    wait_until("one viewer", Duration::from_secs(3), || host.viewers() == 1);
    host.publish_terminals(vec![state([1; 16])], Vec::new());
    assert!(
        c.wait_for(
            Duration::from_secs(3),
            |f| matches!(f, MirrorFrame::Terminals { all } if all.len() == 1)
        )
        .is_some()
    );
    drop(host);
    set_cleanup_seams(CleanupSeams::default());
    match c.wait_for(Duration::from_secs(5), is_list) {
        Some(MirrorFrame::Terminals { all }) => {
            assert!(all.is_empty(), "the farewell is an empty list")
        }
        other => panic!("the farewell never arrived: {other:?}"),
    }
    // The cleanup of the dropped host ends the epoch after the farewell went out.
    let stream_pair = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let probe = std::net::TcpStream::connect(stream_pair.local_addr().unwrap()).unwrap();
    wait_until("the cutover", Duration::from_secs(5), || {
        registry.register(&probe).is_err()
    });
}

#[test]
fn a_cutover_before_the_drop_ends_the_transport_and_no_goodbye_arrives() {
    let host = host();
    let mut c = TestMirrorClient::connect(host.listener_port(), &key(), [7; 16]);
    wait_until("one viewer", Duration::from_secs(3), || host.viewers() == 1);
    assert!(c.wait_for(Duration::from_secs(3), is_list).is_some());
    host.registry().cutover();
    drop(host);
    assert!(
        c.wait_for(Duration::from_secs(1), is_list).is_none(),
        "a goodbye was written under a credential that is over"
    );
}

#[test]
fn a_discarded_build_cannot_drop_the_tickets_of_the_installed_host() {
    let net = slots_net();
    let installed = host_on(net.host_parts());
    installed.adopt_instance();
    net.guard
        .install_ticket(noriba_messaging::handshake::PendingTicket {
            id: [1; 16],
            secret: zeroize::Zeroizing::new([2; 32]),
            peer: [7; 16],
            epoch: net.guard.epoch(),
        });
    // Two quick renames: two hosts are built and discarded before either is installed.
    let (tx, rx) = std::sync::mpsc::channel();
    set_cleanup_seams(CleanupSeams {
        probe: Some(tx),
        ..CleanupSeams::default()
    });
    drop(host_on(net.host_parts()));
    drop(host_on(net.host_parts()));
    // Each dropped host's cleanup runs on its own thread: wait until both have finished before looking.
    let mut unregistered = 0;
    while unregistered < 2 {
        match rx.recv_timeout(Duration::from_secs(10)) {
            Ok(CleanupEvent::Unregistered(_)) => unregistered += 1,
            Ok(_) => {}
            Err(_) => panic!("a cleanup never finished"),
        }
    }
    set_cleanup_seams(CleanupSeams::default());
    assert_eq!(net.guard.ticket_ids(), vec![[1; 16]]);
    // Installing a host is what hands the guard its instance.
    let next = host_on(net.host_parts());
    next.adopt_instance();
    assert!(net.guard.ticket_ids().is_empty());
}

#[test]
fn a_subscriber_that_comes_back_with_its_ticket_passes_while_bare_connections_fill_the_normal_tier()
{
    let net = ProjectNet::for_tests(
        ProjectGuard::new(Arc::new(SystemClock)),
        AdmissionLimits {
            normal: 6,
            per_ip: 6,
            reserve: 2,
            handshake: 4,
            handshake_ticketed: 1,
            threads: 8,
            msg1_deadline: Duration::from_secs(30),
        },
    );
    let host = host_on(net.host_parts());
    let port = host.listener_port();
    // A first, bare session: both sides now hold the ticket it made (the publisher's was installed at its commit).
    let mut first = TestMirrorClient::connect_silent(port, &key(), [5; 16]);
    first.send_hello([5; 16], 0);
    assert!(first.wait_for(Duration::from_secs(3), is_list).is_some());
    wait_until("the publisher's ticket", Duration::from_secs(3), || {
        net.guard.has_tickets(&[5; 16])
    });
    let ticket = first.take_ticket().expect("the subscriber's ticket");
    drop(first);
    wait_until("the first session ending", Duration::from_secs(5), || {
        host.viewers() == 0
    });

    // Bare connections that never send fill the normal tier.
    let stalled: Vec<std::net::TcpStream> = (0..6)
        .map(|_| std::net::TcpStream::connect(("127.0.0.1", port)).unwrap())
        .collect();
    wait_until("the normal tier full", Duration::from_secs(8), || {
        host.admission().counts().normal == 6
    });
    // The same instance comes back with its ticket and is served: it is a known IP (the reserve) and its ticket
    // takes a ticketed handshake slot, so the full normal tier does not keep it out. A bare reconnect might get in
    // too, so what shows that the ticket is what admitted this one is the ticket itself being used up.
    assert_eq!(net.guard.ticket_used(&ticket.id), Some(false));
    let mut again =
        TestMirrorClient::connect_ticketed(port, &key(), [5; 16], host.instance(), &ticket)
            .expect("the ticketed handshake passes while the normal tier is full");
    again.send_hello([5; 16], 0);
    assert!(
        again
            .recv_timeout(Duration::from_secs(3))
            .is_some_and(|f| is_hello(&f))
    );
    assert!(again.wait_for(Duration::from_secs(3), is_list).is_some());
    wait_until("one viewer", Duration::from_secs(3), || host.viewers() == 1);
    assert_eq!(
        net.guard.ticket_used(&ticket.id),
        Some(true),
        "the reconnect was admitted on its ticket"
    );
    drop(stalled);
}

fn record(port: u16) -> noriba_messaging::discovery::DiscoveredPeer {
    noriba_messaging::discovery::DiscoveredPeer {
        instance_name: "a".into(),
        project_tag: noriba_messaging::crypto::project_tag("noriba"),
        terminal_id: "t".into(),
        role: "dev".into(),
        host: "peer-a".into(),
        desc: None,
        port,
        addresses: vec![std::net::IpAddr::V4(Ipv4Addr::LOCALHOST)],
    }
}

fn hellos(host: &MessagingHost) -> usize {
    host.remote_inbox()
        .lock()
        .unwrap()
        .events
        .iter()
        .filter(|e| {
            matches!(
                e,
                noriba_gui::messaging::mirror_watch::InboxEvent::Hello { .. }
            )
        })
        .count()
}

#[test]
fn a_watcher_reconnects_with_its_ticket_through_a_full_normal_tier() {
    // Host A publishes; host B's watcher dials it. Both guards are the test's to read.
    let limits = AdmissionLimits {
        normal: 6,
        per_ip: 6,
        reserve: 2,
        handshake: 4,
        handshake_ticketed: 1,
        threads: 8,
        msg1_deadline: Duration::from_secs(30),
    };
    let net_a = ProjectNet::for_tests(ProjectGuard::new(Arc::new(SystemClock)), limits);
    let net_b = slots_net();
    let a = host_on(net_a.host_parts());
    let b = host_on(net_b.host_parts());
    b.peers()
        .apply(noriba_messaging::peers::PeerEvent::Resolved(record(
            a.listener_port(),
        )));
    wait_until("the first session", Duration::from_secs(8), || {
        a.viewers() == 1 && hellos(&b) == 1
    });
    // Tickets on both sides: A installed its one at the commit, B once it had A's Hello and first list.
    wait_until("tickets on both sides", Duration::from_secs(5), || {
        net_a.guard.has_tickets(&b.instance()) && net_b.guard.has_tickets(&a.instance())
    });

    // The normal tier of A fills with bare connections that never send.
    let stalled: Vec<std::net::TcpStream> = (0..6)
        .map(|_| std::net::TcpStream::connect(("127.0.0.1", a.listener_port())).unwrap())
        .collect();
    wait_until("the normal tier full", Duration::from_secs(8), || {
        a.admission().counts().normal == 6
    });

    // B's session ends while A's normal tier is full: B's watcher comes back with its ticket.
    let id = net_a.guard.ticket_ids()[0];
    assert_eq!(
        net_a.guard.ticket_used(&id),
        Some(false),
        "no ticket used yet"
    );
    // A bare connection of B's instance (from the known IP, so it gets in) replaces B's subscriber at A; it makes a
    // ticket of its own and uses none, so the original ticket stays unused until the watcher offers it.
    let mut stand_in = TestMirrorClient::connect_silent(a.listener_port(), &key(), b.instance());
    stand_in.send_hello(b.instance(), 0);
    assert!(stand_in.wait_for(Duration::from_secs(3), is_list).is_some());
    // (No check of the ticket here: B's watcher redials after about a second on its own, so that state does not
    // hold still. The stand-in is bare by construction; the checks before it and after the watcher's return pin it.)
    wait_until("B's second session", Duration::from_secs(15), || {
        hellos(&b) >= 2
    });
    assert!(
        ends_within(&mut stand_in, Duration::from_secs(5)),
        "the watcher's reconnect replaced the stand-in"
    );
    wait_until("one viewer", Duration::from_secs(3), || a.viewers() == 1);
    // The flood was still there, and A saw the ticket offered and accepted: the reconnect did not go in bare.
    assert_eq!(a.admission().counts().normal, 6);
    assert_eq!(
        net_a.guard.ticket_used(&id),
        Some(true),
        "the watcher reconnected on its ticket"
    );
    drop(stalled);
}
