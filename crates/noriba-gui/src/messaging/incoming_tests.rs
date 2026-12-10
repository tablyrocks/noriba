//! The bounded incoming queue (spec 5.3): a cap, a drop count, and a wake per queued message.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::incoming::IncomingQueue;
use super::{INCOMING_QUEUE_CAP, IncomingMessage};

fn msg(n: usize) -> IncomingMessage {
    IncomingMessage {
        target_id: Some(format!("t{n}")),
        target_role: None,
        content: "x".into(),
        no_enter: false,
        sender_host: "H".into(),
        sender_term: None,
        sender_role: None,
    }
}

fn counted() -> (Arc<AtomicUsize>, noriba_pty::WakeFn) {
    let n = Arc::new(AtomicUsize::new(0));
    let c = n.clone();
    (
        n,
        Arc::new(move || {
            c.fetch_add(1, Ordering::SeqCst);
        }),
    )
}

#[test]
fn the_cap_is_256() {
    assert_eq!(INCOMING_QUEUE_CAP, 256);
}

#[test]
fn a_full_queue_drops_counts_and_does_not_wake() {
    let (woken, wake) = counted();
    let q = IncomingQueue::with_cap(wake, 2);
    assert!(q.push(msg(1)));
    assert!(q.push(msg(2)));
    assert!(!q.push(msg(3)), "the third does not fit");
    assert_eq!(q.dropped(), 1);
    assert_eq!(
        woken.load(Ordering::SeqCst),
        2,
        "a dropped message wakes nobody"
    );
    let got = q.drain();
    assert_eq!(got.len(), 2);
    assert_eq!(got[0].target_id.as_deref(), Some("t1"));
    assert!(q.push(msg(4)), "draining makes room");
}

#[test]
fn every_queued_message_wakes_the_ui_thread() {
    let (woken, wake) = counted();
    let q = IncomingQueue::new(wake);
    q.push(msg(1));
    assert_eq!(woken.load(Ordering::SeqCst), 1);
}

#[test]
fn a_host_queues_a_local_message_and_wakes() {
    let (woken, wake) = counted();
    let host = super::MessagingHost::new_for_test(
        "LocalQueue",
        "local-queue-pass",
        wake,
        noriba_messaging::discovery::DiscoveryService::disabled(),
    )
    .unwrap();
    assert!(host.enqueue_local(msg(1)));
    assert_eq!(woken.load(Ordering::SeqCst), 1);
    assert_eq!(host.drain_incoming().len(), 1);
}

#[test]
fn a_host_stops_taking_local_messages_at_the_cap_and_counts_them() {
    let (_, wake) = counted();
    let host = super::MessagingHost::new_for_test(
        "LocalCap",
        "local-cap-pass",
        wake,
        noriba_messaging::discovery::DiscoveryService::disabled(),
    )
    .unwrap();
    for n in 0..INCOMING_QUEUE_CAP {
        assert!(host.enqueue_local(msg(n)));
    }
    assert!(!host.enqueue_local(msg(999)));
    assert_eq!(host.incoming_dropped(), 1);
}
