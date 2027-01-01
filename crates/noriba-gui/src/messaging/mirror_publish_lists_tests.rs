//! Tests of the publisher's list records and resend marks (#474), first on the table alone and then end to end: a
//! host, its subscriber threads and a `TestMirrorClient` on loopback.

use std::net::TcpListener;
use std::sync::mpsc::{self, Receiver};

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::mirror::{InputAction, InputOutcome, WireList, WireStatus};

use super::*;
use crate::messaging::host::MessagingHost;
use crate::messaging::mirror_publish_wake_tests::{PASS, host_with_terminal, wait_until, want};
use crate::messaging::mirror_test_client::TestMirrorClient;
use crate::state::ids::TerminalId;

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

#[test]
fn many_changes_leave_one_wake_in_the_queue() {
    let publishers = publishers();
    publishers.set_sharing(ID, true);
    let (_shared, rx) = subscriber(&publishers, true, 4);
    for rev in 0..500 {
        publishers.publish_list(ID, Some((rev, list("a"))));
    }
    assert_eq!(queued_lists(&rx), 1);
}

// End to end from here. `SOON` bounds every wait for a frame.
const SOON: Duration = Duration::from_secs(5);

/// A host with one joined terminal that it has listed, and the terminal's wire id.
fn listed_host(share: bool) -> (MessagingHost, TerminalId, TerminalUuid) {
    let (host, _wakes, tid) = host_with_terminal(share);
    let id = tid.into_uuid().into_bytes();
    publish_name(&host, id, "t");
    (host, tid, id)
}

fn publish_name(host: &MessagingHost, id: TerminalUuid, name: &str) {
    publish_state(host, id, name, true);
}

fn publish_state(host: &MessagingHost, id: TerminalUuid, name: &str, shares_screen: bool) {
    let state = TerminalState {
        id,
        name: name.into(),
        role: "dev".into(),
        cols: 4,
        lines: 2,
        status: WireStatus::Idle,
        waiting: None,
        shares_screen,
    };
    host.publish_terminals(vec![state], Vec::new());
}

/// A registered subscriber that announces `version`.
fn viewer(host: &MessagingHost, version: &str) -> TestMirrorClient {
    let key = MasterKey::derive(host.project_name(), PASS);
    let before = host.viewers();
    let client =
        TestMirrorClient::connect_with_version(host.listener_port(), &key, [7; 16], version);
    wait_until("registration", || host.viewers() > before);
    client
}

/// The terminal names of a terminal list frame.
fn names(f: &MirrorFrame) -> Option<Vec<&str>> {
    match f {
        MirrorFrame::Terminals { all } | MirrorFrame::TerminalsV2 { all, .. } => {
            Some(all.iter().map(|s| s.name.as_str()).collect())
        }
        _ => None,
    }
}

/// Every frame up to and including the first one `done` accepts.
fn frames_to(c: &mut TestMirrorClient, done: impl Fn(&MirrorFrame) -> bool) -> Vec<MirrorFrame> {
    let end = Instant::now() + SOON;
    let mut frames = Vec::new();
    loop {
        let left = end.saturating_duration_since(Instant::now());
        let f = c.recv_timeout(left).expect("the expected frame");
        let last = done(&f);
        frames.push(f);
        if last {
            return frames;
        }
    }
}

fn lists(frames: &[MirrorFrame]) -> Vec<Option<WireList>> {
    frames
        .iter()
        .filter_map(|f| match f {
            MirrorFrame::List { list, .. } => Some(list.clone()),
            _ => None,
        })
        .collect()
}

fn next_list(c: &mut TestMirrorClient) -> (TerminalUuid, Option<WireList>) {
    let f = c.wait_for(SOON, |f| matches!(f, MirrorFrame::List { .. }));
    match f {
        Some(MirrorFrame::List { terminal, list }) => (terminal, list),
        other => panic!("no List frame: {other:?}"),
    }
}

/// Every frame until any `List` that was due has arrived. The reader answers an `Input` for a terminal nobody wants
/// only after it has handled every frame before it (a `Wants` and its marks included), and the terminal list
/// published after that answer arrived is written after the writer's turn that follows the answer.
fn settle(host: &MessagingHost, c: &mut TestMirrorClient, id: TerminalUuid) -> Vec<MirrorFrame> {
    c.send(&MirrorFrame::Input {
        seq: 900,
        terminal: [0xEE; 16],
        action: InputAction::Text("x".into()),
    });
    let mut frames = frames_to(c, |f| {
        matches!(
            f,
            MirrorFrame::InputResult {
                seq: 900,
                outcome: InputOutcome::NotJoined
            }
        )
    });
    publish_name(host, id, "settled");
    frames.extend(frames_to(c, |f| names(f).is_some_and(|n| n == ["settled"])));
    frames
}

