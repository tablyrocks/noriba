//! What `msg send` answers for each outcome (spec 5.3 / 5.4, Task 23c), through the production path of a
//! `MessagingHost`: an uncertain delivery stops a single-target send and its #40 retry, `--all` goes on and
//! reports each target, a `NotSent` moves on, a paused address says when it resumes, a too-large message makes
//! no connection, and a stale row of another instance is removed. Loopback only, ephemeral ports; the peers are
//! real hosts, or a peer that answers the handshake and then resets the connection.

use std::net::{Ipv4Addr, SocketAddrV4, TcpListener};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use noriba_gui::messaging::admission::{Admission, AdmissionLimits};
use noriba_gui::messaging::guard::{ProjectGuard, SystemClock};
use noriba_gui::messaging::{MessagingHost, NetJob, local_hhmm};
use noriba_messaging::cpace::CI_LAN;
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::discovery::DiscoveryService;
use noriba_messaging::handshake::{
    Endpoints, HandshakeError, HandshakeFailure, InstanceId, Kind, Stage, respond,
};
use noriba_viewer::protocol::IpcResponse;

const PROJECT: &str = "outcomes-test";
const PASSCODE: &str = "correct horse battery staple";
const A: &str = "0b3f2c1a-1111-4aaa-8bbb-000000000001";
const B: &str = "0b3f2c1a-2222-4aaa-8bbb-000000000002";
const HOST: &str = "another-host";

fn host() -> MessagingHost {
    let wake: noriba_pty::WakeFn = Arc::new(|| {});
    MessagingHost::new_for_test(PROJECT, PASSCODE, wake, DiscoveryService::disabled())
        .expect("messaging host")
}

fn uuid_bytes(id: &str) -> [u8; 16] {
    *uuid::Uuid::parse_str(id).unwrap().as_bytes()
}

fn loopback(port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)
}

/// A peer that answers the handshake of a message connection and then resets the connection (SO_LINGER 0)
/// before reading the body: the sender's write of the frame fails, so the delivery is `Unknown`.
struct ResettingPeer {
    port: u16,
    instance: InstanceId,
    accepted: Arc<AtomicUsize>,
    resets: Arc<AtomicUsize>,
}

impl ResettingPeer {
    fn start(instance: InstanceId) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let accepted = Arc::new(AtomicUsize::new(0));
        let guard = ProjectGuard::with_budget_cap(Arc::new(SystemClock), 64);
        guard.set_own_instance(instance);
        let key = MasterKey::derive(PROJECT, PASSCODE);
        let resets = Arc::new(AtomicUsize::new(0));
        let counter = accepted.clone();
        let reset_count = resets.clone();
        thread::spawn(move || {
            while let Ok((mut s, peer)) = listener.accept() {
                counter.fetch_add(1, Ordering::SeqCst);
                let (guard, key, reset_count) = (guard.clone(), key.clone(), reset_count.clone());
                thread::spawn(move || {
                    let Ok(ends) = Endpoints::of_responder(&s, peer) else {
                        return;
                    };
                    let admission = Admission::new(AdmissionLimits {
                        per_ip: 64,
                        normal: 64,
                        handshake: 64,
                        threads: 128,
                        ..AdmissionLimits::default()
                    });
                    let Some(mut gate) = admission.admit(Ipv4Addr::LOCALHOST, &guard) else {
                        return;
                    };
                    if respond(
                        &mut s,
                        ends,
                        &key,
                        CI_LAN,
                        &[Kind::Message],
                        instance,
                        &guard,
                        &mut gate,
                    )
                    .is_ok()
                    {
                        let _ = socket2::SockRef::from(&s).set_linger(Some(Duration::ZERO));
                        drop(s);
                        reset_count.fetch_add(1, Ordering::SeqCst);
                    }
                });
            }
        });
        Self {
            port,
            instance,
            accepted,
            resets,
        }
    }

    /// The count of connections it has reset (after the reset was sent), to wait on from another thread.
    fn resets_handle(&self) -> Arc<AtomicUsize> {
        self.resets.clone()
    }

    fn connections(&self) -> usize {
        self.accepted.load(Ordering::SeqCst)
    }
}

