//! #155: on the viewing side, a remote terminal that becomes looked at sends
//! `Seen` for its current wait, clears its own ring at once only for Done /
//! Error, and gets the ring back when the same wait turns into a kind that
//! looking does not clear.

use crate::state::project::ProjectPasscode;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use noriba_messaging::mirror::{TerminalState, Wait, WireStatus, WireWaitKind};

use crate::app::App;
use crate::messaging::mirror_watch::{InboxEvent, PeerKey, RemoteInbox};
use crate::state::ids::TerminalId;

const REMOTE_ID: [u8; 16] = [9; 16];

fn peer() -> PeerKey {
    PeerKey { instance: [7; 16] }
}

/// A focused test app with a local terminal and a shared remote terminal of a
/// peer announcing `version`; the local terminal is active and already looked
/// at, and `Seen` sends are recorded instead of reaching a host.
fn setup(version: &str) -> (App, TerminalId, TerminalId, Arc<Mutex<RemoteInbox>>) {
    let mut app = App::new_test_app().unwrap();
    let pid = app.state().active_project.expect("seeded project");
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .passcode = ProjectPasscode::set_in_store("pw-shared-secret");
    app.sync_messaging_hosts();
    let (local, _fake) = app.test_seed_fake_session();
    let rid = app.test_seed_remote_terminal(pid, 80, 24, b"$ ");
    app.state_mut()
        .remote
        .peer_mut(&peer())
        .unwrap()
        .app_version = version.into();
    let inbox = app.test_remote_inbox(pid);
    app.test_record_remote_seen();
    app.set_window_active_for_test(true);
    app.set_active_terminal(local);
    app.test_run_notification_syncs();
    (app, local, rid, inbox)
}

/// Delivers the peer's list with the remote terminal waiting (`epoch`, `kind`)
/// or not (`None`), as the watcher would.
fn list(app: &mut App, inbox: &Arc<Mutex<RemoteInbox>>, wait: Option<(u64, Option<WireWaitKind>)>) {
    let state = TerminalState {
        id: REMOTE_ID,
        name: "claude (mac)".into(),
        role: String::new(),
        cols: 80,
        lines: 24,
        status: WireStatus::Idle,
        waiting: wait.map(|(epoch, _)| Wait {
            epoch,
            age_ms: 0,
            text: None,
        }),
        shares_screen: true,
    };
    let kinds = wait
        .and_then(|(_, k)| k)
        .map(|k| vec![(REMOTE_ID, k)])
        .unwrap_or_default();
    inbox.lock().unwrap().events.push(InboxEvent::Terminals {
        peer: peer(),
        all: vec![state],
        kinds,
    });
    app.sync_remote_terminals(Instant::now());
}

fn look_at(app: &mut App, tid: TerminalId) {
    app.set_active_terminal(tid);
    app.test_run_notification_syncs();
}

fn ringed(app: &App, tid: TerminalId) -> bool {
    app.state().attention.contains_key(&tid)
}

#[test]
fn activating_a_remote_done_clears_the_ring_and_sends_seen() {
    let (mut app, _local, rid, inbox) = setup("0.5.31");
    list(&mut app, &inbox, Some((3, Some(WireWaitKind::Done))));
    assert!(ringed(&app, rid));

    look_at(&mut app, rid);

    assert!(!ringed(&app, rid), "the Done ring clears at once");
    assert_eq!(app.test_remote_seen_sent(), vec![(peer(), REMOTE_ID, 3)]);
}

#[test]
fn a_remote_permission_is_sent_but_kept() {
    let (mut app, _local, rid, inbox) = setup("0.5.31");
    list(&mut app, &inbox, Some((3, Some(WireWaitKind::Permission))));

    look_at(&mut app, rid);

    assert!(ringed(&app, rid), "looking never clears a permission wait");
    assert_eq!(app.test_remote_seen_sent(), vec![(peer(), REMOTE_ID, 3)]);
}

#[test]
fn a_legacy_remote_wait_is_sent_but_kept_until_the_publisher_clears() {
    let (mut app, _local, rid, inbox) = setup("0.5.31");
    list(&mut app, &inbox, Some((3, None)));

    look_at(&mut app, rid);

    assert!(ringed(&app, rid), "the publisher decides a legacy wait");
    assert_eq!(app.test_remote_seen_sent(), vec![(peer(), REMOTE_ID, 3)]);
    list(&mut app, &inbox, None);
    assert!(!ringed(&app, rid), "the cleared list removes it");
}

#[test]
fn an_old_peer_gets_no_seen_but_done_clears_locally() {
    let (mut app, _local, rid, inbox) = setup("0.5.30");
    list(&mut app, &inbox, Some((3, Some(WireWaitKind::Done))));

    look_at(&mut app, rid);

    assert!(!ringed(&app, rid));
    assert!(app.test_remote_seen_sent().is_empty());
}

#[test]
fn no_seen_without_a_wait() {
    let (mut app, local, rid, inbox) = setup("0.5.31");
    list(&mut app, &inbox, None);

    look_at(&mut app, rid);
    look_at(&mut app, local);
    look_at(&mut app, rid);

    assert!(app.test_remote_seen_sent().is_empty());
}

#[test]
fn a_wait_that_starts_on_the_remote_terminal_being_looked_at_stays() {
    let (mut app, _local, rid, inbox) = setup("0.5.31");
    look_at(&mut app, rid);

    list(&mut app, &inbox, Some((3, Some(WireWaitKind::Done))));
    app.test_run_notification_syncs();

    assert!(
        ringed(&app, rid),
        "as locally, a wait that starts in front stays"
    );
    assert!(app.test_remote_seen_sent().is_empty());
}

#[test]
fn a_same_epoch_turn_to_permission_brings_the_ring_back() {
    let (mut app, _local, rid, inbox) = setup("0.5.31");
    list(&mut app, &inbox, Some((3, Some(WireWaitKind::Done))));
    let since = app.state().remote.get(rid).unwrap().waiting_since;
    look_at(&mut app, rid);
    assert!(!ringed(&app, rid));

    list(&mut app, &inbox, Some((3, Some(WireWaitKind::Permission))));

    let back = app.state().attention.get(&rid).expect("the ring is back");
    assert_eq!(back.waiting_since(), since, "the wait keeps its start");
}

#[test]
fn a_same_epoch_done_list_does_not_bring_the_ring_back() {
    let (mut app, _local, rid, inbox) = setup("0.5.31");
    list(&mut app, &inbox, Some((3, Some(WireWaitKind::Done))));
    look_at(&mut app, rid);

    list(&mut app, &inbox, Some((3, Some(WireWaitKind::Done))));

    assert!(!ringed(&app, rid));
}

/// #154 review: the header age of an active remote terminal is drawn only, so a
/// hidden window does not arm it (the hidden publish wake-up would turn it into
/// a Phase A every second).
#[test]
fn a_hidden_window_does_not_arm_the_remote_header_age() {
    let (mut app, _local, rid, _inbox) = setup("0.5.31");
    look_at(&mut app, rid);
    app.frame_deadlines.disarm(crate::app::DeadlineKind::Mirror);
    app.state_mut().window_state.minimized = true;

    app.sync_remote_terminals(Instant::now());

    assert_eq!(
        app.frame_deadlines
            .deadline_of(crate::app::DeadlineKind::Mirror),
        None
    );
    app.state_mut().window_state.minimized = false;
    app.sync_remote_terminals(Instant::now());
    assert!(
        app.frame_deadlines
            .deadline_of(crate::app::DeadlineKind::Mirror)
            .is_some(),
        "a visible window still refreshes the age"
    );
}
