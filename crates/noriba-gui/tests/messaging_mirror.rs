//! Mirror publisher (#87): subscribers on the messaging port. Kept in its own
//! test binary so these CPU-heavy, multi-host tests never run beside the
//! timing-sensitive `messaging_host` tests (cargo runs binaries one at a time).

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use noriba_gui::messaging::{Destination, HostParts, MessagingHost, SendKit, send_to};
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::discovery::DiscoveryService;
use noriba_messaging::net::SendOutcome;
use noriba_messaging::protocol::MessagePayload;
use noriba_pty::WakeFn;

const PROJECT: &str = "wake-test";
const PASSCODE: &str = "correct horse battery staple";

fn host() -> (MessagingHost, Arc<AtomicUsize>) {
    let count = Arc::new(AtomicUsize::new(0));
    let c = count.clone();
    let wake: WakeFn = Arc::new(move || {
        c.fetch_add(1, Ordering::SeqCst);
    });
    let host = MessagingHost::new_with_discovery(
        PROJECT,
        zeroize::Zeroizing::new(PASSCODE.to_string()),
        wake,
        DiscoveryService::disabled(),
        // Several bare sessions at once from one IP: more budget and room than a project starts with
        // (tickets only arrive with the mirror sessions of Tasks 21b - 23b).
        HostParts::many_sessions(),
    )
    .expect("messaging host");
    (host, count)
}

use noriba_gui::messaging::mirror_publish::ScreenSnapshot;
use noriba_gui::messaging::mirror_test_client::TestMirrorClient;
use noriba_gui::state::ids::TerminalId;
use noriba_messaging::mirror::{
    MIRROR_VERSION, MirrorFrame, TerminalState, WireCursor, WireStatus, WireWaitKind,
};
use noriba_terminal::{Cell, Row};

fn key() -> MasterKey {
    MasterKey::derive(PROJECT, PASSCODE)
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

fn snapshot(id: [u8; 16], generation: u64, text: [&str; 2]) -> Arc<ScreenSnapshot> {
    let rows = text
        .iter()
        .map(|s| {
            let mut r = Row::blank(4);
            for (i, ch) in s.chars().enumerate() {
                r.cells[i] = Cell::new(ch);
            }
            r
        })
        .collect();
    Arc::new(ScreenSnapshot {
        id,
        generation,
        cols: 4,
        lines: 2,
        rows,
        cursor: WireCursor {
            col: 0,
            row: 0,
            visible: true,
            style: 0,
        },
    })
}

fn wait_until(what: &str, d: Duration, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + d;
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_mirror_client_gets_hello_then_terminals_and_counts_as_a_viewer() {
    let (mut host, _) = host();
    let tid = TerminalId::new();
    host.join(tid, "dev", None, true, false, true).unwrap();
    let id = *tid.into_uuid().as_bytes();
    host.publish_terminals(vec![state(id)], Vec::new());

    let mut c = TestMirrorClient::connect(host.listener_port(), &key(), [7; 16]);
    match c.recv_timeout(Duration::from_secs(3)) {
        Some(MirrorFrame::Hello {
            v,
            instance,
            listen_port,
            ..
        }) => {
            assert_eq!(v, MIRROR_VERSION);
            assert_eq!(instance, host.instance());
            assert_eq!(
                listen_port,
                host.listener_port(),
                "the publisher announces its own listener port"
            );
        }
        other => panic!("expected Hello first, got {other:?}"),
    }
    match c.wait_for(Duration::from_secs(3), |f| {
        matches!(f, MirrorFrame::Terminals { .. })
    }) {
        Some(MirrorFrame::Terminals { all }) => assert_eq!(all.len(), 1),
        other => panic!("expected Terminals, got {other:?}"),
    }
    wait_until("one viewer", Duration::from_secs(3), || host.viewers() == 1);
}

/// Joins a fresh terminal and answers its wire id.
fn join_terminal(host: &mut MessagingHost, share_screen: bool) -> [u8; 16] {
    let tid = TerminalId::new();
    host.join(tid, "dev", None, true, false, share_screen)
        .unwrap();
    *tid.into_uuid().as_bytes()
}

#[test]
fn a_screen_is_sent_only_for_wanted_terminals_and_first_as_full() {
    let (mut host, _) = host();
    let id = join_terminal(&mut host, true);
    let mut c = TestMirrorClient::connect(host.listener_port(), &key(), [7; 16]);
    wait_until("one viewer", Duration::from_secs(3), || host.viewers() == 1);
    let is_screen = |f: &MirrorFrame| matches!(f, MirrorFrame::Screen { .. });

    c.send(&MirrorFrame::Wants { terminals: vec![] });
    host.publish_screen(snapshot(id, 1, ["ab", ""]));
    assert!(
        c.wait_for(Duration::from_secs(1), is_screen).is_none(),
        "an unwanted terminal sends nothing"
    );

    c.send(&MirrorFrame::Wants {
        terminals: vec![id],
    });
    wait_until("wants applied", Duration::from_secs(3), || {
        host.mirror_wants().contains(&id)
    });
    host.publish_screen(snapshot(id, 2, ["ab", ""]));
    match c.wait_for(Duration::from_secs(3), is_screen) {
        Some(MirrorFrame::Screen { full, rows, .. }) => {
            assert!(full);
            assert_eq!(rows.len(), 2);
        }
        other => panic!("expected a full Screen, got {other:?}"),
    }

    host.publish_screen(snapshot(id, 3, ["ab", "x"]));
    match c.wait_for(Duration::from_secs(3), is_screen) {
        Some(MirrorFrame::Screen { full, rows, .. }) => {
            assert!(!full);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].0, 1);
        }
        other => panic!("expected a diff Screen, got {other:?}"),
    }
}

