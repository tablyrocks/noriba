//! `MessagingHost` threading contract (v0.5.4 Gate 2 review, C2 / C3): the
//! listener wakes the app when a message arrives, and discovery / delivery
//! never run on the caller's thread and always answer inside the IPC reply
//! budget. Every host here binds its own port-0 listener and uses a disabled
//! discovery service, so nothing leaves the machine.

use std::net::SocketAddr;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use noriba_gui::messaging::{LIST_DISCOVERY_WAIT, MessagingHost, NetJob, discovery_wait};
use noriba_gui::viewer::ipc::REPLY_TIMEOUT;
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::discovery::DiscoveryService;
use noriba_messaging::net::{NotSentReason, SendOutcome};
use noriba_messaging::protocol::MessagePayload;

#[path = "support/messaging_host_common.rs"]
mod common;
use common::*;

#[test]
fn an_incoming_message_is_queued_and_wakes_the_app() {
    let (host, wakes) = host();
    let key = MasterKey::derive(PROJECT, PASSCODE);
    let mut payload = MessagePayload::new("PEER", Some(A.into()), None, "echo hi");
    payload.sender_term = Some("sender-1".into());
    payload.sender_role = Some("dev".into());
    assert_eq!(send(&host, &key, &payload), SendOutcome::Written);

    let deadline = Instant::now() + Duration::from_secs(3);
    let mut got = Vec::new();
    while got.is_empty() && Instant::now() < deadline {
        got = host.drain_incoming();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(got.len(), 1, "one message queued");
    assert_eq!(got[0].content, "echo hi");
    assert_eq!(got[0].sender_host, "PEER");
    assert_eq!(got[0].sender_term.as_deref(), Some("sender-1"));
    assert_eq!(got[0].sender_role.as_deref(), Some("dev"));
    assert!(
        wakes.load(Ordering::SeqCst) >= 1,
        "the listener must wake the app so Phase A drains the queue"
    );
}

#[test]
fn a_peer_with_the_wrong_key_queues_nothing_and_does_not_wake() {
    let (host, wakes) = host();
    let wrong = MasterKey::derive(PROJECT, "wrong passcode");
    let payload = MessagePayload::new("EVIL", None, Some("dev".into()), "rm -rf ~");
    assert!(matches!(
        send(&host, &wrong, &payload),
        SendOutcome::NotSent(NotSentReason::Handshake(_))
    ));

    std::thread::sleep(Duration::from_millis(200));
    assert!(host.drain_incoming().is_empty());
    assert_eq!(wakes.load(Ordering::SeqCst), 0);
}

#[test]
fn submit_returns_at_once_and_the_reply_arrives_later() {
    let (host, _) = host();
    let (tx, rx) = mpsc::channel();

    let started = Instant::now();
    host.submit(
        NetJob::List {
            role_filter: None,
            same_noriba: Vec::new(),
        },
        Box::new(move |resp| {
            let _ = tx.send(resp);
        }),
    );
    assert!(
        started.elapsed() < Duration::from_millis(200),
        "submit must not block on discovery"
    );

    let resp = rx
        .recv_timeout(REPLY_TIMEOUT)
        .expect("the list job answers within the IPC budget");
    assert!(resp.ok, "{:?}", resp.error);
    let table = resp.data.expect("table");
    assert!(table.starts_with("ID"), "header line, got: {table}");
}

#[test]
fn send_with_a_huge_wait_is_clamped_and_fails_fast_without_peers() {
    let (host, _) = host();
    let (tx, rx) = mpsc::channel();

    let started = Instant::now();
    host.submit(
        NetJob::Send {
            sender_term: None,
            sender_role: None,
            target_id: Some("nobody".into()),
            target_role: None,
            message: "ls".into(),
            no_enter: false,
            all: false,
            wait_secs: Some(60),
            same_noriba: Vec::new(),
            accepted_at: Instant::now(),
        },
        Box::new(move |resp| {
            let _ = tx.send(resp);
        }),
    );
    assert!(started.elapsed() < Duration::from_millis(200));

    let resp = rx
        .recv_timeout(REPLY_TIMEOUT)
        .expect("a send with no peers answers inside the IPC budget");
    assert!(!resp.ok);
    assert!(
        resp.error
            .as_deref()
            .unwrap_or("")
            .contains("no matching destination"),
        "{:?}",
        resp.error
    );
}

#[test]
fn discovery_wait_is_clamped_into_the_ipc_budget() {
    assert_eq!(discovery_wait(None), Duration::from_secs(2));
    assert_eq!(discovery_wait(Some(0)), Duration::from_secs(1));
    assert_eq!(discovery_wait(Some(3)), Duration::from_secs(3));
    assert_eq!(discovery_wait(Some(60)), Duration::from_secs(3));
    assert!(discovery_wait(Some(60)) + Duration::from_millis(1500) < REPLY_TIMEOUT);
}

// --- delivery to a plan of destinations ---
// The choice of destinations from the directory (ids, prefixes, roles, `--all`) is tested on
// `select_destinations` in `messaging/net_send_select_tests.rs`; what an attempt at one destination does is in
// `messaging/net_send_tests.rs`.

use noriba_gui::messaging::{Destination, deliver_plan};

const B: &str = "0b3f2c1a-2222-4aaa-8bbb-000000000002";

/// A plan stops at the first destination whose connection authenticates and takes the frame, so a stale row
/// nobody answers at is skipped and the message still lands in exactly one terminal; `--all` delivers to every
/// reachable one and counts them.
#[test]
fn deliver_plan_stops_at_the_first_destination_that_takes_the_frame_unless_all() {
    let (first, first_wakes) = host();
    let (second, second_wakes) = host();
    let key = MasterKey::derive(PROJECT, PASSCODE);
    let closed = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap()
    };
    let at = |addr: SocketAddr, instance: [u8; 16]| dest(addr, instance);
    let port_of = |h: &MessagingHost| -> SocketAddr {
        format!("127.0.0.1:{}", h.listener_port()).parse().unwrap()
    };
    let payload_to = |id: &str| MessagePayload {
        v: noriba_messaging::protocol::WIRE_VERSION,
        sender_host: "ME".into(),
        sender_term: None,
        sender_role: None,
        target_id: Some(id.into()),
        target_role: Some("dev".into()),
        content: "one".into(),
        no_enter: false,
    };
    let plan: Vec<(Destination, MessagePayload)> = vec![
        (at(closed, [0xEE; 16]), payload_to("forged")),
        (at(port_of(&first), first.instance()), payload_to(A)),
        (at(port_of(&second), second.instance()), payload_to(B)),
    ];

    assert_eq!(
        deliver_plan(&plan, &env(&kit(), &key), Duration::from_secs(5), false).written(),
        1
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    while first.drain_incoming().is_empty() {
        assert!(Instant::now() < deadline, "the first reachable peer got it");
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        second.drain_incoming().is_empty(),
        "the second peer got nothing"
    );
    assert_eq!(first_wakes.load(Ordering::SeqCst), 1);
    assert_eq!(second_wakes.load(Ordering::SeqCst), 0);

    // `--all` delivers to everyone reachable and counts them.
    assert_eq!(
        deliver_plan(&plan, &env(&kit(), &key), Duration::from_secs(5), true).written(),
        2
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    while second.drain_incoming().is_empty() {
        assert!(
            Instant::now() < deadline,
            "the second peer got it under --all"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Gate 2 re-review F: every host drop happens on the UI thread (rename,
/// passcode change, delete, exit). It must not wait for the worker's current
/// job: the worker is told to stop, the queue is closed, and the reply of
/// the job in flight still reaches its caller from the worker thread.
#[test]
fn dropping_a_host_with_a_job_in_flight_returns_at_once_and_the_job_still_answers() {
    let (wake, _) = counting_wake();
    let discovery = DiscoveryService::new().expect("mDNS daemon");
    let host = MessagingHost::new_for_test("drop-latency-project", PASSCODE, wake, discovery)
        .expect("messaging host");
    let (tx, rx) = mpsc::channel();
    host.submit(
        NetJob::Send {
            sender_term: None,
            sender_role: None,
            target_id: None,
            target_role: Some("nobody-has-this-role".into()),
            message: "x".into(),
            no_enter: false,
            all: false,
            wait_secs: Some(3),
            same_noriba: Vec::new(),
            accepted_at: Instant::now(),
        },
        Box::new(move |resp| {
            let _ = tx.send(resp);
        }),
    );
    // Let the worker pick the job up and start browsing.
    std::thread::sleep(Duration::from_millis(300));

    let started = Instant::now();
    drop(host);
    let drop_took = started.elapsed();
    assert!(
        drop_took < Duration::from_millis(500),
        "drop blocked the UI thread for {drop_took:?}"
    );

    // The directory wait is cut short by the shutdown flag rather than sitting out
    // its 3 s, and the caller still gets an answer.
    let resp = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("the job in flight still answers after the drop");
    assert!(!resp.ok, "{resp:?}");
}

// --- content sanitising (security review of C6) ---

use noriba_gui::messaging::sanitize_content;

#[test]
fn sanitize_content_drops_escape_and_control_characters_but_keeps_text_layout() {
    assert_eq!(sanitize_content("a\tb\nc\r\n"), "a\tb\nc\r\n");
    assert_eq!(
        sanitize_content("echo a\x1b[201~\necho b"),
        "echo a[201~\necho b"
    );
    assert_eq!(sanitize_content("\x07bell\x00\x7f"), "bell");
    assert_eq!(sanitize_content("c1 \u{9b}31m csi"), "c1 31m csi");
    assert_eq!(sanitize_content("日本語 ✓"), "日本語 ✓");
    assert_eq!(sanitize_content(""), "");
}

/// #42: a bidi control or a zero-width character makes a pasted command line
/// look different from what runs, so none of them reaches the PTY.
#[test]
fn sanitize_content_drops_bidi_and_zero_width_format_characters() {
    assert_eq!(
        sanitize_content("echo \u{202e}dlrow\u{202c} hi"),
        "echo dlrow hi"
    );
    for c in [
        '\u{061c}',
        '\u{180e}',
        '\u{200b}',
        '\u{200c}',
        '\u{200d}',
        '\u{200e}',
        '\u{200f}',
        '\u{2028}',
        '\u{2029}',
        '\u{202a}',
        '\u{202e}',
        '\u{2060}',
        '\u{2064}',
        '\u{2066}',
        '\u{2069}',
        '\u{feff}',
        '\u{fff9}',
        '\u{fffb}',
        '\u{e0001}',
        '\u{e007f}',
    ] {
        assert_eq!(
            sanitize_content(&format!("a{c}b")),
            "ab",
            "U+{:04X}",
            c as u32
        );
    }
    // Text layout and visible non-ASCII text still pass.
    assert_eq!(sanitize_content("日本語\t✓\r\n"), "日本語\t✓\r\n");
}

use noriba_gui::messaging::{ListRow, format_peer_table};

fn list_row(id: &str, role: &str, host: &str) -> ListRow {
    ListRow {
        id: id.into(),
        role: role.into(),
        host: host.into(),
        port: 4000,
        shadowed: false,
    }
}

/// Gate 2 re-review C: the table goes through `noriba-cli` to the operator's
/// terminal, and its cells can carry peer-supplied text. A row built without
/// any earlier cleaning (as here) is cleaned when printed, and a 36-char UUID
/// gets a column of its own width.
#[test]
fn the_peer_table_strips_control_characters_and_fits_a_full_uuid() {
    let table = format_peer_table(&[
        list_row(A, "wor\x1b]0;owned\x07ker", "mac\u{9b}31m"),
        list_row(B, "manager", "other"),
    ]);
    assert!(
        !table
            .chars()
            .any(|c| c != '\n' && (c.is_control() || ('\u{80}'..='\u{9f}').contains(&c))),
        "{table:?}"
    );
    assert!(table.contains("wor]0;ownedker"), "{table}");
    let rows: Vec<&str> = table.lines().collect();
    assert_eq!(rows.len(), 4);
    // Every data row starts with the full id followed by a space; the ROLE
    // column of both rows starts at the same offset.
    assert!(rows[2].starts_with(&format!("{A} ")));
    assert!(rows[3].starts_with(&format!("{B} ")));
    assert_eq!(rows[2].find("wor]0;ownedker"), rows[3].find("manager"));
    assert_eq!(rows[0].find("ROLE"), rows[3].find("manager"));
}

use noriba_gui::messaging::strip_paste_close;

#[test]
fn strip_paste_close_removes_nested_and_eight_bit_forms_until_none_is_left() {
    assert_eq!(strip_paste_close("a\x1b[201~b"), "ab");
    // Removing the inner sequence must not reassemble an outer one.
    assert_eq!(strip_paste_close("\x1b[20\x1b[201~1~"), "");
    assert_eq!(strip_paste_close("x\x1b[20\x1b[20\x1b[201~1~1~y"), "xy");
    // The 8-bit CSI spelling of the same sequence.
    assert_eq!(strip_paste_close("a\u{9b}201~b"), "ab");
    assert_eq!(strip_paste_close("\x1b[20\u{9b}201~1~"), "");
    assert_eq!(
        strip_paste_close("plain\n\x1b[200~ok"),
        "plain\n\x1b[200~ok"
    );
}

// --- header label composition (v0.5.4 Gate 2 review, Important: attention regression) ---

use noriba_gallery::widgets::{BadgeKind, LabelPart, StatusDot, StatusLabel, StatusTone};
use noriba_gui::messaging::{TerminalMessagingInfo, header_status_label};

fn info(role: &str, auto_enter: bool) -> TerminalMessagingInfo {
    TerminalMessagingInfo {
        role: role.into(),
        desc: None,
        auto_enter,
        raw: false,
        mdns_instance: None,
        share_screen: true,
    }
}

#[test]
fn header_status_label_keeps_the_session_label_first_and_appends_the_role() {
    assert_eq!(header_status_label(None, None), None);
    let waiting = StatusLabel::with_dot(
        StatusDot::Waiting,
        "Waiting for input — 3m",
        StatusTone::Waiting,
    );
    assert_eq!(
        header_status_label(Some(waiting.clone()), None),
        Some(waiting.clone())
    );
    let both = header_status_label(Some(waiting), Some(&info("worker", false))).unwrap();
    assert_eq!(both.text(), "Waiting for input — 3m · worker");
    assert_eq!(
        both.parts[2..],
        [
            LabelPart::Text(" · ".into()),
            LabelPart::Mark(BadgeKind::MsgManual),
            LabelPart::Text("worker".into()),
        ]
    );
    assert_eq!(both.tone, StatusTone::Waiting);
    let alone = header_status_label(None, Some(&info("worker", true))).unwrap();
    assert_eq!(alone.text(), "worker");
    assert_eq!(alone.parts[0], LabelPart::Mark(BadgeKind::MsgAutoEnter));
    assert_eq!(alone.tone, StatusTone::Running);
    assert_eq!(info("x", true).badge_kind(), BadgeKind::MsgAutoEnter);
    assert_eq!(info("x", false).badge_kind(), BadgeKind::MsgManual);
}

// --- msg list / send answer from the authenticated directory ---

use noriba_messaging::peers::PeerEvent;

fn run_job(host: &MessagingHost, job: NetJob) -> noriba_viewer::protocol::IpcResponse {
    let (tx, rx) = mpsc::channel();
    host.submit(
        job,
        Box::new(move |resp| {
            let _ = tx.send(resp);
        }),
    );
    rx.recv_timeout(REPLY_TIMEOUT).expect("the job answers")
}

/// An mDNS record as a forger on the LAN could publish it.
fn forged_record(id: &str, role: &str) -> noriba_messaging::discovery::DiscoveredPeer {
    noriba_messaging::discovery::DiscoveredPeer {
        instance_name: format!("{id}_4000._noriba._tcp.local."),
        project_tag: "h".into(),
        terminal_id: id.into(),
        role: role.into(),
        host: "HOST".into(),
        desc: None,
        port: 4000,
        addresses: vec!["127.0.0.1".parse().unwrap()],
    }
}

fn uuid_bytes(id: &str) -> [u8; 16] {
    *uuid::Uuid::parse_str(id).unwrap().as_bytes()
}

/// Where a row of the sender's directory for `receiver` points: the receiver's loopback listener and the
/// receiver's own instance (the sender expects it there).
struct RowAt {
    dir: std::sync::Arc<noriba_gui::messaging::directory::Directory>,
    instance: [u8; 16],
    addr: std::net::SocketAddrV4,
}

fn row_at(sender: &MessagingHost, receiver: &MessagingHost) -> RowAt {
    RowAt {
        dir: sender.directory().clone(),
        instance: receiver.instance(),
        addr: std::net::SocketAddrV4::new([127, 0, 0, 1].into(), receiver.listener_port()),
    }
}

impl RowAt {
    /// The terminal `id` with `role` joins the directory; `live` false leaves the row stale.
    fn add(&self, id: &str, role: &str, live: bool) {
        let session = self
            .dir
            .claim(self.instance, self.addr, "another-host")
            .unwrap();
        assert!(self.dir.set_terminals(
            self.instance,
            session,
            vec![(uuid_bytes(id), role.into())]
        ));
        if !live {
            self.dir.end(self.instance, session);
        }
    }
}

fn list_job() -> NetJob {
    NetJob::List {
        role_filter: None,
        same_noriba: Vec::new(),
    }
}

fn send_by_id(id: &str, wait_secs: Option<u64>) -> NetJob {
    NetJob::Send {
        sender_term: None,
        sender_role: None,
        target_id: Some(id.into()),
        target_role: None,
        message: "echo hi".into(),
        no_enter: false,
        all: false,
        wait_secs,
        same_noriba: Vec::new(),
        accepted_at: Instant::now(),
    }
}

#[test]
fn list_answers_from_the_directory_without_waiting() {
    // Task 23a: the premise of the old test (rows from the mDNS peer table) no longer holds. `msg list`
    // answers from the authenticated directory, and a forged mDNS record never adds a row.
    let (host, _) = host();
    host.peers()
        .apply(PeerEvent::Resolved(forged_record(A, "forged")));
    let dir = host.directory();
    let session = dir
        .claim([7; 16], "192.168.1.7:4007".parse().unwrap(), "PEER")
        .unwrap();
    assert!(dir.set_terminals([7; 16], session, vec![([0x42; 16], "worker".into())]));

    let started = Instant::now();
    let resp = run_job(&host, list_job());
    assert!(
        started.elapsed() < LIST_DISCOVERY_WAIT,
        "a directory with another PC is answered without the discovery wait, took {:?}",
        started.elapsed()
    );
    assert!(resp.ok, "{:?}", resp.error);
    let table = resp.data.expect("table");
    assert!(
        table.contains("worker") && table.contains("PEER"),
        "{table}"
    );
    assert!(!table.contains("forged") && !table.contains(A), "{table}");
}

#[test]
fn an_empty_directory_with_no_candidate_makes_list_answer_at_once() {
    // Task 23a: the discovery wait is for a connecting candidate only (spec 5.4), not for an empty table.
    let (host, _) = host();
    let started = Instant::now();
    let resp = run_job(&host, list_job());
    let took = started.elapsed();
    assert!(resp.ok, "{:?}", resp.error);
    assert!(
        took < LIST_DISCOVERY_WAIT,
        "nothing to wait for, took {took:?}"
    );
    let table = resp.data.expect("table");
    assert_eq!(table.lines().skip(2).count(), 0, "{table}");
}

#[test]
fn send_waits_for_the_directory_to_fill_then_delivers() {
    let (sender, _) = host();
    let (receiver, _) = host();
    let row = row_at(&sender, &receiver);
    let filler = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        row.add(A, "worker", true);
    });

    let started = Instant::now();
    let resp = run_job(&sender, send_by_id(A, None));
    filler.join().unwrap();
    assert!(resp.ok, "{:?}", resp.error);
    assert_eq!(
        resp.data.as_deref(),
        Some("Message delivered to 1 terminal(s)")
    );
    assert!(
        started.elapsed() >= Duration::from_millis(300) && started.elapsed() < discovery_wait(None),
        "delivered once the record arrived, took {:?}",
        started.elapsed()
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut got = Vec::new();
    while got.is_empty() && Instant::now() < deadline {
        got = receiver.drain_incoming();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].content, "echo hi");
}

#[test]
fn send_all_waits_the_whole_window_and_reaches_a_late_peer() {
    let (sender, _) = host();
    let (first, _) = host();
    let (second, _) = host();
    let (a, b) = (row_at(&sender, &first), row_at(&sender, &second));
    let filler = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        a.add(A, "worker", true);
        std::thread::sleep(Duration::from_millis(300));
        b.add(B, "worker", true);
    });

    let started = Instant::now();
    let resp = run_job(
        &sender,
        NetJob::Send {
            sender_term: None,
            sender_role: None,
            target_id: None,
            target_role: None,
            message: "echo all".into(),
            no_enter: false,
            all: true,
            wait_secs: Some(1),
            same_noriba: Vec::new(),
            accepted_at: Instant::now(),
        },
    );
    filler.join().unwrap();
    assert!(resp.ok, "{:?}", resp.error);
    assert_eq!(
        resp.data.as_deref(),
        Some("Message delivered to 2 terminal(s)")
    );
    assert!(
        started.elapsed() >= Duration::from_millis(950),
        "--all sits out the whole window, took {:?}",
        started.elapsed()
    );
    for receiver in [&first, &second] {
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut got = Vec::new();
        while got.is_empty() && Instant::now() < deadline {
            got = receiver.drain_incoming();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].content, "echo all");
    }
}

#[test]
fn a_role_send_passes_a_stale_peer_and_reaches_a_live_one_found_later() {
    let (sender, _) = host();
    let (live, _) = host();
    // A record nobody listens at: the port of a listener already closed.
    let closed_port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        l.local_addr().unwrap().port()
    };
    // A stale row whose address nobody listens at, and a live row that appears later.
    RowAt {
        dir: sender.directory().clone(),
        instance: [0x5A; 16],
        addr: std::net::SocketAddrV4::new([127, 0, 0, 1].into(), closed_port),
    }
    .add(A, "worker", false);
    let fresh = row_at(&sender, &live);
    let filler = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        fresh.add(B, "worker", true);
    });

    let resp = run_job(
        &sender,
        NetJob::Send {
            sender_term: None,
            sender_role: None,
            target_id: None,
            target_role: Some("worker".into()),
            message: "echo role".into(),
            no_enter: false,
            all: false,
            wait_secs: None,
            same_noriba: Vec::new(),
            accepted_at: Instant::now(),
        },
    );
    filler.join().unwrap();
    assert!(resp.ok, "{:?}", resp.error);
    assert_eq!(
        resp.data.as_deref(),
        Some("Message delivered to 1 terminal(s)")
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut got = Vec::new();
    while got.is_empty() && Instant::now() < deadline {
        got = live.drain_incoming();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].content, "echo role");
}
