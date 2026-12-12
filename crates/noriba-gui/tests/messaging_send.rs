//! `msg send` over the authenticated directory (spec 5.2 / 5.4 / 5.7, Task 23b): two hosts of one project with
//! no mDNS daemon, one learning of the other through a forged-style record in its peer table, which is all the
//! watcher needs to dial it and authenticate. Destinations come only from the directory rows that follow; the
//! mDNS table never makes one. Loopback only, ephemeral ports.

use std::net::SocketAddrV4;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use noriba_gui::messaging::{IncomingMessage, MessagingHost, NetJob};
use noriba_gui::state::ids::TerminalId;
use noriba_gui::viewer::ipc::REPLY_TIMEOUT;
use noriba_messaging::discovery::{DiscoveredPeer, DiscoveryService};
use noriba_messaging::mirror::wire::{TerminalState, WireStatus};
use noriba_messaging::peers::PeerEvent;
use noriba_viewer::protocol::IpcResponse;

const PROJECT: &str = "send-test";
const PASSCODE: &str = "correct horse battery staple";

fn host() -> MessagingHost {
    let wake: noriba_pty::WakeFn = std::sync::Arc::new(|| {});
    MessagingHost::new_for_test(PROJECT, PASSCODE, wake, DiscoveryService::disabled())
        .expect("messaging host")
}

/// The record of `receiver`'s listener as it would be browsed.
fn record(id: &str, role: &str, receiver: &MessagingHost) -> DiscoveredPeer {
    DiscoveredPeer {
        instance_name: format!("{id}_{}._noriba._tcp.local.", receiver.listener_port()),
        project_tag: noriba_messaging::crypto::project_tag(PROJECT),
        terminal_id: id.into(),
        role: role.into(),
        host: "another-host".into(),
        desc: None,
        port: receiver.listener_port(),
        addresses: vec!["127.0.0.1".parse().unwrap()],
    }
}

/// What the App's mirror publication does for `host`.
fn publish(host: &MessagingHost, terminals: &[(TerminalId, &str)]) {
    let all = terminals
        .iter()
        .map(|(tid, role)| TerminalState {
            id: *tid.into_uuid().as_bytes(),
            name: "t".into(),
            role: (*role).into(),
            cols: 4,
            lines: 2,
            status: WireStatus::Idle,
            waiting: None,
            shares_screen: true,
        })
        .collect();
    host.publish_terminals(all, Vec::new());
}