#[test]
fn a_late_wants_from_a_second_subscriber_gets_the_cached_screen() {
    let (mut host, _) = host();
    let id = join_terminal(&mut host, true);
    let is_screen = |f: &MirrorFrame| matches!(f, MirrorFrame::Screen { .. });
    let mut a = TestMirrorClient::connect(host.listener_port(), &key(), [7; 16]);
    wait_until("viewer A", Duration::from_secs(3), || host.viewers() == 1);
    a.send(&MirrorFrame::Wants {
        terminals: vec![id],
    });
    wait_until("A's wants", Duration::from_secs(3), || {
        host.mirror_wants().contains(&id)
    });
    host.publish_screen(snapshot(id, 1, ["ab", "cd"]));
    assert!(a.wait_for(Duration::from_secs(3), is_screen).is_some());

    // B joins later and wants the same terminal; nothing is published again.
    let mut b = TestMirrorClient::connect(host.listener_port(), &key(), [8; 16]);
    wait_until("viewer B", Duration::from_secs(3), || host.viewers() == 2);
    b.send(&MirrorFrame::Wants {
        terminals: vec![id],
    });
    match b.wait_for(Duration::from_secs(2), is_screen) {
        Some(MirrorFrame::Screen {
            terminal,
            full,
            rows,
            ..
        }) => {
            assert_eq!(terminal, id);
            assert!(full);
            assert_eq!(rows.len(), 2);
        }
        other => panic!("expected the cached full Screen, got {other:?}"),
    }
}