/// Puts the terminal `id` (role `role`) of `instance` at `addr` into `sender`'s directory; `live` false leaves
/// the row stale. Answers the row's data session.
fn add_row(
    sender: &MessagingHost,
    instance: InstanceId,
    addr: SocketAddrV4,
    id: &str,
    role: &str,
    live: bool,
) -> u64 {
    let dir = sender.directory();
    let session = dir.claim(instance, addr, HOST).unwrap();
    assert!(dir.set_terminals(instance, session, vec![(uuid_bytes(id), role.into())]));
    if !live {
        dir.end(instance, session);
    }
    session
}

fn row_at(sender: &MessagingHost, receiver: &MessagingHost, id: &str, role: &str) {
    add_row(
        sender,
        receiver.instance(),
        loopback(receiver.listener_port()),
        id,
        role,
        true,
    );
}

/// Sockets bound to a loopback port and never listening, kept for the life of the test process: nobody else can
/// take the port, and a connect to it is refused (or times out), whatever else runs in parallel.
static HELD: std::sync::Mutex<Vec<socket2::Socket>> = std::sync::Mutex::new(Vec::new());

/// A port that is held but not listening.
fn closed_port() -> u16 {
    let s = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None).unwrap();
    s.bind(&SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0).into())
        .unwrap();
    let port = s.local_addr().unwrap().as_socket_ipv4().unwrap().port();
    HELD.lock().unwrap().push(s);
    port
}

fn send_job(
    target_id: Option<&str>,
    target_role: Option<&str>,
    all: bool,
    message: &str,
    wait_secs: u64,
) -> NetJob {
    NetJob::Send {
        sender_term: None,
        sender_role: None,
        target_id: target_id.map(str::to_string),
        target_role: target_role.map(str::to_string),
        message: message.into(),
        no_enter: false,
        all,
        wait_secs: Some(wait_secs),
        same_noriba: Vec::new(),
        accepted_at: Instant::now(),
    }
}

fn run(host: &MessagingHost, job: NetJob) -> IpcResponse {
    let (tx, rx) = mpsc::channel();
    host.submit(
        job,
        Box::new(move |resp| {
            let _ = tx.send(resp);
        }),
    );
    rx.recv_timeout(Duration::from_secs(40)).expect("an answer")
}

fn delivered(host: &MessagingHost, wait: Duration) -> Vec<String> {
    let end = Instant::now() + wait;
    let mut got = Vec::new();
    while got.is_empty() && Instant::now() < end {
        got = host
            .drain_incoming()
            .into_iter()
            .map(|m| m.content)
            .collect();
        thread::sleep(Duration::from_millis(10));
    }
    got
}

/// A sender whose first send that gets as far as the body is to `broken` (in every test that uses this, `broken`
/// sorts first): the hook waits, bounded at 5 s, until `broken` has reset that connection, so the first write of
/// the frame meets the reset whatever the load. It also counts the send connections that got as far as the body
/// (the hook runs once for each). The peer's own accept count is not used for this: the host's mirror watcher
/// may dial the address of a directory row too.
fn sender(broken: &ResettingPeer) -> (MessagingHost, Arc<AtomicUsize>) {
    let s = host();
    let bodies = Arc::new(AtomicUsize::new(0));
    let seen = bodies.clone();
    let broken_resets = broken.resets_handle();
    s.set_send_hook(move || {
        if seen.fetch_add(1, Ordering::SeqCst) == 0 {
            let end = Instant::now() + Duration::from_secs(5);
            while broken_resets.load(Ordering::SeqCst) < 1 && Instant::now() < end {
                thread::sleep(Duration::from_millis(5));
            }
        }
    });
    (s, bodies)
}

const UNCERTAIN: &str = "delivery uncertain: the connection to another-host broke while the message was being sent; it may or may not have arrived";

// ---- Unknown ----

#[test]
fn a_role_send_stops_at_an_uncertain_peer_and_the_next_candidate_gets_nothing() {
    let broken = ResettingPeer::start([0x00; 16]);
    let (sender, reached_body) = sender(&broken);
    let healthy = host();
    add_row(
        &sender,
        broken.instance,
        loopback(broken.port),
        A,
        "worker",
        true,
    );
    row_at(&sender, &healthy, B, "worker");
    // Hosts sort by name, then instance: the resetting peer ([0x00; ..], below any random v4 instance) is tried first.
    assert!(healthy.instance() > broken.instance);
    let resp = run(
        &sender,
        send_job(None, Some("worker"), false, "echo role", 2),
    );
    assert!(!resp.ok, "an uncertain delivery is not a success");
    assert_eq!(resp.error.as_deref(), Some(UNCERTAIN));
    assert!(
        delivered(&healthy, Duration::from_millis(600)).is_empty(),
        "the second peer of the role was not given the message"
    );
    assert_eq!(
        reached_body.load(Ordering::SeqCst),
        1,
        "only the first peer was sent to, and once"
    );
}

