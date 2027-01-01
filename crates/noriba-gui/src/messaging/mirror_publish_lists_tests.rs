//! Tests of the publisher's list records and resend marks (#474). No frame is read here: the subscriber's threads
//! send nothing of a list yet.

use std::net::TcpListener;
use std::sync::mpsc::{self, Receiver};

use noriba_messaging::mirror::WireList;

use super::*;

const ID: TerminalUuid = [1; 16];

fn list(label: &str) -> WireList {
    WireList {
        title: Some("T".into()),
        labels: vec![label.into()],
    }
}

fn publishers() -> Arc<MirrorPublishers> {
    Arc::new(MirrorPublishers::new(Arc::new(|| {})))
}

/// A committed subscriber with no threads: what is queued for its writer stays in the receiver.
fn subscriber(
    publishers: &Arc<MirrorPublishers>,
    lists_ok: bool,
    depth: usize,
) -> (Arc<Shared>, Receiver<PublishCmd>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let _client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (server, _) = listener.accept().unwrap();
    let (tx, rx) = mpsc::sync_channel(depth);
    let shared = Arc::new(Shared {
        closed: AtomicBool::new(false),
        ctl: server.try_clone().unwrap(),
        tx,
        screens_queued: AtomicUsize::new(0),
        wait_kinds: AtomicBool::new(false),
        lists_ok: AtomicBool::new(lists_ok),
        dirty: Mutex::default(),
        lists_queued: AtomicBool::new(false),
        alive: Mutex::new(None),
        _registration: EpochRegistry::new().register(&server).unwrap(),
    });
    let reservation = publishers.reserve([5; 16], &shared).unwrap();
    let (version, ..) = publishers.list_copy();
    assert!(publishers.commit(reservation, version, &shared, &Wants::default()));
    (shared, rx)
}

fn queued_lists(rx: &Receiver<PublishCmd>) -> usize {
    rx.try_iter()
        .filter(|c| matches!(c, PublishCmd::Lists))
        .count()
}

#[test]
fn a_list_of_a_terminal_that_does_not_share_is_dropped() {
    let publishers = publishers();
    let (shared, rx) = subscriber(&publishers, true, 4);
    publishers.publish_list(ID, Some((3, list("a"))));
    assert_eq!(publishers.list_rev(&ID), None);
    assert!(lock(&shared.dirty).is_empty());
    assert_eq!(queued_lists(&rx), 0);
}

#[test]
fn publish_list_keeps_the_newest_and_none_removes_it() {
    let publishers = publishers();
    publishers.set_sharing(ID, true);
    publishers.publish_list(ID, Some((3, list("a"))));
    publishers.publish_list(ID, Some((5, list("b"))));
    assert_eq!(publishers.list_rev(&ID), Some(5));
    publishers.publish_list(ID, None);
    assert_eq!(publishers.list_rev(&ID), None);
}

#[test]
fn a_terminal_that_stops_sharing_loses_its_record() {
    let publishers = publishers();
    publishers.set_sharing(ID, true);
    publishers.publish_list(ID, Some((3, list("a"))));
    publishers.set_sharing(ID, false);
    assert_eq!(publishers.list_rev(&ID), None);
    publishers.set_sharing(ID, true);
    assert_eq!(publishers.list_rev(&ID), None);
}

#[test]
fn publish_gone_removes_the_record() {
    let publishers = publishers();
    publishers.set_sharing(ID, true);
    publishers.publish_list(ID, Some((3, list("a"))));
    publishers.publish_gone(ID);
    assert_eq!(publishers.list_rev(&ID), None);
}

#[test]
fn farewell_all_clears_the_records() {
    let publishers = publishers();
    publishers.set_sharing(ID, true);
    publishers.publish_list(ID, Some((3, list("a"))));
    publishers.farewell_all();
    assert_eq!(publishers.list_rev(&ID), None);
}

#[test]
fn a_change_marks_the_subscriber_and_queues_one_wake() {
    let publishers = publishers();
    publishers.set_sharing(ID, true);
    publishers.set_sharing([2; 16], true);
    let (shared, rx) = subscriber(&publishers, true, 4);
    publishers.publish_list(ID, Some((3, list("a"))));
    publishers.publish_list([2; 16], Some((4, list("b"))));
    assert_eq!(*lock(&shared.dirty), HashSet::from([ID, [2; 16]]));
    assert_eq!(queued_lists(&rx), 1);
}

#[test]
fn an_unchanged_list_marks_nobody() {
    let publishers = publishers();
    publishers.set_sharing(ID, true);
    publishers.publish_list(ID, Some((3, list("a"))));
    let (shared, rx) = subscriber(&publishers, true, 4);
    publishers.publish_list(ID, Some((3, list("a"))));
    assert!(lock(&shared.dirty).is_empty());
    assert_eq!(queued_lists(&rx), 0);
}

#[test]
fn a_subscriber_that_does_not_read_lists_is_never_marked() {
    let publishers = publishers();
    publishers.set_sharing(ID, true);
    let (shared, rx) = subscriber(&publishers, false, 4);
    publishers.publish_list(ID, Some((3, list("a"))));
    publishers.set_sharing(ID, false);
    assert!(lock(&shared.dirty).is_empty());
    assert_eq!(queued_lists(&rx), 0);
}

#[test]
fn a_full_queue_keeps_the_mark_and_the_subscriber_and_the_next_mark_tries_again() {
    let publishers = publishers();
    publishers.set_sharing(ID, true);
    let (shared, rx) = subscriber(&publishers, true, 1);
    assert!(shared.tx.try_send(PublishCmd::Gone([9; 16])).is_ok());
    publishers.publish_list(ID, Some((3, list("a"))));
    assert!(!shared.is_closed());
    assert!(!shared.lists_queued.load(Ordering::Acquire));
    assert!(lock(&shared.dirty).contains(&ID));
    assert_eq!(queued_lists(&rx), 0, "only the filler was queued");
    publishers.publish_list(ID, Some((4, list("b"))));
    assert_eq!(queued_lists(&rx), 1);
}

#[test]
fn stopping_sharing_marks_the_subscriber_and_gone_drops_the_mark() {
    let publishers = publishers();
    publishers.set_sharing(ID, true);
    let (shared, rx) = subscriber(&publishers, true, 4);
    publishers.set_sharing(ID, false);
    assert!(lock(&shared.dirty).contains(&ID));
    assert_eq!(queued_lists(&rx), 1);
    publishers.publish_gone(ID);
    assert!(lock(&shared.dirty).is_empty());
}