/// #87 defence in depth: a terminal joined with `--no-screen` is never sent,
/// whoever asks and whatever the caller publishes.
#[test]
fn a_no_screen_terminal_never_reaches_a_subscriber_even_if_published() {
    let (mut host, _) = host();
    let id = join_terminal(&mut host, false);
    let mut c = TestMirrorClient::connect(host.listener_port(), &key(), [7; 16]);
    wait_until("one viewer", Duration::from_secs(3), || host.viewers() == 1);
    let mut private = state(id);
    private.shares_screen = false;
    host.publish_terminals(vec![private], Vec::new());
    c.send(&MirrorFrame::Wants {
        terminals: vec![id],
    });
    host.publish_screen(snapshot(id, 1, ["ab", "cd"]));
    host.publish_screen(snapshot(id, 2, ["ab", "xx"]));
    let end = Instant::now() + Duration::from_secs(1);
    let mut saw_terminals = false;
    while let Some(f) = c.recv_timeout(end.saturating_duration_since(Instant::now())) {
        match f {
            MirrorFrame::Screen { .. } => panic!("a no-screen terminal was sent: {f:?}"),
            MirrorFrame::Terminals { all } => {
                assert!(all.iter().all(|t| !t.shares_screen));
                saw_terminals = true;
            }
            _ => {}
        }
    }
    assert!(
        saw_terminals,
        "the Terminals frame shows shares_screen false"
    );
    assert!(!host.mirror_wants().contains(&id));

    // The late-Wants replay of the cached screen is filtered as well.
    let mut late = TestMirrorClient::connect(host.listener_port(), &key(), [8; 16]);
    wait_until("two viewers", Duration::from_secs(3), || {
        host.viewers() == 2
    });
    late.send(&MirrorFrame::Wants {
        terminals: vec![id],
    });
    assert!(
        late.wait_for(Duration::from_secs(1), |f| matches!(
            f,
            MirrorFrame::Screen { .. }
        ))
        .is_none()
    );
}

#[test]
fn a_second_connection_from_the_same_instance_replaces_the_first() {
    let (host, _) = host();
    let mut first = TestMirrorClient::connect(host.listener_port(), &key(), [5; 16]);
    wait_until("first viewer", Duration::from_secs(3), || {
        host.viewers() == 1
    });
    let mut second = TestMirrorClient::connect(host.listener_port(), &key(), [5; 16]);
    assert!(matches!(
        second.recv_timeout(Duration::from_secs(3)),
        Some(MirrorFrame::Hello { .. })
    ));
    // Drain what the first got before it was closed; then it must end.
    let end = Instant::now() + Duration::from_secs(3);
    while first.recv_timeout(Duration::from_millis(200)).is_some() {
        assert!(Instant::now() < end, "the first connection stays open");
    }
    assert!(first.recv_timeout(Duration::from_millis(500)).is_none());
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(host.viewers(), 1);
}

#[test]
fn the_33rd_mirror_peer_is_refused_and_message_peers_are_unaffected() {
    let (host, _) = host();
    let mut clients: Vec<TestMirrorClient> = (0..32u8)
        .map(|i| TestMirrorClient::connect(host.listener_port(), &key(), [i + 1; 16]))
        .collect();
    wait_until("32 viewers", Duration::from_secs(15), || {
        host.viewers() == 32
    });
    let mut extra = TestMirrorClient::connect(host.listener_port(), &key(), [99; 16]);
    assert!(
        extra.recv_timeout(Duration::from_secs(2)).is_none(),
        "the 33rd peer is closed before any frame"
    );
    assert_eq!(host.viewers(), 32);

    let addr: std::net::SocketAddrV4 = format!("127.0.0.1:{}", host.listener_port())
        .parse()
        .unwrap();
    let payload = MessagePayload::new(
        "PEER",
        Some("0b3f2c1a-1111-4aaa-8bbb-000000000001".into()),
        None,
        "still works",
    );
    let key = key();
    let kit = SendKit::new();
    let env = kit.env(&key, [0xAB; 16], 0);
    assert_eq!(
        send_to(
            &Destination::at(addr, host.instance()),
            &env,
            &payload,
            Duration::from_secs(3)
        ),
        SendOutcome::Written
    );
    wait_until("the message", Duration::from_secs(3), || {
        !host.drain_incoming().is_empty()
    });
    for c in &mut clients {
        assert!(matches!(
            c.recv_timeout(Duration::from_secs(1)),
            Some(MirrorFrame::Hello { .. })
        ));
    }
}