#[test]
fn a_late_peer_of_the_role_is_not_sent_to_after_an_uncertain_delivery() {
    // The #40 retry looks again for a peer that joined late; after an `Unknown` it must not.
    let broken = ResettingPeer::start([0x00; 16]);
    let (sender, reached_body) = sender(&broken);
    let late = host();
    add_row(
        &sender,
        broken.instance,
        loopback(broken.port),
        A,
        "worker",
        true,
    );
    let (instance, port) = (late.instance(), late.listener_port());
    let dir = sender.directory().clone();
    let filler = thread::spawn(move || {
        thread::sleep(Duration::from_millis(1500));
        let s = dir.claim(instance, loopback(port), HOST).unwrap();
        assert!(dir.set_terminals(instance, s, vec![(uuid_bytes(B), "worker".into())]));
    });
    let started = Instant::now();
    let resp = run(
        &sender,
        send_job(None, Some("worker"), false, "echo late", 3),
    );
    assert_eq!(resp.error.as_deref(), Some(UNCERTAIN), "{resp:?}");
    assert!(
        started.elapsed() < Duration::from_millis(1500),
        "it answered at once, did not wait for a late peer: {:?}",
        started.elapsed()
    );
    filler.join().unwrap();
    assert!(delivered(&late, Duration::from_millis(600)).is_empty());
    assert_eq!(
        reached_body.load(Ordering::SeqCst),
        1,
        "the late peer was never sent to"
    );
}

#[test]
fn a_send_by_id_to_an_uncertain_peer_says_so_in_the_same_words() {
    let broken = ResettingPeer::start([0x00; 16]);
    let (sender, _) = sender(&broken);
    add_row(
        &sender,
        broken.instance,
        loopback(broken.port),
        A,
        "worker",
        true,
    );
    let resp = run(&sender, send_job(Some(A), None, false, "echo id", 1));
    assert!(!resp.ok);
    assert_eq!(resp.error.as_deref(), Some(UNCERTAIN));
}

// ---- --all ----

#[test]
fn all_goes_on_past_an_uncertain_peer_and_reports_both_counts() {
    let broken = ResettingPeer::start([0x00; 16]);
    let (sender, reached_body) = sender(&broken);
    let healthy = host();
    add_row(
        &sender,
        broken.instance,
        loopback(broken.port),
        A,
        "worker",
        true,
    );
    row_at(&sender, &healthy, B, "worker");
    assert!(healthy.instance() > broken.instance);
    let resp = run(&sender, send_job(None, None, true, "echo all", 1));
    assert!(resp.ok, "{resp:?}");
    assert_eq!(
        resp.data.as_deref(),
        Some(
            "Message delivered to 1 terminal(s); delivery uncertain for 1 terminal(s) (another-host)"
        )
    );
    assert_eq!(
        delivered(&healthy, Duration::from_secs(3)),
        vec!["echo all"]
    );
    assert_eq!(
        reached_body.load(Ordering::SeqCst),
        2,
        "each peer once: the uncertain one is not sent again"
    );
}

#[test]
fn all_with_every_target_not_sent_fails_as_before() {
    let sender = host();
    for (n, id) in [(1u8, A), (2, B)] {
        add_row(
            &sender,
            [n; 16],
            loopback(closed_port()),
            id,
            "worker",
            true,
        );
    }
    let resp = run(&sender, send_job(None, None, true, "echo none", 1));
    assert!(!resp.ok);
    assert_eq!(
        resp.error.as_deref(),
        Some("failed to send message: failed to deliver message to target terminals")
    );
}

// ---- NotSent moves on ----

#[test]
fn a_not_sent_candidate_is_passed_and_the_next_one_gets_the_message() {
    let sender = host();
    let healthy = host();
    // The closed port's row sorts first (instance [0x00; ..], below any random v4 instance).
    add_row(
        &sender,
        [0x00; 16],
        loopback(closed_port()),
        A,
        "worker",
        true,
    );
    row_at(&sender, &healthy, B, "worker");
    assert!(healthy.instance() > [0x00; 16]);
    let resp = run(
        &sender,
        send_job(None, Some("worker"), false, "echo next", 2),
    );
    assert_eq!(
        resp.data.as_deref(),
        Some("Message delivered to 1 terminal(s)"),
        "{resp:?}"
    );
    assert_eq!(
        delivered(&healthy, Duration::from_secs(3)),
        vec!["echo next"]
    );
}

