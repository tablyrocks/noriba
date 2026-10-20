//! `MessagingHost` threading contract (v0.5.4 Gate 2 review, C2 / C3): the
//! listener wakes the app when a message arrives, and discovery / delivery
//! never run on the caller's thread and always answer inside the IPC reply
//! budget. Every host here binds its own port-0 listener and uses a disabled
//! discovery service, so nothing leaves the machine.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use noriba_gui::messaging::{MessagingHost, NetJob, discovery_wait};
use noriba_gui::viewer::ipc::REPLY_TIMEOUT;
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::discovery::DiscoveryService;
use noriba_messaging::net::send_message;
use noriba_messaging::protocol::MessagePayload;
use noriba_pty::WakeFn;

const PROJECT: &str = "wake-test";
const PASSCODE: &str = "correct horse battery staple";

fn counting_wake() -> (WakeFn, Arc<AtomicUsize>) {
    let count = Arc::new(AtomicUsize::new(0));
    let c = count.clone();
    let wake: WakeFn = Arc::new(move || {
        c.fetch_add(1, Ordering::SeqCst);
    });
    (wake, count)
}

fn host() -> (MessagingHost, Arc<AtomicUsize>) {
    let (wake, count) = counting_wake();
    let host =
        MessagingHost::new_with_discovery(PROJECT, PASSCODE, wake, DiscoveryService::disabled())
            .expect("messaging host");
    (host, count)
}