#[test]
fn the_mirror_cap_holds_under_concurrent_accepts() {
    // 28 instances are served one after the other; then eight new ones connect together for the last four slots.
    // This shows the cap holding at the edge; it does not by itself catch a split check and insert in `reserve`
    // (debug-build handshakes spread the reservations apart), which `mirror_publish_slots_tests` pins deterministically.
    let (host, _) = host();
    let port = host.listener_port();
    // The key is made once: deriving it costs far more than the race, and doing it after the barrier would spread
    // the connects out.
    let key = key();
    let mut clients: Vec<TestMirrorClient> = (0..28u8)
        .map(|i| TestMirrorClient::connect(port, &key, [i + 1; 16]))
        .collect();
    wait_until("28 viewers", Duration::from_secs(20), || {
        host.viewers() == 28
    });
    let barrier = Arc::new(std::sync::Barrier::new(8));
    let threads: Vec<_> = (0..8u8)
        .map(|i| {
            let (barrier, key) = (barrier.clone(), key.clone());
            std::thread::spawn(move || {
                barrier.wait();
                TestMirrorClient::connect(port, &key, [100 + i; 16])
            })
        })
        .collect();
    let mut racers: Vec<TestMirrorClient> =
        threads.into_iter().map(|t| t.join().unwrap()).collect();
    let mut served = 0;
    for c in &mut racers {
        // Served means the first list arrived: the slot is committed only after the Hello and that list are out.
        if c.wait_for(Duration::from_secs(3), |f| {
            matches!(
                f,
                MirrorFrame::Terminals { .. } | MirrorFrame::TerminalsV2 { .. }
            )
        })
        .is_some()
        {
            served += 1;
        }
    }
    assert_eq!(served, 4, "exactly the four free slots are served");
    wait_until("32 viewers", Duration::from_secs(3), || {
        host.viewers() == 32
    });
    wait_until(
        "the other four to be closed",
        Duration::from_secs(5),
        || racers.iter().filter(|c| c.is_closed()).count() == 4,
    );
    clients.clear();
}

#[test]
fn a_silent_subscriber_is_dropped_after_mirror_stale() {
    let (host, _) = host();
    // The test client never sends a Heartbeat on its own.
    let _c = TestMirrorClient::connect(host.listener_port(), &key(), [3; 16]);
    wait_until("one viewer", Duration::from_secs(3), || host.viewers() == 1);
    wait_until("the stale drop", Duration::from_secs(20), || {
        host.viewers() == 0
    });
}

/// A screen whose every row differs from the previous generation's, so each
/// frame is a full-size diff (about 100 KB).
fn big_snapshot(id: [u8; 16], generation: u64) -> Arc<ScreenSnapshot> {
    const COLS: u16 = 200;
    const LINES: u16 = 50;
    let ch = char::from(b'a' + (generation % 26) as u8);
    let rows = (0..LINES)
        .map(|_| {
            let mut r = Row::blank(COLS);
            for c in r.cells.iter_mut() {
                *c = Cell::new(ch);
            }
            r
        })
        .collect();
    Arc::new(ScreenSnapshot {
        id,
        generation,
        cols: COLS,
        lines: LINES,
        rows,
        cursor: WireCursor {
            col: 0,
            row: 0,
            visible: true,
            style: 0,
        },
    })
}

/// #87 D15: under backpressure screens are latest-wins, not a FIFO backlog.
#[test]
fn a_backed_up_subscriber_gets_only_the_newest_screens_after_it_resumes() {
    let (mut host, _) = host();
    let id = join_terminal(&mut host, true);
    let mut c = TestMirrorClient::connect(host.listener_port(), &key(), [7; 16]);
    wait_until("one viewer", Duration::from_secs(3), || host.viewers() == 1);
    c.send(&MirrorFrame::Wants {
        terminals: vec![id],
    });
    wait_until("wants applied", Duration::from_secs(3), || {
        host.mirror_wants().contains(&id)
    });
    let is_screen = |f: &MirrorFrame| matches!(f, MirrorFrame::Screen { .. });
    host.publish_screen(big_snapshot(id, 0));
    assert!(c.wait_for(Duration::from_secs(3), is_screen).is_some());

    c.pause_reading(true);
    std::thread::sleep(Duration::from_millis(50));
    for generation in 1..=50 {
        host.publish_screen(big_snapshot(id, generation));
    }
    std::thread::sleep(Duration::from_millis(300));
    c.pause_reading(false);

    // Collect until the newest screen arrives: under a loaded full run the writer can pause for over a second
    // between two frames, which is no backlog (the queue holds all 50), so only an overall deadline ends the wait.
    let mut generations = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while generations.last() != Some(&50) && Instant::now() < deadline {
        let left = deadline.saturating_duration_since(Instant::now());
        if let Some(MirrorFrame::Screen { generation, .. }) = c.wait_for(left, is_screen) {
            generations.push(generation);
        }
    }
    // A stale screen that would still follow the newest one must also show up in the length check below.
    while let Some(f) = c.wait_for(Duration::from_millis(300), is_screen) {
        if let MirrorFrame::Screen { generation, .. } = f {
            generations.push(generation);
        }
    }
    assert_eq!(
        generations.last(),
        Some(&50),
        "the newest screen arrives: {generations:?}"
    );
    assert!(
        generations.len() <= 6,
        "stale screens piled up: {generations:?}"
    );
}