// ---- a paused address ----

#[test]
fn a_paused_address_answers_with_its_resume_time() {
    let sender = host();
    let addr = loopback(closed_port());
    add_row(&sender, [0x02; 16], addr, A, "worker", false);
    let stop = HandshakeFailure {
        error: HandshakeError::BadTag,
        ticketed: false,
        stage: Stage::AfterMsg1,
        tags_verified: false,
    };
    let guard = sender.guard();
    guard.on_initiator_end(guard.epoch(), addr, Err(stop), false);
    let resume = guard.address_paused(addr).expect("the stop is set");
    let resp = run(&sender, send_job(Some(A), None, false, "echo paused", 1));
    assert!(!resp.ok);
    assert_eq!(
        resp.error,
        Some(format!(
            "failed to send message: address paused after an authentication failure; retrying after {}",
            local_hhmm(resume)
        ))
    );
}

// ---- a too-large message ----

#[test]
fn a_too_large_message_makes_no_connection_whatever_the_target() {
    let sender = host();
    let peer = ResettingPeer::start([0x01; 16]);
    add_row(
        &sender,
        peer.instance,
        loopback(peer.port),
        A,
        "worker",
        false,
    );
    let big = "x".repeat(300 * 1024);
    for job in [
        send_job(None, None, true, &big, 1),
        send_job(None, Some("worker"), false, &big, 3),
        send_job(Some(A), None, false, &big, 1),
    ] {
        let started = Instant::now();
        let resp = run(&sender, job);
        assert!(!resp.ok);
        let error = resp.error.unwrap_or_default();
        assert!(
            error.starts_with("failed to send message: message too large to send"),
            "{error}"
        );
        assert!(
            started.elapsed() < Duration::from_millis(900),
            "the size is checked before any wait: {:?}",
            started.elapsed()
        );
    }
    assert_eq!(peer.connections(), 0, "nothing was dialled");
}

// ---- WrongPeer at a stale row ----

#[test]
fn a_wrong_peer_at_a_stale_row_removes_it_and_at_a_live_row_changes_nothing() {
    let sender = host();
    let actual = host();
    // Rows that say another instance is at `actual`'s address.
    let addr = loopback(actual.listener_port());
    add_row(&sender, [0x0A; 16], addr, A, "worker", false);
    // The host under test may be busy with its own watcher dialling the same address when the send arrives (under
    // load): such a send ends in `Io` and removes nothing, so it is repeated; the one that meets the wrong peer
    // removes the row.
    let mut tries = 0;
    while sender
        .directory()
        .snapshot()
        .iter()
        .any(|r| r.instance == [0x0A; 16])
        && tries < 5
    {
        let resp = run(&sender, send_job(Some(A), None, false, "echo stale", 1));
        assert!(!resp.ok);
        tries += 1;
    }
    assert!(
        !sender
            .directory()
            .snapshot()
            .iter()
            .any(|r| r.instance == [0x0A; 16]),
        "the stale row of another instance is gone"
    );
    assert!(delivered(&actual, Duration::from_millis(300)).is_empty());

    add_row(&sender, [0x0B; 16], addr, B, "worker", true);
    let resp = run(&sender, send_job(Some(B), None, false, "echo live", 1));
    assert!(!resp.ok);
    // The watcher of the host under test may learn the real host at that address as a row of its own, so the
    // claim is about the live row the send was made to.
    let rows = sender.directory().snapshot();
    assert!(
        rows.iter().any(|r| r.instance == [0x0B; 16] && r.live),
        "a live row is never removed by a send: {rows:?}"
    );
}

// ---- ambiguity (spec 5.4) ----

#[test]
fn an_id_held_by_two_live_rows_is_ambiguous_and_a_live_row_beats_a_stale_copy() {
    let sender = host();
    let (one, two) = (host(), host());
    row_at(&sender, &one, A, "worker");
    row_at(&sender, &two, A, "worker");
    let resp = run(&sender, send_job(Some(A), None, false, "echo twin", 1));
    assert_eq!(
        resp.error.as_deref(),
        Some("failed to send message: no matching destination terminals found")
    );
    assert!(delivered(&one, Duration::from_millis(200)).is_empty());
    assert!(delivered(&two, Duration::from_millis(200)).is_empty());

    // A restarted peer: its live row, and the stale row of its old instance, both with the same UUID.
    let sender = host();
    let restarted = host();
    add_row(
        &sender,
        [0x0C; 16],
        loopback(closed_port()),
        A,
        "worker",
        false,
    );
    row_at(&sender, &restarted, A, "worker");
    let resp = run(&sender, send_job(Some(A), None, false, "echo live wins", 2));
    assert_eq!(
        resp.data.as_deref(),
        Some("Message delivered to 1 terminal(s)"),
        "{resp:?}"
    );
    assert_eq!(
        delivered(&restarted, Duration::from_secs(3)),
        vec!["echo live wins"]
    );
}

