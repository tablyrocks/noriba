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
    let payload = MessagePayload::new("PEER", Some("term-x".into()), None, "echo hi");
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