/// #87 I1: a host that shuts down tells its subscribers its list is empty
/// before the connection ends.
#[test]
fn dropping_the_host_sends_an_empty_terminal_list_before_closing() {
    let (mut host, _) = host();
    let id = join_terminal(&mut host, true);
    host.publish_terminals(vec![state(id)], Vec::new());
    let mut c = TestMirrorClient::connect(host.listener_port(), &key(), [7; 16]);
    wait_until("one viewer", Duration::from_secs(3), || host.viewers() == 1);
    let is_terminals = |f: &MirrorFrame| matches!(f, MirrorFrame::Terminals { .. });
    assert!(c.wait_for(Duration::from_secs(3), is_terminals).is_some());

    drop(host);
    match c.wait_for(Duration::from_secs(3), is_terminals) {
        Some(MirrorFrame::Terminals { all }) => assert!(all.is_empty(), "{all:?}"),
        other => panic!("expected an empty Terminals, got {other:?}"),
    }
    assert!(
        c.recv_timeout(Duration::from_secs(3)).is_none(),
        "the connection ends after the farewell"
    );
}

use noriba_gui::messaging::remote_input::IncomingInput;
use noriba_messaging::mirror::{InputAction, InputKey, InputOutcome};

fn input_frame(seq: u64, terminal: [u8; 16]) -> MirrorFrame {
    MirrorFrame::Input {
        seq,
        terminal,
        action: InputAction::Key(InputKey::Down),
    }
}

fn is_result(f: &MirrorFrame) -> bool {
    matches!(f, MirrorFrame::InputResult { .. })
}

/// Connects, wants `id` and waits until the host applied it.
fn wanting_client(host: &MessagingHost, id: [u8; 16], instance: u8) -> TestMirrorClient {
    let mut c = TestMirrorClient::connect_with_version(
        host.listener_port(),
        &key(),
        [instance; 16],
        "0.5.17",
    );
    c.send(&MirrorFrame::Wants {
        terminals: vec![id],
    });
    wait_until("wants applied", Duration::from_secs(3), || {
        host.mirror_wants().contains(&id)
    });
    c
}

#[test]
fn a_subscribers_claimed_host_name_is_cleaned_before_it_is_queued() {
    let (mut host, _) = host();
    let id = join_terminal(&mut host, true);
    let mut c = TestMirrorClient::connect_as_host(
        host.listener_port(),
        &key(),
        [8; 16],
        "0.5.17",
        &format!(
            "ev[31mil
{}",
            "x".repeat(200)
        ),
    );
    c.send(&MirrorFrame::Wants {
        terminals: vec![id],
    });
    wait_until("wants applied", Duration::from_secs(3), || {
        host.mirror_wants().contains(&id)
    });
    c.send(&input_frame(1, id));
    // #154: a new want wakes the UI thread too, so wait for the input itself.
    let mut got = Vec::new();
    wait_until("input queued", Duration::from_secs(3), || {
        got.extend(host.take_remote_inputs());
        !got.is_empty()
    });
    assert_eq!(got.len(), 1);
    assert!(got[0].host.starts_with("ev[31mil"), "{:?}", got[0].host);
    assert!(!got[0].host.chars().any(char::is_control));
    assert!(got[0].host.chars().count() <= 64);
}