// ---- live over stale on the #40 retry (Task 23c round 1) ----

#[test]
fn a_role_retry_never_dials_the_stale_copy_of_a_terminal_whose_live_row_just_failed() {
    let sender = host();
    let reachable_old_instance = host();
    // The live row of terminal A is unreachable (NotSent); the stale row of the same UUID (another instance)
    // points at a host that would accept the message.
    add_row(
        &sender,
        [0x01; 16],
        loopback(closed_port()),
        A,
        "worker",
        true,
    );
    row_at(&sender, &reachable_old_instance, A, "worker");
    let dir = sender.directory();
    let stale_instance = reachable_old_instance.instance();
    let session = dir
        .snapshot()
        .iter()
        .find(|r| r.instance == stale_instance)
        .unwrap()
        .session;
    dir.end(stale_instance, session);
    let resp = run(
        &sender,
        send_job(None, Some("worker"), false, "echo copy", 2),
    );
    assert!(!resp.ok, "{resp:?}");
    assert!(
        delivered(&reachable_old_instance, Duration::from_millis(500)).is_empty(),
        "the stale copy of a live-held UUID is never chosen, not even on the retry"
    );
}

#[test]
fn all_does_not_dial_the_stale_copy_of_a_live_held_terminal() {
    let sender = host();
    let live = host();
    let old = host();
    row_at(&sender, &live, A, "worker");
    row_at(&sender, &old, A, "worker");
    let dir = sender.directory();
    let session = dir
        .snapshot()
        .iter()
        .find(|r| r.instance == old.instance())
        .unwrap()
        .session;
    dir.end(old.instance(), session);
    let resp = run(&sender, send_job(None, None, true, "echo once", 1));
    assert_eq!(
        resp.data.as_deref(),
        Some("Message delivered to 1 terminal(s)"),
        "{resp:?}"
    );
    assert_eq!(delivered(&live, Duration::from_secs(3)), vec!["echo once"]);
    assert!(delivered(&old, Duration::from_millis(300)).is_empty());
}

// ---- --all with every target NotSent and one paused (Task 23c round 2, M4) ----

#[test]
fn all_with_every_target_not_sent_and_one_paused_answers_the_unchanged_failure() {
    let sender = host();
    let paused = loopback(closed_port());
    add_row(&sender, [0x01; 16], paused, A, "worker", false);
    add_row(
        &sender,
        [0x02; 16],
        loopback(closed_port()),
        B,
        "worker",
        true,
    );
    let stop = HandshakeFailure {
        error: HandshakeError::BadTag,
        ticketed: false,
        stage: Stage::AfterMsg1,
        tags_verified: false,
    };
    let guard = sender.guard();
    guard.on_initiator_end(guard.epoch(), paused, Err(stop), false);
    let resp = run(&sender, send_job(None, None, true, "echo all paused", 1));
    assert_eq!(
        resp.error.as_deref(),
        Some("failed to send message: failed to deliver message to target terminals")
    );
}

// ---- per-target results in the IPC answer (Task 25) ----

use noriba_viewer::protocol::{TargetOutcome, TargetState};

fn bare_bad_tag_stop() -> HandshakeFailure {
    HandshakeFailure {
        error: HandshakeError::BadTag,
        ticketed: false,
        stage: Stage::AfterMsg1,
        tags_verified: false,
    }
}

fn paused_reason(guard: &ProjectGuard, addr: SocketAddrV4) -> String {
    let resume = guard.address_paused(addr).expect("the stop is set");
    format!(
        "address paused after an authentication failure; retrying after {}",
        local_hhmm(resume)
    )
}

fn count(targets: &[TargetOutcome], state: TargetState) -> usize {
    targets.iter().filter(|t| t.state == state).count()
}

