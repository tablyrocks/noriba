//! #474: the UI side of a remote terminal's sidebar list: from the mirror
//! inbox into the `ListHub`, and `Wants` only for terminals that share.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_messaging::mirror::{TerminalState, TerminalUuid};
use noriba_viewer::list::ListRow;

use super::remote_sync::{fixture, hello, peer, push, screen, state, terminals};
use crate::app::App;
use crate::app::ambient::FedSummary;
use crate::app::remote::REMOTE_FORGET_AFTER;
use crate::messaging::mirror_lists::RemoteList;
use crate::messaging::mirror_watch::{InboxEvent, PeerKey, RemoteInbox};
use crate::state::ids::{ProjectId, TerminalId};

const ONE: TerminalUuid = [1; 16];

fn unshared(id: TerminalUuid, name: &str) -> TerminalState {
    TerminalState {
        shares_screen: false,
        ..state(id, name, None)
    }
}

fn put_list(
    inbox: &Arc<Mutex<RemoteInbox>>,
    p: &PeerKey,
    terminal: TerminalUuid,
    labels: Option<&[&str]>,
) {
    let list = labels.map(|l| RemoteList {
        title: Some("title".into()),
        labels: l.iter().map(|s| (*s).into()).collect(),
    });
    inbox
        .lock()
        .unwrap()
        .lists
        .insert((p.clone(), terminal), list);
}

fn labels(app: &App, tid: TerminalId) -> Option<Vec<String>> {
    let list = app.state().lists.get(tid)?;
    Some(list.rows.iter().map(|r| r.label.clone()).collect())
}

/// One peer with one sharing terminal, `ONE`, already in the hub.
fn listed() -> (App, ProjectId, Arc<Mutex<RemoteInbox>>, PeerKey, TerminalId) {
    let (mut app, pid, inbox) = fixture();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    terminals(&inbox, &p, vec![state(ONE, "claude", None)]);
    app.sync_remote_terminals(Instant::now());
    let tid = app.state().remote.known(&p, ONE).expect("row");
    (app, pid, inbox, p, tid)
}

/// `listed()` with the list `["a"]` shown.
fn shown() -> (App, ProjectId, Arc<Mutex<RemoteInbox>>, PeerKey, TerminalId) {
    let (mut app, pid, inbox, p, tid) = listed();
    put_list(&inbox, &p, ONE, Some(&["a"]));
    app.sync_remote_terminals(Instant::now());
    assert_eq!(labels(&app, tid), Some(vec!["a".to_string()]));
    (app, pid, inbox, p, tid)
}

/// The `Wants` last handed to the host of `p` (none is kept for an empty one).
fn handed(app: &App, p: &PeerKey) -> Vec<TerminalUuid> {
    app.remote_last_wants
        .get(p)
        .map(|(_, w)| w.clone())
        .unwrap_or_default()
}

#[test]
fn a_list_from_the_inbox_is_stored_for_the_remote_terminal() {
    let (app, _pid, inbox, _p, tid) = shown();
    let list = app.state().lists.get(tid).unwrap();
    assert_eq!(list.title.as_deref(), Some("title"));
    assert_eq!(
        list.rows,
        vec![ListRow {
            label: "a".into(),
            insert: String::new(),
            open: None,
        }]
    );
    assert!(list.display_only && list.remote);
    assert!(inbox.lock().unwrap().lists.is_empty(), "inbox drained");
}

#[test]
fn none_removes_it() {
    let (mut app, _pid, inbox, p, tid) = shown();
    put_list(&inbox, &p, ONE, None);
    app.sync_remote_terminals(Instant::now());
    assert!(app.state().lists.get(tid).is_none());
}

#[test]
fn a_list_for_an_unknown_terminal_is_dropped() {
    let (mut app, _pid, inbox, p, tid) = listed();
    put_list(&inbox, &p, [9; 16], Some(&["a"]));
    put_list(&inbox, &peer(2), ONE, Some(&["a"]));
    assert_eq!(
        app.sync_remote_terminals(Instant::now()),
        FedSummary::default()
    );
    assert!(app.state().lists.get(tid).is_none());
    assert!(inbox.lock().unwrap().lists.is_empty());
}

#[test]
fn a_list_from_a_peer_of_another_project_is_dropped() {
    let (mut app, _alpha, _inbox_a, p, tid) = listed();
    let beta = app.state_mut().add_project("Beta".into());
    super::remote_sync::set_passcode(&mut app, beta, Some("pw-second-project"));
    app.sync_messaging_hosts();
    let inbox_b = app.test_remote_inbox(beta);
    put_list(&inbox_b, &p, ONE, Some(&["evil"]));
    app.sync_remote_terminals(Instant::now());
    assert!(app.state().lists.get(tid).is_none());
}

