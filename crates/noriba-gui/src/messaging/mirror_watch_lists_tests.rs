//! Tests of the sidebar lists a watcher takes from a peer (#474).

use super::fake::*;
use super::*;
use noriba_messaging::mirror::WireList;
use std::sync::OnceLock;

/// The terminal the fake names in its first list.
const LISTED: TerminalUuid = [7; 16];
const WAIT: Duration = Duration::from_secs(5);

fn peer() -> PeerKey {
    PeerKey { instance: PEER }
}

fn frame(terminal: TerminalUuid, label: &str) -> MirrorFrame {
    MirrorFrame::List {
        terminal,
        list: Some(WireList {
            title: Some("title".into()),
            labels: vec![label.into()],
        }),
    }
}

fn checked(label: &str) -> Option<RemoteList> {
    Some(RemoteList {
        title: Some("title".into()),
        labels: vec![label.into()],
    })
}

fn pending(r: &Rig, terminal: TerminalUuid) -> Option<Option<RemoteList>> {
    lock(&r.inbox).lists.get(&(peer(), terminal)).cloned()
}

fn wait_for_list(r: &Rig, terminal: TerminalUuid, expected: Option<RemoteList>) {
    wait_until("the list in the inbox", WAIT, || {
        pending(r, terminal) == Some(expected.clone())
    });
}

fn session() -> (Fake, Rig) {
    let f = fake(PEER);
    let r = rig();
    r.see("a", f.port);
    (f, r)
}

#[test]
fn a_list_of_a_listed_terminal_reaches_the_inbox() {
    let (f, r) = session();
    f.send(frame(LISTED, "a"));
    wait_for_list(&r, LISTED, checked("a"));
}

#[test]
fn a_list_of_a_terminal_the_peer_never_listed_is_ignored() {
    let (f, r) = session();
    f.send(frame([9; 16], "made up"));
    f.send(frame(LISTED, "a"));
    wait_for_list(&r, LISTED, checked("a"));
    assert_eq!(pending(&r, [9; 16]), None);
}

#[test]
fn a_list_that_fails_the_checks_replaces_the_older_one_with_none() {
    let (f, r) = session();
    f.send(frame(LISTED, "a"));
    wait_for_list(&r, LISTED, checked("a"));
    f.send(frame(LISTED, "a\u{202e}b"));
    wait_for_list(&r, LISTED, None);
}

#[test]
fn a_list_the_peer_cleared_replaces_the_older_one_with_none() {
    let (f, r) = session();
    f.send(frame(LISTED, "a"));
    wait_for_list(&r, LISTED, checked("a"));
    f.send(MirrorFrame::List {
        terminal: LISTED,
        list: None,
    });
    wait_for_list(&r, LISTED, None);
}

#[test]
fn gone_drops_the_pending_list() {
    let (f, r) = session();
    f.send(frame(LISTED, "a"));
    wait_for_list(&r, LISTED, checked("a"));
    f.send(MirrorFrame::Gone { terminal: LISTED });
    wait_until("the Gone event", WAIT, || {
        lock(&r.inbox)
            .events
            .iter()
            .any(|e| matches!(e, InboxEvent::Gone { .. }))
    });
    assert_eq!(pending(&r, LISTED), None);
}

#[test]
fn a_lost_session_drops_the_pending_lists() {
    let (f, r) = session();
    f.send(frame(LISTED, "a"));
    wait_for_list(&r, LISTED, checked("a"));
    f.close_gate.store(true, Ordering::Relaxed);
    wait_until("PeerLost", WAIT, || {
        lock(&r.inbox)
            .events
            .iter()
            .any(|e| matches!(e, InboxEvent::PeerLost { .. }))
    });
    assert_eq!(pending(&r, LISTED), None);
}

#[test]
fn forgetting_a_peer_drops_its_pending_lists() {
    let (f, r) = session();
    f.send(frame(LISTED, "a"));
    wait_for_list(&r, LISTED, checked("a"));
    r._watcher.forget_peer(&peer());
    assert_eq!(pending(&r, LISTED), None);
}

#[test]
fn a_list_wakes_the_ui() {
    let inbox: Arc<OnceLock<Arc<Mutex<RemoteInbox>>>> = Arc::default();
    let woken_with_a_list = Arc::new(AtomicBool::new(false));
    let wake: WakeFn = {
        let (inbox, woken) = (inbox.clone(), woken_with_a_list.clone());
        Arc::new(move || {
            if inbox.get().is_some_and(|i| !lock(i).lists.is_empty()) {
                woken.store(true, Ordering::Release);
            }
        })
    };
    let f = fake(PEER);
    let r = rig_with_wake(HostParts::many_sessions(), WatchTimings::default(), wake);
    inbox.set(r.inbox.clone()).expect("set once");
    r.see("a", f.port);
    f.send(frame(LISTED, "a"));
    wait_until("a wake that finds the list", WAIT, || {
        woken_with_a_list.load(Ordering::Acquire)
    });
}

#[test]
fn a_new_terminal_list_drops_pending_lists_of_terminals_it_no_longer_names() {
    let (f, r) = session();
    f.send(frame(LISTED, "a"));
    wait_for_list(&r, LISTED, checked("a"));
    f.send(MirrorFrame::Terminals {
        all: vec![terminal(8)],
    });
    f.send(frame([8; 16], "b"));
    wait_for_list(&r, [8; 16], checked("b"));
    assert_eq!(pending(&r, LISTED), None);
}

#[test]
fn dropping_one_peers_pending_lists_leaves_the_other_peers() {
    let shared = test_shared();
    let (a, b) = (PeerKey { instance: [1; 16] }, PeerKey { instance: [2; 16] });
    let fill = || {
        shared.put_list(&a, LISTED, checked("a"));
        shared.put_list(&b, LISTED, checked("b"));
    };
    let lists = || lock(&shared.inbox).lists.clone();
    let only_b = HashMap::from([((b.clone(), LISTED), checked("b"))]);

    // `Gone`, the end of a session, and a terminal list that no longer names the terminal.
    fill();
    shared.drop_screens(&a, Some(LISTED));
    assert_eq!(lists(), only_b);
    fill();
    shared.drop_screens(&a, None);
    assert_eq!(lists(), only_b);
    fill();
    shared.retain_lists(&a, &HashSet::new());
    assert_eq!(lists(), only_b);
}