#[test]
fn an_input_for_a_wanted_terminal_reaches_the_ui_queue_and_wakes() {
    let (mut host, wakes) = host();
    let id = join_terminal(&mut host, true);
    let mut c = wanting_client(&host, id, 7);
    let before = wakes.load(Ordering::SeqCst);
    c.send(&input_frame(1, id));
    // #154: a new want wakes the UI thread too, so wait for the input itself.
    let mut got = Vec::new();
    wait_until("input queued", Duration::from_secs(3), || {
        got.extend(host.take_remote_inputs());
        !got.is_empty()
    });
    assert!(
        wakes.load(Ordering::SeqCst) > before,
        "the input woke the UI thread"
    );
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].seq, 1);
    assert_eq!(got[0].host, "test");
    assert_eq!(got[0].terminal, id);
    assert_eq!(got[0].action, InputAction::Key(InputKey::Down));
    assert!(host.take_remote_inputs().is_empty());
}

#[test]
fn an_input_for_an_unwanted_terminal_is_answered_not_joined() {
    let (mut host, _) = host();
    let id = join_terminal(&mut host, true);
    let mut c = TestMirrorClient::connect(host.listener_port(), &key(), [7; 16]);
    wait_until("one viewer", Duration::from_secs(3), || host.viewers() == 1);
    c.send(&input_frame(1, id));
    match c.wait_for(Duration::from_secs(3), is_result) {
        Some(MirrorFrame::InputResult { seq, outcome }) => {
            assert_eq!((seq, outcome), (1, InputOutcome::NotJoined));
        }
        other => panic!("expected InputResult, got {other:?}"),
    }
    assert!(host.take_remote_inputs().is_empty());
}

#[test]
fn the_twenty_first_input_in_a_second_is_refused() {
    let (mut host, _) = host();
    let id = join_terminal(&mut host, true);
    let mut c = wanting_client(&host, id, 7);
    for seq in 1..=21 {
        c.send(&input_frame(seq, id));
    }
    match c.wait_for(Duration::from_secs(3), is_result) {
        Some(MirrorFrame::InputResult { seq, outcome }) => {
            assert_eq!((seq, outcome), (21, InputOutcome::Refused));
        }
        other => panic!("expected InputResult, got {other:?}"),
    }
    assert_eq!(host.take_remote_inputs().len(), 20);
}

#[test]
fn reply_remote_input_reaches_only_that_subscriber() {
    let (mut host, _) = host();
    let id = join_terminal(&mut host, true);
    let mut a = wanting_client(&host, id, 7);
    let mut b = wanting_client(&host, id, 8);
    a.send(&input_frame(5, id));
    // #154: registrations and new wants wake the UI thread too, so wait for the input itself.
    let mut got: Vec<IncomingInput> = Vec::new();
    wait_until("input queued", Duration::from_secs(3), || {
        got.extend(host.take_remote_inputs());
        !got.is_empty()
    });
    assert_eq!(got.len(), 1);
    host.reply_remote_input(got[0].subscriber, got[0].seq, InputOutcome::Delivered);
    match a.wait_for(Duration::from_secs(3), is_result) {
        Some(MirrorFrame::InputResult { seq, outcome }) => {
            assert_eq!((seq, outcome), (5, InputOutcome::Delivered));
        }
        other => panic!("expected InputResult, got {other:?}"),
    }
    assert!(b.wait_for(Duration::from_millis(500), is_result).is_none());
    // A subscriber that is gone is ignored.
    host.reply_remote_input(9999, 1, InputOutcome::Delivered);
}

#[test]
fn a_subscriber_that_sends_input_keeps_its_screen_stream() {
    let (mut host, _) = host();
    let id = join_terminal(&mut host, true);
    let mut c = wanting_client(&host, id, 7);
    c.send(&input_frame(1, id));
    // The reader has handled the Input before the screen is published.
    wait_until("input queued", Duration::from_secs(3), || {
        !host.take_remote_inputs().is_empty()
    });
    host.publish_screen(snapshot(id, 1, ["ab", ""]));
    assert!(
        c.wait_for(Duration::from_secs(3), |f| matches!(
            f,
            MirrorFrame::Screen { .. }
        ))
        .is_some(),
        "the Screen still arrives after an Input"
    );
    assert_eq!(host.viewers(), 1, "the connection is still open");
}

