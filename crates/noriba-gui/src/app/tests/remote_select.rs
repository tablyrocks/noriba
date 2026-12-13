//! #87 Task 12: selection and notification labels reach remote terminals
//! (spec §2.4); a remote id is never persisted.

use crate::state::project::ProjectPasscode;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use noriba_messaging::mirror::{HostOs, TerminalState, TerminalUuid, Wait, WireStatus};

use crate::app::App;
use crate::messaging::mirror_watch::{InboxEvent, PeerKey, RemoteInbox};
use crate::os_notify::OsNotifyCommand;
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::persist;
use crate::state::project::{TerminalSpec, TerminalStatus};
use crate::state::shell_choice::ShellChoice;

fn fixture() -> (App, ProjectId, Arc<Mutex<RemoteInbox>>) {
    let mut app = App::new_test_app().unwrap();
    let pid = app.state().active_project.expect("seeded project");
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .passcode = ProjectPasscode::set_in_store("pw-shared-secret");
    app.sync_messaging_hosts();
    let inbox = app.test_remote_inbox(pid);
    (app, pid, inbox)
}

fn peer(n: u8) -> PeerKey {
    PeerKey { instance: [n; 16] }
}

fn state(id: TerminalUuid, name: &str, waiting: Option<Wait>) -> TerminalState {
    TerminalState {
        id,
        name: name.into(),
        role: "mac".into(),
        cols: 80,
        lines: 24,
        status: WireStatus::Idle,
        waiting,
        shares_screen: true,
    }
}

/// Feed `peer(1)` ("penkichi", macOS) with `all` and run Phase A's remote sync.
fn feed(app: &mut App, inbox: &Arc<Mutex<RemoteInbox>>, all: Vec<TerminalState>) {
    let mut inbox = inbox.lock().unwrap();
    inbox.events.push(InboxEvent::Hello {
        peer: peer(1),
        host: "penkichi".into(),
        os: HostOs::MacOs,
        app_version: "0.5.17".into(),
    });
    inbox.events.push(InboxEvent::Terminals {
        peer: peer(1),
        all,
        kinds: Vec::new(),
    });
    drop(inbox);
    app.sync_remote_terminals(Instant::now());
}

fn remote_ids(app: &App, pid: ProjectId) -> Vec<TerminalId> {
    app.state().remote.of_project(pid).map(|t| t.id).collect()
}

fn push_local(app: &mut App, pid: ProjectId, name: &str) -> TerminalId {
    let id = TerminalId::new();
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .terminals
        .push(TerminalSpec {
            home: None,
            id,
            shell: ShellChoice::Wsl { distribution: None },
            name: name.into(),
            cwd: None,
            status: TerminalStatus::Alive,
            messaging: None,
        });
    id
}

#[test]
fn a_remote_terminal_can_become_active() {
    let (mut app, pid, inbox) = fixture();
    feed(&mut app, &inbox, vec![state([1; 16], "claude", None)]);
    let rid = remote_ids(&app, pid)[0];
    app.state_mut().active_project = None;
    app.state_mut().active_terminal = None;

    app.set_active_terminal(rid);

    assert_eq!(app.state().active_terminal, Some(rid));
    assert_eq!(app.state().active_project, Some(pid));
}

#[test]
fn a_remote_wait_notification_has_a_label_and_its_click_selects_it() {
    let (mut app, pid, inbox) = fixture();
    app.set_window_active_for_test(false);
    let _ = app.window().test_os_notify_commands();
    let wait = Wait {
        epoch: 1,
        age_ms: 0,
        text: Some("Allow edit?".into()),
    };
    feed(&mut app, &inbox, vec![state([1; 16], "claude", Some(wait))]);
    let rid = remote_ids(&app, pid)[0];
    app.test_run_notification_syncs();

    let titles: Vec<String> = app
        .window()
        .test_os_notify_commands()
        .into_iter()
        .filter_map(|c| match c {
            OsNotifyCommand::Post { title, .. } => Some(title),
            _ => None,
        })
        .collect();
    assert_eq!(titles.len(), 1, "{titles:?}");
    assert!(
        titles[0].contains("🍎 penkichi · claude"),
        "label was {:?}",
        titles[0]
    );

    app.state_mut().active_terminal = None;
    app.on_os_notification_clicked(rid);
    assert_eq!(app.state().active_terminal, Some(rid));
}