#[test]
fn a_terminal_listed_at_connect_gets_its_list() {
    let (host, tid, id) = listed_host(true);
    host.publish_list(id, Some((1, list("a"))));
    let mut c = viewer(&host, "1.2.0");
    want(&mut c, Some(tid));
    assert_eq!(next_list(&mut c), (id, Some(list("a"))));
}

#[test]
fn a_wanted_terminal_gets_its_list_and_a_later_replacement() {
    let (host, tid, id) = listed_host(true);
    let mut c = viewer(&host, "1.2.0");
    want(&mut c, Some(tid));
    assert_eq!(next_list(&mut c), (id, None));
    host.publish_list(id, Some((1, list("a"))));
    assert_eq!(next_list(&mut c), (id, Some(list("a"))));
    host.publish_list(id, Some((2, list("b"))));
    assert_eq!(next_list(&mut c), (id, Some(list("b"))));
    host.publish_list(id, None);
    assert_eq!(next_list(&mut c), (id, None));
}

#[test]
fn a_terminal_without_a_list_gets_none_when_it_is_first_wanted() {
    let (host, tid, id) = listed_host(true);
    let mut c = viewer(&host, "1.2.0");
    want(&mut c, Some(tid));
    assert_eq!(next_list(&mut c), (id, None));
}

#[test]
fn a_subscriber_that_does_not_want_the_terminal_gets_no_list() {
    let (host, tid, id) = listed_host(true);
    let mut c = viewer(&host, "1.2.0");
    host.publish_list(id, Some((1, list("a"))));
    assert_eq!(lists(&settle(&host, &mut c, id)), []);
    want(&mut c, Some(tid));
    assert_eq!(next_list(&mut c), (id, Some(list("a"))));
}

#[test]
fn a_subscriber_older_than_1_2_0_gets_no_list_frame() {
    let (host, tid, id) = listed_host(true);
    host.publish_list(id, Some((1, list("a"))));
    let mut c = viewer(&host, "1.1.0");
    want(&mut c, Some(tid));
    assert_eq!(lists(&settle(&host, &mut c, id)), []);
    host.publish_list(id, Some((2, list("b"))));
    assert_eq!(lists(&settle(&host, &mut c, id)), []);
    assert!(!c.is_closed());
}

#[test]
fn a_terminal_that_does_not_share_gets_no_list() {
    let (host, tid, id) = listed_host(false);
    host.publish_list(id, Some((1, list("a"))));
    let mut c = viewer(&host, "1.2.0");
    want(&mut c, Some(tid));
    assert_eq!(lists(&settle(&host, &mut c, id)), []);
}

#[test]
fn a_wanted_terminal_that_stops_sharing_gets_no_list() {
    let (host, tid, id) = listed_host(true);
    host.publish_list(id, Some((1, list("a"))));
    let mut c = viewer(&host, "1.2.0");
    want(&mut c, Some(tid));
    assert_eq!(next_list(&mut c), (id, Some(list("a"))));
    host.publishers.set_sharing(id, false);
    host.publish_list(id, Some((2, list("b"))));
    assert_eq!(lists(&settle(&host, &mut c, id)), []);
}

#[test]
fn a_reconnected_subscriber_gets_the_current_list() {
    let (host, tid, id) = listed_host(true);
    let mut c = viewer(&host, "1.2.0");
    want(&mut c, Some(tid));
    host.publish_list(id, Some((1, list("a"))));
    drop(c);
    wait_until("the drop", || host.viewers() == 0);
    host.publish_list(id, Some((2, list("b"))));
    let mut c = viewer(&host, "1.2.0");
    want(&mut c, Some(tid));
    assert_eq!(next_list(&mut c), (id, Some(list("b"))));
}