#[test]
fn a_list_in_the_same_pass_as_stopped_sharing_is_not_shown() {
    let (mut app, _pid, inbox, p, tid) = listed();
    terminals(&inbox, &p, vec![unshared(ONE, "claude")]);
    put_list(&inbox, &p, ONE, Some(&["a"]));
    app.sync_remote_terminals(Instant::now());
    assert!(app.state().lists.get(tid).is_none());
}

#[test]
fn a_list_in_the_same_pass_as_the_first_terminal_list_is_shown() {
    let (mut app, _pid, inbox) = fixture();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    terminals(&inbox, &p, vec![state(ONE, "claude", None)]);
    put_list(&inbox, &p, ONE, Some(&["a"]));
    app.sync_remote_terminals(Instant::now());
    let tid = app.state().remote.known(&p, ONE).expect("row");
    assert_eq!(labels(&app, tid), Some(vec!["a".to_string()]));
}

#[test]
fn stopping_sharing_removes_the_shown_list() {
    let (mut app, _pid, inbox, p, tid) = shown();
    app.set_active_terminal(tid);
    app.frame_policy.frame_presented(false, false);
    terminals(&inbox, &p, vec![unshared(ONE, "claude")]);
    app.sync_remote_terminals(Instant::now());
    assert!(app.state().lists.get(tid).is_none());
    assert!(app.frame_policy.must_be_full());
}

/// The event alone forces a full frame; the invalidation comes from `list_changed`. Windows test windows count it.
#[cfg(windows)]
#[test]
fn stopping_sharing_of_the_active_terminal_invalidates_the_window() {
    let (mut app, _pid, inbox, p, tid) = shown();
    app.set_active_terminal(tid);
    app.sync_remote_terminals(Instant::now());
    let before = app.window().test_invalidation_counts().0;
    terminals(&inbox, &p, vec![unshared(ONE, "claude")]);
    app.sync_remote_terminals(Instant::now());
    assert!(app.window().test_invalidation_counts().0 > before);
}

#[test]
fn gone_removes_the_list() {
    let (mut app, _pid, inbox, p, tid) = shown();
    push(
        &inbox,
        InboxEvent::Gone {
            peer: p.clone(),
            terminal: ONE,
        },
    );
    app.sync_remote_terminals(Instant::now());
    assert!(app.state().lists.get(tid).is_none());
}

#[test]
fn leaving_the_terminal_list_removes_the_list() {
    let (mut app, _pid, inbox, p, tid) = shown();
    terminals(&inbox, &p, Vec::new());
    app.sync_remote_terminals(Instant::now());
    assert!(app.state().lists.get(tid).is_none());
}

#[test]
fn forgetting_the_project_removes_the_list() {
    let (mut app, pid, _inbox, _p, tid) = shown();
    app.forget_remote_project(pid);
    assert!(app.state().lists.get(tid).is_none());
}

#[test]
fn a_stale_peer_keeps_its_list_and_forgetting_it_removes_it() {
    let (mut app, _pid, inbox, p, tid) = shown();
    let t0 = Instant::now();
    push(&inbox, InboxEvent::PeerLost { peer: p.clone() });
    app.sync_remote_terminals(t0);
    assert_eq!(labels(&app, tid), Some(vec!["a".to_string()]));
    app.sync_remote_terminals(t0 + REMOTE_FORGET_AFTER + Duration::from_secs(1));
    assert!(app.state().lists.get(tid).is_none());
}

#[test]
fn an_update_keeps_the_scroll() {
    let (mut app, _pid, inbox, p, tid) = shown();
    app.state_mut().lists.set_scroll_y(tid, 40.0);
    put_list(&inbox, &p, ONE, Some(&["b", "c"]));
    app.sync_remote_terminals(Instant::now());
    assert_eq!(
        labels(&app, tid),
        Some(vec!["b".to_string(), "c".to_string()])
    );
    assert_eq!(app.state().lists.get(tid).unwrap().scroll_y, 40.0);
}

#[test]
fn only_a_change_of_the_active_terminals_list_asks_for_a_frame() {
    let (mut app, _pid, inbox, p, tid) = shown();
    app.test_seed_active_terminal();
    app.sync_remote_terminals(Instant::now());
    app.frame_policy.frame_presented(false, false);
    put_list(&inbox, &p, ONE, Some(&["b"]));
    assert_eq!(
        app.sync_remote_terminals(Instant::now()),
        FedSummary::default()
    );
    assert!(!app.frame_policy.must_be_full());

    app.set_active_terminal(tid);
    app.sync_remote_terminals(Instant::now());
    app.frame_policy.frame_presented(false, false);
    put_list(&inbox, &p, ONE, Some(&["c"]));
    assert!(app.sync_remote_terminals(Instant::now()).active);
    assert!(app.frame_policy.must_be_full());

    // Nothing there to remove: no frame.
    put_list(&inbox, &p, ONE, None);
    app.sync_remote_terminals(Instant::now());
    app.frame_policy.frame_presented(false, false);
    put_list(&inbox, &p, ONE, None);
    assert_eq!(
        app.sync_remote_terminals(Instant::now()),
        FedSummary::default()
    );
    assert!(!app.frame_policy.must_be_full());
}