fn is_terminals_v2(f: &MirrorFrame) -> bool {
    matches!(f, MirrorFrame::TerminalsV2 { .. })
}

#[test]
fn a_subscriber_that_says_0_5_25_gets_terminals_v2_with_the_kinds() {
    let (mut host, _) = host();
    let id = join_terminal(&mut host, true);
    host.publish_terminals(vec![state(id)], vec![(id, WireWaitKind::Done)]);
    let mut c =
        TestMirrorClient::connect_with_version(host.listener_port(), &key(), [7; 16], "0.5.25");
    match c.wait_for(Duration::from_secs(3), is_terminals_v2) {
        Some(MirrorFrame::TerminalsV2 { all, kinds }) => {
            assert_eq!(all.len(), 1);
            assert_eq!(kinds, vec![(id, WireWaitKind::Done)]);
        }
        other => panic!("expected TerminalsV2, got {other:?}"),
    }
}

#[test]
fn an_old_subscriber_never_gets_terminals_v2() {
    let (mut host, _) = host();
    let id = join_terminal(&mut host, true);
    host.publish_terminals(vec![state(id)], vec![(id, WireWaitKind::Done)]);
    for version in ["test", "0.5.24"] {
        let mut c =
            TestMirrorClient::connect_with_version(host.listener_port(), &key(), [7; 16], version);
        assert!(
            c.wait_for(Duration::from_secs(3), |f| matches!(
                f,
                MirrorFrame::Terminals { .. }
            ))
            .is_some(),
            "{version}"
        );
        host.publish_terminals(vec![state(id)], vec![(id, WireWaitKind::Error)]);
        assert!(
            c.wait_for(Duration::from_secs(3), |f| matches!(
                f,
                MirrorFrame::Terminals { .. }
            ))
            .is_some(),
            "{version}"
        );
        // The frames received after the awaited Terminals contain no TerminalsV2 (a misread flag would also make that Terminals never arrive).
        let mut seen = Vec::new();
        while let Some(f) = c.recv_timeout(Duration::from_millis(300)) {
            seen.push(f);
        }
        assert!(!seen.iter().any(is_terminals_v2), "{version}: {seen:?}");
    }
}

#[test]
fn gone_drops_the_kind_from_the_replayed_list() {
    let (mut host, _) = host();
    let a = join_terminal(&mut host, true);
    let b = join_terminal(&mut host, true);
    host.publish_terminals(
        vec![state(a), state(b)],
        vec![(a, WireWaitKind::Done), (b, WireWaitKind::Question)],
    );
    host.publish_gone(a);
    let mut c =
        TestMirrorClient::connect_with_version(host.listener_port(), &key(), [8; 16], "0.5.25");
    match c.wait_for(Duration::from_secs(3), is_terminals_v2) {
        Some(MirrorFrame::TerminalsV2 { all, kinds }) => {
            assert_eq!(all.iter().map(|s| s.id).collect::<Vec<_>>(), vec![b]);
            assert_eq!(kinds, vec![(b, WireWaitKind::Question)]);
        }
        other => panic!("expected TerminalsV2, got {other:?}"),
    }
}

/// A subscriber whose `Hello` names another instance than its handshake authenticated is closed before it
/// is registered.
#[test]
fn a_hello_naming_another_instance_than_the_handshake_is_refused() {
    let (host, _) = host();
    let mut c = TestMirrorClient::connect_announcing(
        host.listener_port(),
        &key(),
        [7; 16],
        [8; 16],
        "test",
        "test",
    );
    std::thread::sleep(Duration::from_millis(500));
    // `viewers() == 0` is the real assertion. The no-terminal-list check below can hold vacuously (a
    // publisher answers a Hello only once it is registered), so it is kept as a secondary guard only.
    assert_eq!(host.viewers(), 0, "the mismatching peer is not registered");
    assert!(
        c.wait_for(Duration::from_secs(2), |f| matches!(
            f,
            MirrorFrame::Terminals { .. } | MirrorFrame::TerminalsV2 { .. }
        ))
        .is_none(),
        "it is sent no terminal list"
    );
}