#[test]
fn an_uncertain_single_target_is_one_uncertain_target_beside_the_unchanged_error() {
    let broken = ResettingPeer::start([0x00; 16]);
    let (sender, _) = sender(&broken);
    add_row(
        &sender,
        broken.instance,
        loopback(broken.port),
        A,
        "worker",
        true,
    );
    let resp = run(&sender, send_job(Some(A), None, false, "echo id", 1));
    assert!(!resp.ok);
    assert_eq!(resp.error.as_deref(), Some(UNCERTAIN));
    assert_eq!(
        resp.targets,
        vec![TargetOutcome {
            host: HOST.into(),
            state: TargetState::Uncertain,
            reason: None,
        }]
    );
}

#[test]
fn a_mixed_all_reports_a_written_and_an_uncertain_target() {
    let broken = ResettingPeer::start([0x00; 16]);
    let (sender, _) = sender(&broken);
    let healthy = host();
    add_row(
        &sender,
        broken.instance,
        loopback(broken.port),
        A,
        "worker",
        true,
    );
    row_at(&sender, &healthy, B, "worker");
    let resp = run(&sender, send_job(None, None, true, "echo all", 1));
    assert!(resp.ok, "{resp:?}");
    assert_eq!(count(&resp.targets, TargetState::Written), 1, "{resp:?}");
    assert_eq!(count(&resp.targets, TargetState::Uncertain), 1, "{resp:?}");
    assert_eq!(resp.targets.len(), 2);
}

#[test]
fn a_paused_target_of_a_mixed_all_carries_its_resume_time() {
    let sender = host();
    let healthy = host();
    let paused = loopback(closed_port());
    // A stale row: a live one ignores the attempt stop (spec 5.4), so only a stale one is passed as paused.
    add_row(&sender, [0x01; 16], paused, A, "worker", false);
    row_at(&sender, &healthy, B, "worker");
    let guard = sender.guard();
    guard.on_initiator_end(guard.epoch(), paused, Err(bare_bad_tag_stop()), false);
    let reason = paused_reason(guard, paused);
    let resp = run(&sender, send_job(None, None, true, "echo mixed", 1));
    assert!(resp.ok, "{resp:?}");
    assert_eq!(
        resp.data.as_deref(),
        Some("Message delivered to 1 terminal(s)")
    );
    assert_eq!(count(&resp.targets, TargetState::Written), 1, "{resp:?}");
    let not_sent: Vec<_> = resp
        .targets
        .iter()
        .filter(|t| t.state == TargetState::NotSent)
        .collect();
    assert_eq!(not_sent.len(), 1, "{resp:?}");
    assert_eq!(not_sent[0].reason.as_deref(), Some(reason.as_str()));
}

#[test]
fn all_with_every_target_not_sent_keeps_the_error_and_names_the_paused_one() {
    let sender = host();
    let paused = loopback(closed_port());
    add_row(&sender, [0x01; 16], paused, A, "worker", false);
    add_row(
        &sender,
        [0x02; 16],
        loopback(closed_port()),
        B,
        "worker",
        true,
    );
    let guard = sender.guard();
    guard.on_initiator_end(guard.epoch(), paused, Err(bare_bad_tag_stop()), false);
    let reason = paused_reason(guard, paused);
    let resp = run(&sender, send_job(None, None, true, "echo none", 1));
    assert_eq!(
        resp.error.as_deref(),
        Some("failed to send message: failed to deliver message to target terminals")
    );
    assert_eq!(count(&resp.targets, TargetState::NotSent), 2, "{resp:?}");
    let reasons: Vec<_> = resp
        .targets
        .iter()
        .filter_map(|t| t.reason.as_deref())
        .collect();
    assert_eq!(reasons, vec![reason.as_str()], "{resp:?}");
}

#[test]
fn a_paused_single_target_names_its_resume_time_in_both_places() {
    let sender = host();
    let addr = loopback(closed_port());
    add_row(&sender, [0x02; 16], addr, A, "worker", false);
    let guard = sender.guard();
    guard.on_initiator_end(guard.epoch(), addr, Err(bare_bad_tag_stop()), false);
    let reason = paused_reason(guard, addr);
    let resp = run(&sender, send_job(Some(A), None, false, "echo paused", 1));
    assert!(!resp.ok);
    assert_eq!(
        resp.error,
        Some(format!("failed to send message: {reason}"))
    );
    assert_eq!(
        resp.targets,
        vec![TargetOutcome {
            host: HOST.into(),
            state: TargetState::NotSent,
            reason: Some(reason),
        }]
    );
}