#[test]
fn an_incoming_message_is_queued_and_wakes_the_app() {
    let (host, wakes) = host();
    let addr: SocketAddr = format!("127.0.0.1:{}", host.listener_port())
        .parse()
        .unwrap();
    let key = MasterKey::derive(PROJECT, PASSCODE);
    let mut payload = MessagePayload::new("PEER", Some("term-x".into()), None, "echo hi");
    payload.sender_term = Some("sender-1".into());
    payload.sender_role = Some("dev".into());
    send_message(addr, &key, &payload, Duration::from_secs(3)).expect("deliver");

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
    let addr: SocketAddr = format!("127.0.0.1:{}", host.listener_port())
        .parse()
        .unwrap();
    let wrong = MasterKey::derive(PROJECT, "wrong passcode");
    let payload = MessagePayload::new("EVIL", None, Some("dev".into()), "rm -rf ~");
    assert!(send_message(addr, &wrong, &payload, Duration::from_secs(3)).is_err());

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
        NetJob::List { role_filter: None },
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

// --- sender-side destination choice (C5) ---

use noriba_gui::messaging::{Sender, plan_deliveries, select_targets};
use noriba_messaging::discovery::DiscoveredPeer;
use std::net::IpAddr;

fn peer(id: &str, role: &str, addrs: &[&str]) -> DiscoveredPeer {
    DiscoveredPeer {
        instance_name: format!("{id}_4000._noriba._tcp.local."),
        project_hash: "h".into(),
        terminal_id: id.into(),
        role: role.into(),
        host: "HOST".into(),
        desc: None,
        port: 4000,
        addresses: addrs.iter().map(|a| a.parse::<IpAddr>().unwrap()).collect(),
    }
}

const A: &str = "0b3f2c1a-1111-4aaa-8bbb-000000000001";
const B: &str = "0b3f2c1a-2222-4aaa-8bbb-000000000002";

fn ids(peers: &[DiscoveredPeer]) -> Vec<&str> {
    peers.iter().map(|p| p.terminal_id.as_str()).collect()
}

#[test]
fn select_targets_matches_the_exact_id_case_insensitively_and_never_a_substring() {
    let peers = vec![peer(A, "dev", &[]), peer(B, "dev", &[])];
    let upper = B.to_uppercase();
    assert_eq!(
        ids(&select_targets(peers.clone(), Some(&upper), None, false)),
        [B]
    );
    // "noriba" is in every instance name; "4aaa" is inside every id.
    assert!(select_targets(peers.clone(), Some("noriba"), None, true).is_empty());
    assert!(select_targets(peers.clone(), Some("4aaa"), None, true).is_empty());
    assert!(select_targets(peers.clone(), Some(""), None, true).is_empty());
    // An id that matches nobody is not rescued by a role given alongside it.
    assert!(
        select_targets(
            peers,
            Some("ffffffff-0000-4aaa-8bbb-000000000009"),
            Some("dev"),
            false
        )
        .is_empty()
    );
}

#[test]
fn select_targets_accepts_an_id_prefix_of_at_least_eight_chars() {
    let peers = vec![peer(A, "dev", &[]), peer(B, "dev", &[])];
    assert_eq!(
        ids(&select_targets(
            peers.clone(),
            Some("0b3f2c1a-2222"),
            None,
            false
        )),
        [B]
    );
    // Seven chars is too short to be an address.
    assert!(select_targets(peers.clone(), Some("0b3f2c1"), None, true).is_empty());
    // A prefix both share is ambiguous: `--all` gets both, a single send none.
    assert_eq!(
        ids(&select_targets(peers.clone(), Some("0b3f2c1a"), None, true)),
        [A, B]
    );
    assert!(select_targets(peers, Some("0b3f2c1a"), None, false).is_empty());
}

#[test]
fn select_targets_by_role_keeps_every_peer_with_that_role_in_order() {
    let peers = vec![
        peer(A, "dev", &[]),
        peer(B, "DEV", &[]),
        peer("c", "builder", &[]),
    ];
    // Without `--all` the sender still gets every candidate: it delivers to
    // the first one that authenticates (`deliver_plan`), so a stale or
    // forged record that nobody answers at cannot block the real peer.
    assert_eq!(
        ids(&select_targets(peers.clone(), None, Some("dev"), false)),
        [A, B]
    );
    assert_eq!(
        ids(&select_targets(peers.clone(), None, Some("dev"), true)),
        [A, B]
    );
    // `--all` alone is a broadcast; without it nothing is addressed.
    assert_eq!(
        ids(&select_targets(peers.clone(), None, None, true)),
        [A, B, "c"]
    );
    assert!(select_targets(peers, None, None, false).is_empty());
}

#[test]
fn candidate_addrs_puts_loopback_first_on_the_same_host_then_private_ipv4_and_skips_ipv6() {
    use noriba_gui::messaging::candidate_addrs;
    let p = peer(
        A,
        "dev",
        &[
            "fe80::1",
            "169.254.7.7",
            "8.8.8.8",
            "172.17.0.1",
            "10.0.0.9",
            "192.168.1.10",
            "192.168.1.10",
        ],
    );
    let strs = |v: Vec<SocketAddr>| v.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(
        strs(candidate_addrs(&p, "elsewhere")),
        [
            "192.168.1.10:4000",
            "10.0.0.9:4000",
            "172.17.0.1:4000",
            "8.8.8.8:4000",
            "169.254.7.7:4000"
        ],
        "private LAN first (172/12 last among them: WSL / Hyper-V), link-local last, IPv6 never, no duplicates"
    );
    assert_eq!(
        strs(candidate_addrs(&p, "host")),
        [
            "127.0.0.1:4000",
            "192.168.1.10:4000",
            "10.0.0.9:4000",
            "172.17.0.1:4000",
            "8.8.8.8:4000",
            "169.254.7.7:4000"
        ],
        "a peer on this very host (case-insensitive name match) is reached over loopback first"
    );
    assert!(candidate_addrs(&peer(B, "dev", &["fe80::2"]), "x").is_empty());
}

/// v0.5.6: mdns-sd answers a browse once per interface and IP family, each
/// reply carrying only that interface's addresses and delayed by its own
/// random 10-50 ms, and `stop_browse` empties the cache, so the first
/// `ServiceResolved` of a send carries exactly one address of the peer's
/// choosing. A send that stopped at the first id match sometimes held only
/// an IPv6 (or an unreachable internal adapter's) address and failed with
/// "failed to deliver" on a Windows <-> macOS LAN. The stop predicate must
/// wait for a peer it can actually reach.
#[test]
fn send_can_stop_only_once_a_matching_peer_has_a_deliverable_address() {
    use noriba_gui::messaging::send_can_stop;
    let v6_only = peer(A, "worker", &["fe80::9525:b6e3:2ae9:7e1a"]);
    let v4 = peer(A, "worker", &["fe80::9525:b6e3:2ae9:7e1a", "192.168.0.25"]);

    assert!(
        !send_can_stop(std::slice::from_ref(&v6_only), Some(A), None, "elsewhere"),
        "an IPv6-only record of a peer on another host is not deliverable yet"
    );
    assert!(
        send_can_stop(std::slice::from_ref(&v4), Some(A), None, "elsewhere"),
        "an IPv4 address makes the peer deliverable"
    );
    assert!(
        send_can_stop(std::slice::from_ref(&v6_only), Some(A), None, "host"),
        "a peer on this very host is reached over loopback whatever it advertised"
    );
    assert!(
        !send_can_stop(std::slice::from_ref(&v4), Some(B), None, "elsewhere"),
        "a deliverable peer that is not the target does not stop the browse"
    );
    assert!(
        !send_can_stop(
            std::slice::from_ref(&v6_only),
            None,
            Some("worker"),
            "elsewhere"
        ),
        "a role send waits as well"
    );
    assert!(
        send_can_stop(
            &[v6_only, peer(B, "worker", &["10.0.0.9"])],
            None,
            Some("worker"),
            "elsewhere"
        ),
        "a role send stops once any peer of the role is deliverable (deliver_plan skips the rest)"
    );
    assert!(!send_can_stop(&[], Some(A), None, "elsewhere"));
}

#[test]
fn plan_deliveries_addresses_each_payload_to_the_peers_exact_id_with_its_candidates() {
    let targets = vec![
        peer(A, "dev", &["fe80::1", "172.20.0.2", "192.168.1.10"]),
        peer(B, "dev", &["fe80::2"]),
        peer("no-address", "dev", &[]),
    ];
    let plan = plan_deliveries(
        &targets,
        None,
        Sender {
            host: "ME",
            term: Some("sender-term"),
            role: Some("mac"),
        },
        "cargo check",
        true,
    );
    assert_eq!(
        plan.len(),
        1,
        "a peer without a reachable address is skipped: {plan:?}"
    );
    let (addrs, payload) = &plan[0];
    assert_eq!(
        addrs.iter().map(ToString::to_string).collect::<Vec<_>>(),
        ["192.168.1.10:4000", "172.20.0.2:4000"]
    );
    assert_eq!(payload.target_id.as_deref(), Some(A));
    assert_eq!(
        payload.target_role, None,
        "an id-addressed send asks for no role"
    );
    assert_eq!(payload.sender_host, "ME");
    assert_eq!(payload.sender_term.as_deref(), Some("sender-term"));
    assert_eq!(
        payload.sender_role.as_deref(),
        Some("mac"),
        "v0.5.7: the sender's joined role rides along"
    );
    assert_eq!(payload.content, "cargo check");
    assert!(payload.no_enter);
}

/// Gate 2 re-review A: the advertised role is unauthenticated, so a
/// role-addressed payload names the role it asked for and the receiver
/// compares it with the role its terminal really joined with.
#[test]
fn plan_deliveries_carries_the_requested_role_of_a_role_addressed_send() {
    let targets = vec![peer(A, "dev", &["192.168.1.10"])];
    let plan = plan_deliveries(
        &targets,
        Some("dev"),
        Sender {
            host: "ME",
            term: None,
            role: None,
        },
        "cargo check",
        false,
    );
    assert_eq!(
        plan[0].1.sender_role, None,
        "an unjoined sender names no role"
    );
    assert_eq!(plan[0].1.target_id.as_deref(), Some(A));
    assert_eq!(plan[0].1.target_role.as_deref(), Some("dev"));
}

/// Gate 2 re-review A: without `--all` a role send goes to the first
/// candidate whose connection authenticates, so a record nobody answers at
/// (stale, or forged by a peer without the passcode) is skipped, and the
/// message still lands in exactly one terminal.
#[test]
fn deliver_plan_stops_at_the_first_peer_that_takes_the_frame_unless_all() {
    use noriba_gui::messaging::deliver_plan;
    let (first, first_wakes) = host();
    let (second, second_wakes) = host();
    let key = MasterKey::derive(PROJECT, PASSCODE);
    let closed = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap()
    };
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
    let plan = vec![
        (vec![closed], payload_to("forged")),
        (vec![port_of(&first)], payload_to(A)),
        (vec![port_of(&second)], payload_to(B)),
    ];

    assert_eq!(deliver_plan(&plan, &key, Duration::from_secs(5), false), 1);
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
    assert_eq!(deliver_plan(&plan, &key, Duration::from_secs(5), true), 2);
    let deadline = Instant::now() + Duration::from_secs(3);
    while second.drain_incoming().is_empty() {
        assert!(
            Instant::now() < deadline,
            "the second peer got it under --all"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn delivery_falls_through_a_refused_candidate_to_the_next_one() {
    use noriba_gui::messaging::deliver_first_reachable;
    let (host, wake_count) = host();
    let key = MasterKey::derive(PROJECT, PASSCODE);
    // A port nobody listens on refuses at once; the host's own port accepts.
    let closed = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap()
    };
    let open: SocketAddr = format!("127.0.0.1:{}", host.listener_port())
        .parse()
        .unwrap();
    let payload = MessagePayload {
        v: noriba_messaging::protocol::WIRE_VERSION,
        sender_host: "ME".into(),
        sender_term: None,
        sender_role: None,
        target_id: Some("t".into()),
        target_role: None,
        content: "fallback".into(),
        no_enter: false,
    };
    let reached = deliver_first_reachable(&[closed, open], &key, &payload, Duration::from_secs(3));
    assert_eq!(reached, Some(open));
    let deadline = Instant::now() + Duration::from_secs(3);
    while host.drain_incoming().is_empty() {
        assert!(Instant::now() < deadline, "the message reaches the host");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(wake_count.load(Ordering::SeqCst), 1);
    assert_eq!(
        deliver_first_reachable(&[closed], &key, &payload, Duration::from_secs(3)),
        None,
        "no reachable candidate is a failed delivery"
    );
}

/// Gate 2 re-review F: every host drop happens on the UI thread (rename,
/// passcode change, delete, exit). It must not wait for the worker's current
/// job: the worker is told to stop, the queue is closed, and the reply of
/// the job in flight still reaches its caller from the worker thread.
#[test]
fn dropping_a_host_with_a_job_in_flight_returns_at_once_and_the_job_still_answers() {
    let (wake, _) = counting_wake();
    let discovery = DiscoveryService::new().expect("mDNS daemon");
    let host = MessagingHost::new_with_discovery("drop-latency-project", PASSCODE, wake, discovery)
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

    // The browse is cut short by the shutdown flag rather than sitting out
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

use noriba_gui::messaging::format_peer_table;

/// Gate 2 re-review C: the table goes through `noriba-cli` to the operator's
/// terminal, and its cells come from mDNS TXT records anyone on the LAN can
/// publish. A record that bypassed the discovery-side cleaning (built in
/// process, as here) is cleaned again here, and a 36-char UUID gets a
/// column of its own width.
#[test]
fn the_peer_table_strips_control_characters_and_fits_a_full_uuid() {
    let mut hostile = peer(A, "wor\x1b]0;owned\x07ker", &["192.168.1.9"]);
    hostile.host = "mac\u{9b}31m".into();
    let table = format_peer_table(&[hostile, peer(B, "manager", &["192.168.1.10"])]);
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

// --- bounded listener (Important: receive DoS) ---

use noriba_gui::messaging::{MAX_INFLIGHT_PEERS, PEER_DEADLINE};
use std::io::{Read, Write};
use std::net::TcpStream;

fn stalled_connection(host: &MessagingHost) -> TcpStream {
    let mut s = TcpStream::connect(("127.0.0.1", host.listener_port())).expect("connect");
    // One byte: accepted and mid-handshake, never completing.
    s.write_all(&[0u8]).expect("first byte");
    s
}

#[test]
fn a_trickling_peer_does_not_delay_a_legitimate_message() {
    let (host, _) = host();
    let _stalled = stalled_connection(&host);

    let addr: SocketAddr = format!("127.0.0.1:{}", host.listener_port())
        .parse()
        .unwrap();
    let key = MasterKey::derive(PROJECT, PASSCODE);
    let started = Instant::now();
    send_message(
        addr,
        &key,
        &MessagePayload::new("PEER", Some("t".into()), None, "ls"),
        Duration::from_secs(3),
    )
    .expect("a legitimate peer is served while another stalls");
    let mut got = Vec::new();
    while got.is_empty() && started.elapsed() < Duration::from_secs(2) {
        got = host.drain_incoming();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        got.len(),
        1,
        "queued within 2 s, not after the stalled peer's timeout"
    );
}

#[test]
fn a_trickling_peer_is_cut_at_the_absolute_deadline() {
    let (host, _) = host();
    let mut s = stalled_connection(&host);
    s.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
    let started = Instant::now();
    let closed_after = loop {
        if started.elapsed() > PEER_DEADLINE + Duration::from_millis(1500) {
            panic!(
                "the server kept the trickling peer for {:?}",
                started.elapsed()
            );
        }
        // Trickle keeps a per-read timeout alive; only an absolute deadline cuts it.
        if s.write_all(&[0u8]).is_err() {
            break started.elapsed();
        }
        let mut buf = [0u8; 1];
        match s.read(&mut buf) {
            Ok(0) => break started.elapsed(),
            Ok(_) => {}
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => break started.elapsed(),
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    assert!(
        closed_after >= PEER_DEADLINE - Duration::from_millis(500),
        "cut too early: {closed_after:?}"
    );
}

#[test]
fn peers_beyond_the_inflight_cap_are_refused_at_once() {
    let (host, _) = host();
    let _stalled: Vec<TcpStream> = (0..MAX_INFLIGHT_PEERS)
        .map(|_| stalled_connection(&host))
        .collect();
    // Let the listener accept and park every one of them.
    std::thread::sleep(Duration::from_millis(500));

    let mut extra = TcpStream::connect(("127.0.0.1", host.listener_port())).expect("connect");
    extra
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    let mut buf = [0u8; 32];
    let started = Instant::now();
    let outcome = extra.read(&mut buf);
    let refused = match &outcome {
        Ok(0) => true,
        Ok(_) => false,
        Err(e) => !matches!(
            e.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
        ),
    };
    assert!(
        refused,
        "the 33rd peer must be closed at once, got {outcome:?} after {:?}",
        started.elapsed()
    );
}

// --- header label composition (v0.5.4 Gate 2 review, Important: attention regression) ---

use noriba_gallery::widgets::{BadgeKind, StatusLabel, StatusTone};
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
    let waiting = StatusLabel {
        text: "✋ Waiting for input — 3m".into(),
        tone: StatusTone::Waiting,
    };
    assert_eq!(
        header_status_label(Some(waiting.clone()), None),
        Some(waiting.clone())
    );
    let both = header_status_label(Some(waiting), Some(&info("worker", false))).unwrap();
    assert_eq!(both.text, "✋ Waiting for input — 3m · ⏸️ worker");
    assert_eq!(both.tone, StatusTone::Waiting);
    let alone = header_status_label(None, Some(&info("worker", true))).unwrap();
    assert_eq!(alone.text, "⚡ worker");
    assert_eq!(alone.tone, StatusTone::Running);
    assert_eq!(info("x", true).badge_kind(), BadgeKind::MsgAutoEnter);
    assert_eq!(info("x", false).badge_kind(), BadgeKind::MsgManual);
}

// --- msg list / send answer from the host's continuous PeerTable ---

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

/// A record of `receiver`'s listener, reachable over loopback.
fn loopback_peer(id: &str, role: &str, receiver: &MessagingHost) -> DiscoveredPeer {
    let mut p = peer(id, role, &["127.0.0.1"]);
    p.host = "another-host".into();
    p.port = receiver.listener_port();
    p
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
    }
}

#[test]
fn list_answers_from_the_peer_table_without_waiting() {
    let (host, _) = host();
    host.peers()
        .apply(PeerEvent::Resolved(peer(A, "worker", &["127.0.0.1"])));

    let started = Instant::now();
    let resp = run_job(&host, NetJob::List { role_filter: None });
    assert!(
        started.elapsed() < Duration::from_millis(50),
        "a table with peers is answered at once, took {:?}",
        started.elapsed()
    );
    assert!(resp.ok, "{:?}", resp.error);
    let table = resp.data.expect("table");
    assert!(table.contains("worker") && table.contains(A), "{table}");
}

#[test]
fn an_empty_table_makes_list_wait_at_most_the_list_wait() {
    let (host, _) = host();
    let started = Instant::now();
    let resp = run_job(&host, NetJob::List { role_filter: None });
    let took = started.elapsed();
    assert!(resp.ok, "{:?}", resp.error);
    assert!(
        took >= Duration::from_millis(450) && took <= Duration::from_millis(700),
        "an empty table waits LIST_DISCOVERY_WAIT once, took {took:?}"
    );
    let table = resp.data.expect("table");
    assert_eq!(table.lines().skip(2).count(), 0, "{table}");
}

#[test]
fn send_waits_for_the_table_to_fill_then_delivers() {
    let (sender, _) = host();
    let (receiver, _) = host();
    let table = sender.peers();
    let record = loopback_peer(A, "worker", &receiver);
    let filler = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        table.apply(PeerEvent::Resolved(record));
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
    let table = sender.peers();
    let a = loopback_peer(A, "worker", &first);
    let b = loopback_peer(B, "worker", &second);
    let filler = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        table.apply(PeerEvent::Resolved(a));
        std::thread::sleep(Duration::from_millis(300));
        table.apply(PeerEvent::Resolved(b));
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

// --- mirror publisher (#87, Task 8) ---

mod mirror {
    use super::*;
    use noriba_gui::messaging::mirror_publish::ScreenSnapshot;
    use noriba_gui::messaging::mirror_test_client::TestMirrorClient;
    use noriba_gui::state::ids::TerminalId;
    use noriba_messaging::mirror::{
        MIRROR_VERSION, MirrorFrame, TerminalState, WireCursor, WireStatus,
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

    fn wait_until(what: &str, d: Duration, f: impl Fn() -> bool) {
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
        host.publish_terminals(vec![state(id)]);

        let mut c = TestMirrorClient::connect(host.listener_port(), &key(), [7; 16]);
        match c.recv_timeout(Duration::from_secs(3)) {
            Some(MirrorFrame::Hello { v, instance, .. }) => {
                assert_eq!(v, MIRROR_VERSION);
                assert_eq!(instance, host.instance());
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

    #[test]
    fn a_screen_is_sent_only_for_wanted_terminals_and_first_as_full() {
        let (host, _) = host();
        let id = [9u8; 16];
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
    fn the_ninth_mirror_peer_is_refused_and_message_peers_are_unaffected() {
        let (host, _) = host();
        let mut clients: Vec<TestMirrorClient> = (0..8u8)
            .map(|i| TestMirrorClient::connect(host.listener_port(), &key(), [i + 1; 16]))
            .collect();
        wait_until("eight viewers", Duration::from_secs(5), || {
            host.viewers() == 8
        });
        let mut ninth = TestMirrorClient::connect(host.listener_port(), &key(), [99; 16]);
        assert!(
            ninth.recv_timeout(Duration::from_secs(2)).is_none(),
            "the ninth peer is closed before any frame"
        );
        assert_eq!(host.viewers(), 8);

        let addr: SocketAddr = format!("127.0.0.1:{}", host.listener_port())
            .parse()
            .unwrap();
        let payload = MessagePayload::new("PEER", Some("term-x".into()), None, "still works");
        send_message(addr, &key(), &payload, Duration::from_secs(3)).expect("deliver");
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
    fn a_silent_subscriber_is_dropped_after_mirror_stale() {
        let (host, _) = host();
        // The test client never sends a Heartbeat on its own.
        let _c = TestMirrorClient::connect(host.listener_port(), &key(), [3; 16]);
        wait_until("one viewer", Duration::from_secs(3), || host.viewers() == 1);
        wait_until("the stale drop", Duration::from_secs(20), || {
            host.viewers() == 0
        });
    }
}
