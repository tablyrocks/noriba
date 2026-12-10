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
        epoch: 0,
    }
}

fn guard() -> crate::messaging::guard::ProjectGuard {
    crate::messaging::guard::ProjectGuard::new(Arc::new(crate::messaging::guard::SystemClock))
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
    let q = IncomingQueue::with_cap(wake, 2, guard());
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
    let q = IncomingQueue::new(wake, guard());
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

#[test]
fn the_queue_stamps_what_it_takes_in_with_its_hosts_epoch() {
    let (_, wake) = counted();
    let project = guard();
    project.advance_epoch();
    let host_guard = project.for_host();
    let q = IncomingQueue::new(wake, host_guard);
    assert!(q.push(msg(0)));
    assert_eq!(
        q.drain()[0].epoch,
        1,
        "the producer's own claim (0) is not the stamp"
    );
}

#[test]
fn a_host_of_an_ended_epoch_takes_nothing_in_and_counts_the_discard() {
    let (woken, wake) = counted();
    let project = guard();
    let host_guard = project.for_host();
    let q = IncomingQueue::new(wake, host_guard);
    assert!(q.push(msg(0)));
    project.advance_epoch();
    assert!(!q.push(msg(1)), "refused at insertion");
    assert_eq!(
        q.drain().len(),
        1,
        "only the one taken in before the cutover"
    );
    assert_eq!(project.status().epoch_discards, 1);
    assert_eq!(q.dropped(), 0, "a full queue is another count");
    assert_eq!(
        woken.load(Ordering::SeqCst),
        1,
        "no wake for a refused message"
    );
}

#[test]
fn a_message_that_reaches_the_lock_after_the_epoch_ended_is_refused_and_counted() {
    let (_, wake) = counted();
    let project = guard();
    let q = Arc::new(IncomingQueue::new(wake, project.for_host()));
    // The producer has entered `push` (it waits for the lock) when the cutover moves the guard on: the check and
    // the insert are one critical section, so it can no longer slip a message in behind the cutover's drain.
    let held = q.hold_lock_for_test();
    let producer = {
        let q = q.clone();
        std::thread::spawn(move || q.push(msg(0)))
    };
    std::thread::sleep(std::time::Duration::from_millis(300));
    project.advance_epoch();
    drop(held);
    assert!(!producer.join().unwrap(), "refused, not queued");
    assert!(q.drain().is_empty());
    assert_eq!(project.status().epoch_discards, 1, "and counted");
}