#[test]
fn a_local_list_is_not_touched_by_remote_lists() {
    let (mut app, _pid, inbox, p, tid) = shown();
    let local = app.test_seed_active_terminal();
    let row = ListRow {
        label: "local".into(),
        insert: "local".into(),
        open: None,
    };
    app.state_mut().lists.set(local, None, vec![row]);
    let before = app.state().lists.get(local).cloned();

    put_list(&inbox, &p, ONE, None);
    app.sync_remote_terminals(Instant::now());
    terminals(&inbox, &p, vec![unshared(ONE, "claude")]);
    app.sync_remote_terminals(Instant::now());
    push(
        &inbox,
        InboxEvent::Gone {
            peer: p.clone(),
            terminal: ONE,
        },
    );
    app.sync_remote_terminals(Instant::now());

    assert!(app.state().lists.get(tid).is_none());
    assert_eq!(app.state().lists.get(local).cloned(), before);
}

#[test]
fn a_no_screen_terminal_is_not_wanted() {
    let (mut app, _pid, inbox) = fixture();
    app.test_seed_active_terminal();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    terminals(
        &inbox,
        &p,
        vec![unshared(ONE, "a"), state([2; 16], "b", None)],
    );
    app.sync_remote_terminals(Instant::now());
    assert_eq!(app.remote_wants()[&p], vec![[2; 16]], "the cards");

    let tid = app.state().remote.known(&p, ONE).expect("row");
    app.set_active_terminal(tid);
    assert_eq!(app.remote_wants()[&p], vec![[2; 16]], "the active one");
}

#[test]
fn wants_change_when_sharing_starts() {
    let (mut app, _pid, inbox) = fixture();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    terminals(&inbox, &p, vec![unshared(ONE, "a")]);
    app.sync_remote_terminals(Instant::now());
    let tid = app.state().remote.known(&p, ONE).expect("row");
    app.set_active_terminal(tid);
    app.sync_remote_terminals(Instant::now());
    assert_eq!(app.remote_wants().get(&p), Some(&Vec::new()));
    assert!(handed(&app, &p).is_empty());

    terminals(&inbox, &p, vec![state(ONE, "a", None)]);
    app.sync_remote_terminals(Instant::now());
    assert_eq!(app.remote_wants()[&p], vec![ONE]);
    assert_eq!(handed(&app, &p), vec![ONE]);
}

/// A peer sends `List`, then "not shared", then "shared" again, drained apart:
/// the list goes, and the `Wants` change both times so the peer sends it anew.
#[test]
fn sharing_off_and_on_again_drops_the_list_and_asks_for_it_again() {
    let (mut app, _pid, inbox, p, tid) = shown();
    app.set_active_terminal(tid);
    app.sync_remote_terminals(Instant::now());
    assert_eq!(handed(&app, &p), vec![ONE]);

    terminals(&inbox, &p, vec![unshared(ONE, "claude")]);
    app.sync_remote_terminals(Instant::now());
    assert!(app.state().lists.get(tid).is_none());
    assert!(handed(&app, &p).is_empty());

    terminals(&inbox, &p, vec![state(ONE, "claude", None)]);
    app.sync_remote_terminals(Instant::now());
    assert!(app.state().lists.get(tid).is_none());
    assert_eq!(handed(&app, &p), vec![ONE]);
}

#[test]
fn closing_a_remote_list_does_nothing() {
    let (mut app, _pid, _inbox, _p, tid) = shown();
    app.set_active_terminal(tid);
    let rev = app.state().lists.get(tid).unwrap().rev;
    app.close_list(rev);
    assert_eq!(labels(&app, tid), Some(vec!["a".to_string()]));
}

#[test]
fn a_screen_and_a_list_of_one_pass_both_arrive() {
    let (mut app, _pid, inbox, p, tid) = listed();
    inbox
        .lock()
        .unwrap()
        .screens
        .insert((p.clone(), ONE), screen(80, 24, 1));
    put_list(&inbox, &p, ONE, Some(&["a"]));
    app.sync_remote_terminals(Instant::now());
    assert_eq!(app.state().remote.get(tid).unwrap().rows.len(), 24);
    assert_eq!(labels(&app, tid), Some(vec!["a".to_string()]));
}
