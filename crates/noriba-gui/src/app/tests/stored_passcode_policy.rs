//! #357 Task 27c: a passcode already in the OS store that fails the policy (spec 5.8 "すでに保存されている、決まりに
//! 合わないパスコード"). It stays in the store, the project runs no messaging, its saved joins wait like those of a project
//! without a passcode, the user is told once per project and app run, every `noriba-cli` messaging command answers
//! `POLICY_CLI_ERROR`, and `msg leave` still works (and is saved) without a host. A compliant passcode brings it back.

use noriba_config::passcode_policy::{POLICY_CLI_ERROR, PolicyError};
use noriba_viewer::protocol::IpcRequest;
use uuid::Uuid;

use crate::app::App;
use crate::os_notify::{NotifyKey, OsNotifyAvailability, OsNotifyCommand};
use crate::passcode_store::{FakeCall, FakeStore};
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::modal::Modal;
use crate::state::persist::SaveHandle;
use crate::state::project::ProjectPasscode;

/// Passes the policy for the project "Gamma" (10+ characters, not common, not containing the name).
const GOOD: &str = "compliant-pass-27c";
/// Fails it: nine characters.
const SHORT: &str = "short-27c";

fn set_passcode(app: &mut App, pid: ProjectId, passcode: ProjectPasscode) {
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .expect("project")
        .passcode = passcode;
}

/// A non-default project "Gamma" with a passcode, one terminal and (when `join`) its join saved in the workspace.
fn fixture(passcode: &str, join: bool) -> (App, ProjectId, TerminalId) {
    let mut app = App::new_test_app().unwrap();
    let pid = app.state_mut().add_project("Gamma".into());
    set_passcode(&mut app, pid, ProjectPasscode::set_in_store(passcode));
    app.state_mut().set_active_project(pid);
    let tid = app.test_seed_active_terminal();
    if join {
        app.state_mut().find_terminal_mut(tid).unwrap().messaging =
            Some(noriba_config::workspace::PersistedMessagingJoin {
                role: "unsaved-role-27c".into(),
                desc: None,
                auto_enter: false,
                raw: true,
                share_screen: false,
            });
    }
    (app, pid, tid)
}

fn hosts(app: &App) -> Vec<ProjectId> {
    app.messaging_hosts().keys().copied().collect()
}

fn persisted_role(app: &App, tid: TerminalId) -> Option<String> {
    app.state()
        .find_terminal(tid)
        .and_then(|t| t.messaging.as_ref().map(|m| m.role.clone()))
}

fn enable_notices(app: &mut App) {
    app.settings.notification.os_notifications = true;
    app.window()
        .test_set_os_notify_availability(OsNotifyAvailability::Available);
    let _ = app.window().test_os_notify_commands();
}

fn posted(app: &App) -> Vec<NotifyKey> {
    app.window()
        .test_os_notify_commands()
        .iter()
        .filter_map(|c| match c {
            OsNotifyCommand::Post { key, .. } => Some(*key),
            _ => None,
        })
        .collect()
}

fn id(tid: TerminalId) -> String {
    tid.into_uuid().to_string()
}

#[test]
fn a_non_compliant_stored_passcode_is_kept_in_the_store_and_starts_no_messaging() {
    let mut app = App::new_test_app().unwrap();
    let pid = app.state_mut().add_project("Gamma".into());
    set_passcode(&mut app, pid, ProjectPasscode::Loading);
    let uuid: Uuid = pid.into_uuid();
    let fake = FakeStore::new().with_entry(uuid, SHORT);
    app.test_use_passcode_store(fake.clone());
    app.test_drain_passcode_store();
    assert_eq!(
        app.state()
            .projects
            .iter()
            .find(|p| p.id == pid)
            .unwrap()
            .passcode,
        ProjectPasscode::set_in_store(SHORT),
        "the stored value is loaded as it is"
    );
    app.sync_messaging_hosts();
    app.test_drain_passcode_store();
    assert!(hosts(&app).is_empty(), "no messaging for it");
    assert_eq!(app.ensure_messaging_host(pid), Err(POLICY_CLI_ERROR.into()));
    assert_eq!(
        fake.entries().get(&uuid).map(String::as_str),
        Some(SHORT),
        "never discarded"
    );
    assert!(
        !fake
            .calls()
            .iter()
            .any(|c| matches!(c, FakeCall::Remove(_) | FakeCall::Set(_))),
        "the store was only read: {:?}",
        fake.calls()
    );
    assert_eq!(
        app.state()
            .projects
            .iter()
            .find(|p| p.id == pid)
            .unwrap()
            .passcode,
        ProjectPasscode::set_in_store(SHORT),
        "still the project's passcode"
    );
}