#[test]
fn preview_visibility_counts_remote_rows() {
    let (mut app, pid, inbox) = fixture();
    // The seeded project may already hold terminals: top up to exactly 3.
    let have = app
        .state()
        .projects
        .iter()
        .find(|p| p.id == pid)
        .unwrap()
        .terminals
        .len();
    for i in have..3 {
        push_local(&mut app, pid, &format!("local{i}"));
    }
    feed(
        &mut app,
        &inbox,
        vec![state([1; 16], "a", None), state([2; 16], "b", None)],
    );
    let rows = app.state().terminal_rows(pid);
    assert_eq!(rows.len(), 5);
    assert_eq!(&rows[3..], remote_ids(&app, pid).as_slice());
    app.state_mut().preview_visible_count = 2;
    app.state_mut().preview_scroll_offset = 0;

    app.set_active_terminal(rows[4]);

    assert_eq!(app.state().preview_scroll_offset, 3);
}

#[test]
fn jump_to_next_waiting_reaches_a_remote_terminal() {
    let (mut app, pid, inbox) = fixture();
    let wait = Wait {
        epoch: 1,
        age_ms: 0,
        text: None,
    };
    feed(&mut app, &inbox, vec![state([1; 16], "claude", Some(wait))]);
    let rid = remote_ids(&app, pid)[0];
    app.state_mut().active_terminal = None;

    assert!(app.jump_to_next_waiting());

    assert_eq!(app.state().active_terminal, Some(rid));
    assert_eq!(app.state().active_project, Some(pid));
}

#[test]
fn a_remote_active_terminal_is_never_persisted() {
    let (mut app, pid, inbox) = fixture();
    feed(&mut app, &inbox, vec![state([1; 16], "claude", None)]);
    let rid = remote_ids(&app, pid)[0];
    app.set_active_terminal(rid);

    let snap = persist::snapshot(app.state());

    assert_eq!(snap.active_terminal, None);
    assert_eq!(snap.active_project, Some(pid.into_uuid()));
}

#[test]
fn losing_the_active_remote_terminal_falls_back_to_a_local_one() {
    let (mut app, pid, inbox) = fixture();
    let local = push_local(&mut app, pid, "first-local");
    let first_local = app
        .state()
        .projects
        .iter()
        .find(|p| p.id == pid)
        .unwrap()
        .terminals[0]
        .id;
    let _ = local;
    feed(&mut app, &inbox, vec![state([1; 16], "claude", None)]);
    let rid = remote_ids(&app, pid)[0];
    app.set_active_terminal(rid);

    feed(&mut app, &inbox, vec![]);

    assert!(app.state().remote.get(rid).is_none());
    assert_eq!(app.state().active_terminal, Some(first_local));
}

#[test]
fn a_workspace_saved_with_a_remote_terminal_active_restores_the_first_local_terminal() {
    let (mut app, pid, inbox) = fixture();
    push_local(&mut app, pid, "local");
    let first_local = app
        .state()
        .projects
        .iter()
        .find(|p| p.id == pid)
        .unwrap()
        .terminals[0]
        .id;
    feed(&mut app, &inbox, vec![state([1; 16], "claude", None)]);
    let rid = remote_ids(&app, pid)[0];
    app.set_active_terminal(rid);

    let restored =
        crate::state::app_state::AppState::from_workspace(&persist::snapshot(app.state()));

    assert_eq!(restored.active_project, Some(pid));
    assert_eq!(restored.active_terminal, Some(first_local));
}

#[test]
fn the_next_button_scrolls_onto_the_remote_cards() {
    use crate::dispatch::WidgetAction;

    let (mut app, pid, inbox) = fixture();
    let have = app
        .state()
        .projects
        .iter()
        .find(|p| p.id == pid)
        .unwrap()
        .terminals
        .len();
    for i in have..3 {
        push_local(&mut app, pid, &format!("local{i}"));
    }
    feed(
        &mut app,
        &inbox,
        vec![state([1; 16], "a", None), state([2; 16], "b", None)],
    );
    let rows = app.state().terminal_rows(pid);
    assert_eq!(rows.len(), 5, "3 local + 2 remote cards");
    app.state_mut().preview_visible_count = 4;
    app.state_mut().preview_scroll_offset = 0;

    app.dispatch(WidgetAction::CarouselNext);

    let state = app.state();
    assert_eq!(state.preview_scroll_offset, 1, "› moved one card");
    let visible = state.preview_scroll_offset..state.preview_scroll_offset + 4;
    assert!(visible.contains(&4), "the 5th (remote) card is visible");
    assert_eq!(rows[4], remote_ids(&app, pid)[1]);

    // The last full page is the bound: another › stays put.
    app.dispatch(WidgetAction::CarouselNext);
    assert_eq!(app.state().preview_scroll_offset, 1);
}