fn job(target_id: Option<&str>, target_role: Option<&str>, message: &str, wait: u64) -> NetJob {
    NetJob::Send {
        sender_term: Some("sender-term".into()),
        sender_role: Some("boss".into()),
        target_id: target_id.map(str::to_string),
        target_role: target_role.map(str::to_string),
        message: message.into(),
        no_enter: true,
        all: false,
        wait_secs: Some(wait),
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
    rx.recv_timeout(REPLY_TIMEOUT).expect("the send answers")
}

fn list(host: &MessagingHost) -> String {
    let resp = run_list(host);
    resp.data.unwrap_or_default()
}

fn run_list(host: &MessagingHost) -> IpcResponse {
    let (tx, rx) = mpsc::channel();
    host.submit(
        NetJob::List {
            role_filter: None,
            same_noriba: Vec::new(),
        },
        Box::new(move |resp| {
            let _ = tx.send(resp);
        }),
    );
    rx.recv_timeout(REPLY_TIMEOUT).expect("the list answers")
}

/// Waits until `host`'s directory lists the terminal `id`.
fn until_listed(host: &MessagingHost, id: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !list(host).contains(id) {
        assert!(
            Instant::now() < deadline,
            "{id} never reached the directory"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn incoming(host: &MessagingHost, wait: Duration) -> Vec<IncomingMessage> {
    let deadline = Instant::now() + wait;
    loop {
        let got = host.drain_incoming();
        if !got.is_empty() || Instant::now() >= deadline {
            return got;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A sender and a receiver that has joined `role` and published it, found by the sender's watcher.
fn pair(role: &str) -> (MessagingHost, MessagingHost, String) {
    let sender = host();
    let mut receiver = host();
    let tid = TerminalId::new();
    receiver
        .join(tid, role, None, true, false, true)
        .expect("join");
    publish(&receiver, &[(tid, role)]);
    let id = tid.into_uuid().to_string();
    sender
        .peers()
        .apply(PeerEvent::Resolved(record(&id, role, &receiver)));
    (sender, receiver, id)
}

#[test]
fn a_role_send_reaches_the_terminal_of_an_authenticated_row_with_its_exact_id() {
    let (sender, receiver, id) = pair("worker");
    let resp = run(&sender, job(None, Some("worker"), "echo hi", 3));
    assert!(resp.ok, "{:?}", resp.error);
    assert_eq!(
        resp.data.as_deref(),
        Some("Message delivered to 1 terminal(s)")
    );
    let got = incoming(&receiver, Duration::from_secs(3));
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].content, "echo hi");
    assert_eq!(got[0].target_id.as_deref(), Some(id.as_str()));
    assert_eq!(got[0].sender_term.as_deref(), Some("sender-term"));
}

#[test]
fn a_send_by_id_uses_the_ticket_the_mirror_session_installed() {
    let (sender, receiver, id) = pair("worker");
    until_listed(&sender, &id);
    assert!(
        !sender.guard().ticket_ids().is_empty(),
        "the mirror session installed a ticket"
    );
    let before = sender.guard().budgets().0;
    let resp = run(&sender, job(Some(&id), None, "via ticket", 3));
    assert!(resp.ok, "{:?}", resp.error);
    assert_eq!(incoming(&receiver, Duration::from_secs(3)).len(), 1);
    assert_eq!(
        sender.guard().budgets().0,
        before,
        "the ticket was accepted: no send budget was spent"
    );
}

#[test]
fn an_mdns_record_is_never_a_destination_whatever_it_claims() {
    // The receiver is authenticated and lists one terminal; a record of the same listener claims another id and
    // role. A send to the claimed id finds nothing: destinations are the directory's terminals only.
    let (sender, receiver, id) = pair("worker");
    until_listed(&sender, &id);
    let ghost = TerminalId::new().into_uuid().to_string();
    sender
        .peers()
        .apply(PeerEvent::Resolved(record(&ghost, "ghost", &receiver)));
    let resp = run(&sender, job(Some(&ghost), None, "to a ghost", 1));
    assert!(!resp.ok, "{resp:?}");
    assert!(
        resp.error
            .as_deref()
            .unwrap_or("")
            .contains("no matching destination"),
        "{:?}",
        resp.error
    );
    let resp = run(&sender, job(None, Some("ghost"), "to a ghost role", 1));
    assert!(!resp.ok, "{resp:?}");
    assert!(
        incoming(&receiver, Duration::from_millis(500)).is_empty(),
        "nothing reached the receiver"
    );
}

#[test]
fn a_row_that_arrives_while_the_send_waits_ends_the_wait() {
    let sender = host();
    let mut receiver = host();
    let tid = TerminalId::new();
    let id = tid.into_uuid().to_string();
    // The receiver is known (and authenticated) but lists nothing yet.
    sender
        .peers()
        .apply(PeerEvent::Resolved(record(&id, "worker", &receiver)));
    let (tx, rx) = mpsc::channel();
    let begun = Instant::now();
    sender.submit(
        job(None, Some("worker"), "late row", 3),
        Box::new(move |resp| {
            let _ = tx.send(resp);
        }),
    );
    std::thread::sleep(Duration::from_millis(1000));
    receiver
        .join(tid, "worker", None, true, false, true)
        .expect("join");
    publish(&receiver, &[(tid, "worker")]);
    let resp = rx.recv_timeout(REPLY_TIMEOUT).expect("the send answers");
    assert!(resp.ok, "{:?}", resp.error);
    assert!(
        begun.elapsed() < Duration::from_millis(2900),
        "woken by the directory change, not by the deadline: {:?}",
        begun.elapsed()
    );
    assert_eq!(incoming(&receiver, Duration::from_secs(3)).len(), 1);
}

#[test]
fn an_oversized_message_is_not_sent_and_costs_no_connection() {
    let (sender, receiver, id) = pair("worker");
    until_listed(&sender, &id);
    // A normal message goes through (the positive control), then the oversized one.
    let resp = run(&sender, job(Some(&id), None, "small", 3));
    assert!(resp.ok, "{:?}", resp.error);
    assert_eq!(incoming(&receiver, Duration::from_secs(3)).len(), 1);
    let spawned = receiver.peer_threads_spawned();
    let before = sender.guard().budgets().0;
    let huge = "x".repeat(300 * 1024);
    let resp = run(&sender, job(Some(&id), None, &huge, 2));
    assert!(!resp.ok, "{resp:?}");
    assert!(
        resp.error.as_deref().unwrap_or("").contains("too large"),
        "a local refusal that says why: {:?}",
        resp.error
    );
    assert_eq!(
        receiver.peer_threads_spawned(),
        spawned,
        "no connection reached the receiver"
    );
    assert_eq!(sender.guard().budgets().0, before);
    assert!(incoming(&receiver, Duration::from_millis(300)).is_empty());
}

#[test]
fn the_row_decides_the_instance_a_restarted_peer_at_the_address_gets_nothing() {
    // The row names an instance the process at that address is not (it restarted): the connection proves the
    // passcode but not the instance, and no body is written.
    let sender = host();
    let receiver = host();
    let (wrong, right) = (
        TerminalId::new().into_uuid().to_string(),
        TerminalId::new().into_uuid().to_string(),
    );
    let addr = SocketAddrV4::new([127, 0, 0, 1].into(), receiver.listener_port());
    let dir = sender.directory();
    let bytes = |id: &str| *uuid::Uuid::parse_str(id).unwrap().as_bytes();
    // One row names the instance that is not the receiver's, another names the receiver's own (the control).
    let session = dir.claim([0x99; 16], addr, "another-host").unwrap();
    assert!(dir.set_terminals([0x99; 16], session, vec![(bytes(&wrong), "worker".into())]));
    let session = dir
        .claim(receiver.instance(), addr, "another-host")
        .unwrap();
    assert!(dir.set_terminals(
        receiver.instance(),
        session,
        vec![(bytes(&right), "worker".into())]
    ));
    let resp = run(&sender, job(Some(&right), None, "control", 2));
    assert!(resp.ok, "{:?}", resp.error);
    assert_eq!(incoming(&receiver, Duration::from_secs(3)).len(), 1);
    let resp = run(&sender, job(Some(&wrong), None, "x", 1));
    assert!(!resp.ok, "{resp:?}");
    assert!(incoming(&receiver, Duration::from_millis(500)).is_empty());
}