/// #357 Task 26 (spec 5.7): an input carries the credential epoch of the connection it arrived on.
#[test]
fn an_input_is_stamped_with_the_epoch_of_its_connection() {
    // A host that starts in the project's third epoch: the stamp is not the default value 0, so removing the
    // stamping (or stamping a constant) fails.
    let mut parts = HostParts::many_sessions();
    parts.guard.advance_epoch();
    parts.guard.advance_epoch();
    // The cutover hands the new host a handle pinned to the epoch it starts in.
    parts.guard = parts.guard.for_host();
    let mut host = MessagingHost::new_with_discovery(
        PROJECT,
        zeroize::Zeroizing::new(PASSCODE.to_string()),
        Arc::new(|| {}),
        DiscoveryService::disabled(),
        parts,
    )
    .expect("messaging host");
    assert_eq!(host.guard().epoch(), 2, "the host belongs to epoch 2");
    let id = join_terminal(&mut host, true);
    let mut c = wanting_client(&host, id, 7);
    c.send(&input_frame(1, id));
    let mut got = Vec::new();
    wait_until("input queued", Duration::from_secs(3), || {
        got.extend(host.take_remote_inputs());
        !got.is_empty()
    });
    assert_eq!(got[0].epoch, 2);
}

/// #357 Task 26 (spec 5.7): a frame that is read after the project's epoch moved on, before the cutover's shutdown
/// reaches the transport, is not queued for the UI thread: it is refused and counted.
#[test]
fn an_input_read_after_the_epoch_moved_on_is_refused_counted_and_never_queued() {
    let (mut host, _) = host();
    let id = join_terminal(&mut host, true);
    let mut c = wanting_client(&host, id, 7);
    // The epoch ends, but the transport has not been cut over yet (the window the check is for).
    host.guard().advance_epoch();
    c.send(&input_frame(1, id));
    match c.wait_for(Duration::from_secs(3), is_result) {
        Some(MirrorFrame::InputResult { seq, outcome }) => {
            assert_eq!((seq, outcome), (1, InputOutcome::Refused));
        }
        other => panic!("expected InputResult, got {other:?}"),
    }
    assert!(host.take_remote_inputs().is_empty());
    assert_eq!(host.guard().status().epoch_discards, 1);
}

/// Spec 5.7 and carry-over 2: a handshake that reads its epoch after the project's epoch moved on still stamps its
/// session, and the ticket made from it, with the epoch of its own host. The lease was taken before the cutover.
#[test]
fn a_handshake_started_after_the_epoch_moved_on_stamps_the_hosts_own_epoch() {
    use noriba_gui::messaging::guard::{ProjectGuard, SystemClock};
    let (host, _) = host();
    let project = ProjectGuard::new(Arc::new(SystemClock));
    let pinned = project.for_host();
    let lease = pinned.try_send_lease().expect("a send budget");
    project.advance_epoch();
    assert!(pinned.is_stale());
    let mut c =
        TestMirrorClient::connect_pinned(host.listener_port(), &key(), [7; 16], lease, &pinned);
    let ticket = c.take_ticket().expect("a mirror handshake makes a ticket");
    assert_eq!(ticket.epoch, pinned.epoch(), "the host's own epoch");
    assert_ne!(ticket.epoch, project.epoch(), "never the live one");
    // The live guard refuses it. It has an own instance, so the refusal is the epoch's and not a missing owner's.
    project.set_own_instance([0x0F; 16]);
    let peer = ticket.peer;
    let stale = noriba_messaging::handshake::PendingTicket {
        id: ticket.id,
        secret: ticket.secret.clone(),
        peer: ticket.peer,
        epoch: ticket.epoch,
    };
    project.install_ticket(ticket);
    assert!(!project.has_tickets(&peer));
    // Control: the same ticket stamped with the live epoch does install.
    project.install_ticket(noriba_messaging::handshake::PendingTicket {
        epoch: project.epoch(),
        ..stale
    });
    assert!(project.has_tickets(&peer));
}