#[test]
fn many_updates_while_the_reader_is_paused_keep_the_connection_and_end_with_the_last_list() {
    let (host, tid, id) = listed_host(true);
    let mut c = viewer(&host, "1.2.0");
    want(&mut c, Some(tid));
    assert_eq!(next_list(&mut c), (id, None));
    c.pause_reading(true);
    // Large enough that a few of them fill the socket's buffers while nothing is read.
    let big = |n: u64| WireList {
        title: None,
        labels: vec![format!("{n:0>200}"); 200],
    };
    // One list at a time until a mark stays: the writer is then blocked in a write.
    let shared = lock(&host.publishers.inner).subs[0].shared.clone();
    let taken = |rev: u64| {
        host.publish_list(id, Some((rev, big(rev))));
        let end = Instant::now() + 4 * WRITER_TURN;
        while !lock(&shared.dirty).is_empty() {
            if Instant::now() >= end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        true
    };
    let blocked = (1..=500)
        .find(|rev| !taken(*rev))
        .expect("the writer never blocked");
    let last = blocked + 500;
    for rev in blocked + 1..=last {
        host.publish_list(id, Some((rev, big(rev))));
    }
    c.pause_reading(false);
    c.wait_for(
        SOON,
        |f| matches!(f, MirrorFrame::List { list: Some(l), .. } if *l == big(last)),
    )
    .expect("the last list");
    assert!(!c.is_closed());
    assert_eq!(host.viewers(), 1);
}

#[test]
fn a_flush_leaves_no_wake_counted_as_queued() {
    let (host, tid, id) = listed_host(true);
    let mut c = viewer(&host, "1.2.0");
    want(&mut c, Some(tid));
    assert_eq!(next_list(&mut c), (id, None));
    let shared = lock(&host.publishers.inner).subs[0].shared.clone();
    host.publish_list(id, Some((1, list("a"))));
    assert_eq!(next_list(&mut c), (id, Some(list("a"))));
    wait_until("the Lists command to be taken", || {
        !shared.lists_queued.load(Ordering::Acquire)
    });
}

#[test]
fn a_mark_with_no_wake_queued_is_sent_on_the_next_turn() {
    let (host, tid, id) = listed_host(true);
    let mut c = viewer(&host, "1.2.0");
    want(&mut c, Some(tid));
    assert_eq!(next_list(&mut c), (id, None));
    // What a full queue leaves behind: the mark, and no `Lists` command.
    let shared = lock(&host.publishers.inner).subs[0].shared.clone();
    lock(&shared.dirty).insert(id);
    assert_eq!(next_list(&mut c), (id, None));
}

#[test]
fn leaving_and_joining_again_sends_the_list_after_the_terminal_list() {
    let (host, tid, id) = listed_host(true);
    host.publish_list(id, Some((1, list("a"))));
    let mut c = viewer(&host, "1.2.0");
    want(&mut c, Some(tid));
    assert_eq!(next_list(&mut c), (id, Some(list("a"))));
    // The app's order when a terminal leaves, then joins again.
    host.publish_gone(id);
    host.publishers.set_sharing(id, false);
    host.publishers.set_sharing(id, true);
    host.publish_list(id, Some((2, list("b"))));
    publish_name(&host, id, "again");
    // A list written while `Gone` was still queued may come before it: only what follows `Gone` counts.
    frames_to(&mut c, |f| matches!(f, MirrorFrame::Gone { .. }));
    let after = frames_to(
        &mut c,
        |f| matches!(f, MirrorFrame::List { list: l, .. } if *l == Some(list("b"))),
    );
    let listed = after
        .iter()
        .position(|f| names(f).is_some_and(|n| n == ["again"]))
        .expect("the terminal list comes before the list");
    assert_eq!(lists(&after[..listed]), []);
}

#[test]
fn a_terminal_listed_again_after_gone_is_told_its_list_again() {
    let (host, tid, id) = listed_host(true);
    host.publish_list(id, Some((1, list("a"))));
    let mut c = viewer(&host, "1.2.0");
    want(&mut c, Some(tid));
    assert_eq!(next_list(&mut c), (id, Some(list("a"))));
    // The viewer drops what it holds at `Gone`, so whatever it was sent before does not count any more.
    host.publish_gone(id);
    publish_name(&host, id, "again");
    assert_eq!(next_list(&mut c), (id, None));
}

#[test]
fn sharing_again_after_no_screen_sends_the_list_again() {
    let (host, tid, id) = listed_host(true);
    host.publish_list(id, Some((1, list("a"))));
    let mut c = viewer(&host, "1.2.0");
    want(&mut c, Some(tid));
    assert_eq!(next_list(&mut c), (id, Some(list("a"))));
    host.publishers.set_sharing(id, false);
    // The viewer stops wanting a terminal that does not share.
    want(&mut c, None);
    settle(&host, &mut c, id);
    host.publishers.set_sharing(id, true);
    host.publish_list(id, Some((1, list("a"))));
    want(&mut c, Some(tid));
    assert_eq!(next_list(&mut c), (id, Some(list("a"))));
}

#[test]
fn a_list_removed_while_not_sharing_arrives_as_none_once_sharing_is_back() {
    let (host, tid, id) = listed_host(true);
    host.publish_list(id, Some((1, list("a"))));
    let mut c = viewer(&host, "1.2.0");
    want(&mut c, Some(tid));
    assert_eq!(next_list(&mut c), (id, Some(list("a"))));
    host.publishers.set_sharing(id, false);
    assert_eq!(lists(&settle(&host, &mut c, id)), []);
    host.publishers.set_sharing(id, true);
    assert_eq!(next_list(&mut c), (id, None));
}

/// Returns once the writer has had a whole turn since the call: it answers the second `Input` in a later batch than
/// the first, and writes the lists that are due between two batches. Returns every frame read on the way.
fn writer_turn(c: &mut TestMirrorClient) -> Vec<MirrorFrame> {
    let mut frames = Vec::new();
    for seq in [901, 902] {
        c.send(&MirrorFrame::Input {
            seq,
            terminal: [0xEE; 16],
            action: InputAction::Text("x".into()),
        });
        frames.extend(frames_to(
            c,
            |f| matches!(f, MirrorFrame::InputResult { seq: s, .. } if *s == seq),
        ));
    }
    frames
}

/// The viewer drops a list of a terminal it knows as not sharing, so the list must not overtake the terminal list
/// that says it shares. The viewer still wants the terminal here: the host takes a `Wants` only while it shares.
#[test]
fn the_list_of_a_terminal_that_starts_sharing_follows_the_terminal_list_that_says_so() {
    let (host, tid, id) = listed_host(true);
    let mut c = viewer(&host, "1.2.0");
    want(&mut c, Some(tid));
    assert_eq!(next_list(&mut c), (id, None));
    host.publishers.set_sharing(id, false);
    publish_state(&host, id, "unshared", false);
    frames_to(&mut c, |f| names(f).is_some_and(|n| n == ["unshared"]));
    host.publishers.set_sharing(id, true);
    host.publish_list(id, Some((1, list("a"))));
    assert_eq!(lists(&writer_turn(&mut c)), []);
    publish_state(&host, id, "shared", true);
    let before = frames_to(&mut c, |f| names(f).is_some_and(|n| n == ["shared"]));
    assert_eq!(lists(&before), []);
    assert_eq!(next_list(&mut c), (id, Some(list("a"))));
}

/// The same at connect: the first terminal list can still say "not sharing" when sharing has already started.
#[test]
fn a_list_waits_when_the_first_terminal_list_says_the_terminal_does_not_share() {
    let (host, tid, id) = listed_host(true);
    publish_state(&host, id, "unshared", false);
    host.publish_list(id, Some((1, list("a"))));
    let mut c = viewer(&host, "1.2.0");
    want(&mut c, Some(tid));
    assert_eq!(lists(&writer_turn(&mut c)), []);
    publish_state(&host, id, "shared", true);
    let before = frames_to(&mut c, |f| names(f).is_some_and(|n| n == ["shared"]));
    assert_eq!(lists(&before), []);
    assert_eq!(next_list(&mut c), (id, Some(list("a"))));
}

/// A list can be written ahead of a still queued "not sharing" terminal list, at which the viewer drops it. The
/// writer is held inside a batch (it needs `wants` for the screen) while sharing goes off and on again.
#[test]
fn a_list_written_before_a_queued_not_sharing_terminal_list_is_sent_again() {
    let (host, tid, id) = listed_host(true);
    let mut c = viewer(&host, "1.2.0");
    want(&mut c, Some(tid));
    assert_eq!(next_list(&mut c), (id, None));
    let (shared, wants) = {
        let reg = lock(&host.publishers.inner);
        (reg.subs[0].shared.clone(), reg.subs[0].wants.clone())
    };
    {
        let _held = lock(&wants);
        assert!(shared.queue_screen(Arc::new(ScreenSnapshot {
            id,
            generation: 1,
            cols: 4,
            lines: 2,
            rows: vec![noriba_terminal::Row::blank(4); 2],
            cursor: noriba_messaging::mirror::WireCursor {
                col: 0,
                row: 0,
                visible: false,
                style: 0,
            },
        })));
        wait_until("the writer to take the screen", || {
            shared.screens_queued.load(Ordering::Acquire) == 0
        });
        host.publishers.set_sharing(id, false);
        publish_state(&host, id, "unshared", false);
        host.publishers.set_sharing(id, true);
        publish_state(&host, id, "shared", true);
        host.publish_list(id, Some((1, list("a"))));
    }
    frames_to(&mut c, |f| names(f).is_some_and(|n| n == ["shared"]));
    assert_eq!(next_list(&mut c), (id, Some(list("a"))));
}