#[test]
fn each_way_a_passcode_fails_the_policy_keeps_messaging_off() {
    for bad in [
        SHORT,
        "qwerty123456789",
        "my-gamma-secret-1",
        "   short-27c    ",
    ] {
        let (mut app, pid, _) = fixture(bad, false);
        app.sync_messaging_hosts();
        assert!(hosts(&app).is_empty(), "{bad:?}");
        assert_eq!(app.no_host_reason(pid), POLICY_CLI_ERROR, "{bad:?}");
    }
}

#[test]
fn a_stored_passcode_with_surrounding_spaces_is_checked_and_used_trimmed() {
    // Ten characters only because of the spaces: trimmed it is nine, so it fails.
    let (mut app, pid, _) = fixture("  short-27c  ", false);
    app.sync_messaging_hosts();
    assert!(hosts(&app).is_empty());
    assert_eq!(app.no_host_reason(pid), POLICY_CLI_ERROR);
    // A compliant one with spaces runs, in the epoch of its trimmed form (no new epoch for the same passcode).
    let (mut app, pid, _) = fixture(&format!("  {GOOD}  "), false);
    app.sync_messaging_hosts();
    assert_eq!(hosts(&app), vec![pid]);
    let epoch = app.messaging_hosts()[&pid].guard().epoch();
    set_passcode(&mut app, pid, ProjectPasscode::set_in_store(GOOD));
    app.sync_messaging_hosts();
    assert_eq!(app.messaging_hosts()[&pid].guard().epoch(), epoch);
}

#[test]
fn saved_joins_stay_and_a_compliant_passcode_restores_them() {
    let (mut app, pid, tid) = fixture(GOOD, true);
    app.sync_messaging_hosts();
    assert_eq!(hosts(&app), vec![pid]);
    assert!(app.messaging_hosts()[&pid].get_info(tid).is_some());
    set_passcode(&mut app, pid, ProjectPasscode::set_in_store(SHORT));
    app.sync_messaging_hosts();
    assert!(hosts(&app).is_empty(), "the weak passcode ended messaging");
    assert_eq!(
        persisted_role(&app, tid).as_deref(),
        Some("unsaved-role-27c"),
        "the saved join waits"
    );
    set_passcode(&mut app, pid, ProjectPasscode::set_in_store(GOOD));
    app.sync_messaging_hosts();
    assert_eq!(hosts(&app), vec![pid], "a compliant passcode restores it");
    assert!(
        app.messaging_hosts()[&pid].get_info(tid).is_some(),
        "and the terminal is joined again from its saved join"
    );
}

#[test]
fn a_running_host_leaves_service_when_the_stored_passcode_stops_passing() {
    let (mut app, pid, _) = fixture(GOOD, false);
    app.sync_messaging_hosts();
    let epoch = app.messaging_nets[&pid].guard.live_epoch();
    set_passcode(&mut app, pid, ProjectPasscode::set_in_store(SHORT));
    app.sync_messaging_hosts();
    assert!(hosts(&app).is_empty());
    assert!(
        app.messaging_nets[&pid].guard.live_epoch() > epoch,
        "its epoch ended through the epoch path"
    );
}

#[test]
fn the_policy_notice_is_posted_once_per_project_and_app_run_under_its_policy_key() {
    let (mut app, pid, _) = fixture(SHORT, false);
    enable_notices(&mut app);
    app.render().unwrap();
    assert_eq!(posted(&app), vec![NotifyKey::PasscodePolicy(pid)]);
    app.render().unwrap();
    assert!(posted(&app).is_empty(), "a second frame posts nothing");
    // Another weak passcode in the same run is not told again either.
    set_passcode(&mut app, pid, ProjectPasscode::set_in_store("another-1"));
    app.render().unwrap();
    assert!(posted(&app).is_empty(), "once per project and run");
}

#[test]
fn a_compliant_project_is_not_notified_and_nothing_is_posted_while_notices_are_off() {
    let (mut app, _, _) = fixture(GOOD, false);
    enable_notices(&mut app);
    app.render().unwrap();
    assert!(posted(&app).is_empty());
    for (setting, availability) in [
        (false, OsNotifyAvailability::Available),
        (
            true,
            OsNotifyAvailability::Unavailable(crate::os_notify::UnavailableReason::DeniedBySystem),
        ),
    ] {
        let (mut app, _, _) = fixture(SHORT, false);
        app.settings.notification.os_notifications = setting;
        app.window().test_set_os_notify_availability(availability);
        let _ = app.window().test_os_notify_commands();
        app.render().unwrap();
        assert!(posted(&app).is_empty(), "{setting} {availability:?}");
    }
}

#[test]
fn the_collision_notice_does_not_hide_the_passcode_notice() {
    // Two projects with one name once normalized, the first also with a weak passcode.
    let mut app = App::new_test_app().unwrap();
    let a = app.state_mut().add_project("Caf\u{e9}".into());
    set_passcode(&mut app, a, ProjectPasscode::set_in_store(SHORT));
    let b = app.state_mut().add_project("CAFE\u{301}".into());
    set_passcode(&mut app, b, ProjectPasscode::set_in_store(GOOD));
    enable_notices(&mut app);
    app.render().unwrap();
    let mut first = posted(&app);
    first.sort_by_key(|k| format!("{k:?}"));
    let mut want = vec![NotifyKey::PasscodePolicy(a), NotifyKey::PasscodePolicy(b)];
    want.sort_by_key(|k| format!("{k:?}"));
    assert_eq!(first, want, "the collision is told for both, once");
    // The collision ends: the weak passcode of `a` is a reason of its own, told now, once.
    app.state_mut()
        .rename_project(b, "Brasserie".into())
        .unwrap();
    app.render().unwrap();
    assert_eq!(posted(&app), vec![NotifyKey::PasscodePolicy(a)]);
    app.render().unwrap();
    assert!(posted(&app).is_empty());
}

#[test]
fn every_messaging_command_answers_the_policy_error_and_changes_nothing() {
    let (mut app, pid, tid) = fixture(SHORT, true);
    let t = id(tid);
    let requests = [
        IpcRequest::MsgList {
            terminal: t.clone(),
            role_filter: None,
        },
        IpcRequest::MsgSend {
            terminal: t.clone(),
            target_id: Some("abc".into()),
            target_role: None,
            message: "hi".into(),
            no_enter: false,
            all: false,
            wait_secs: None,
        },
        IpcRequest::MsgStatus {
            terminal: t.clone(),
        },
        IpcRequest::MsgJoin {
            terminal: t.clone(),
            role: "dev".into(),
            desc: None,
            auto_enter: false,
            raw: true,
            share_screen: false,
        },
        IpcRequest::TerminalOpen {
            terminal: t.clone(),
            shell: None,
            cwd: None,
            command: vec![],
            close_on_exit: false,
            role: Some("worker".into()),
            desc: None,
            auto_enter: false,
            raw: true,
            share_screen: false,
            background: true,
        },
    ];
    let terminals = app
        .state()
        .projects
        .iter()
        .find(|p| p.id == pid)
        .unwrap()
        .terminals
        .len();
    for req in requests {
        let name = format!("{req:?}");
        let resp = app.handle_ipc_request(req);
        assert!(!resp.ok, "{name}");
        assert_eq!(resp.error.as_deref(), Some(POLICY_CLI_ERROR), "{name}");
    }
    assert!(hosts(&app).is_empty());
    assert_eq!(
        app.state()
            .projects
            .iter()
            .find(|p| p.id == pid)
            .unwrap()
            .terminals
            .len(),
        terminals,
        "a refused terminal open opens nothing"
    );
    assert_eq!(
        persisted_role(&app, tid).as_deref(),
        Some("unsaved-role-27c"),
        "a refused join changes no saved join"
    );
}

#[test]
fn msg_leave_works_without_a_host_and_is_saved() {
    let (mut app, _, tid) = fixture(SHORT, true);
    let dir = tempfile::TempDir::new().unwrap();
    let file = dir.path().join("workspace.toml");
    app.save = Some(SaveHandle::spawn(file.clone()));
    app.test_flush_saves();
    let before = std::fs::read_to_string(&file).unwrap();
    assert!(before.contains("unsaved-role-27c"), "{before}");
    assert!(hosts(&app).is_empty(), "no host: the passcode is weak");
    let resp = app.handle_ipc_request(IpcRequest::MsgLeave { terminal: id(tid) });
    assert!(resp.ok, "{resp:?}");
    assert_eq!(persisted_role(&app, tid), None, "the join is cleared");
    // Only what the leave itself marked is written now: no `test_flush_saves`, which would mark it by itself.
    app.save.as_ref().unwrap().flush_sync();
    let after = std::fs::read_to_string(&file).unwrap();
    assert!(
        !after.contains("unsaved-role-27c"),
        "saved without it: {after}"
    );
    app.test_shutdown_saves();
}

#[test]
fn the_project_dialog_opened_on_a_stored_weak_passcode_shows_why() {
    let passcode = ProjectPasscode::set_in_store(SHORT);
    let modal = Modal::rename_project(ProjectId::new(), "Gamma", &passcode);
    assert_eq!(modal.passcode_policy_error(), Some(PolicyError::TooShort));
    let passcode = ProjectPasscode::set_in_store(GOOD);
    let modal = Modal::rename_project(ProjectId::new(), "Gamma", &passcode);
    assert_eq!(modal.passcode_policy_error(), None);
}
