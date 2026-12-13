//! #357 Task 27b: project names that collide after trim + NFC + Unicode lowercase (spec 5.8). The dialog refuses
//! such a name; projects that already collide (made by an older version) run messaging for none of them, the user
//! is told once per app run like for a passcode that fails the policy, and renaming one brings messaging back
//! through the normal credential epoch path.

use crate::app::App;
use crate::app::messaging::NAME_COLLISION;
use crate::app::messaging_epoch::EpochStep;
use crate::os_notify::{NotifyKey, OsNotifyAvailability, OsNotifyCommand, UnavailableReason};
use crate::state::ids::ProjectId;
use crate::state::modal::Modal;
use crate::state::project::ProjectPasscode;

const PASS: &str = "collision-test-pass-7";

fn add(app: &mut App, name: &str, passcode: Option<&str>) -> ProjectId {
    let pid = app.state_mut().add_project(name.into());
    set_passcode(app, pid, passcode);
    pid
}

fn set_passcode(app: &mut App, pid: ProjectId, passcode: Option<&str>) {
    let p = app
        .state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .expect("project");
    p.passcode = passcode.map_or(ProjectPasscode::None, ProjectPasscode::set_in_store);
}

fn rename(app: &mut App, pid: ProjectId, name: &str) {
    app.state_mut().rename_project(pid, name.into()).unwrap();
}

fn hosts(app: &App) -> Vec<ProjectId> {
    let mut v: Vec<_> = app.messaging_hosts().keys().copied().collect();
    v.sort_by_key(|p| p.into_uuid());
    v
}

/// "Café" in NFC and "CAFE\u{301}" (NFD, upper case): the same name for the key derivation and for this check.
const NFC: &str = "Caf\u{e9}";
const NFD_UPPER: &str = "CAFE\u{301}";

fn two_colliding() -> (App, ProjectId, ProjectId) {
    let mut app = App::new_test_app().unwrap();
    let a = add(&mut app, NFC, Some(PASS));
    let b = add(&mut app, NFD_UPPER, Some(PASS));
    (app, a, b)
}

fn drain_commands(app: &App) {
    let _ = app.window().test_os_notify_commands();
}

fn posted_keys(cmds: &[OsNotifyCommand]) -> Vec<NotifyKey> {
    cmds.iter()
        .filter_map(|c| match c {
            OsNotifyCommand::Post { key, .. } => Some(*key),
            _ => None,
        })
        .collect()
}

#[test]
fn the_new_project_dialog_refuses_a_name_that_collides_after_normalization() {
    let mut app = App::new_test_app().unwrap();
    add(&mut app, NFC, None);
    let before = app.state().projects.len();
    for clash in [NFD_UPPER, "  caf\u{e9}  ", "CAF\u{c9}"] {
        app.push_modal(Modal::new_project());
        {
            let field = app
                .state_mut()
                .modal_stack
                .last_mut()
                .unwrap()
                .text_field_mut()
                .unwrap();
            for c in clash.chars() {
                field.insert_char(c);
            }
        }
        refused(&mut app, clash);
        assert_eq!(app.state().projects.len(), before, "{clash:?} was refused");
        app.state_mut().modal_stack.clear();
    }
}

#[test]
fn the_rename_dialog_refuses_a_collision_but_allows_the_projects_own_name() {
    let mut app = App::new_test_app().unwrap();
    add(&mut app, NFC, None);
    let pid = add(&mut app, "Other", None);
    app.push_modal(Modal::rename_project(pid, "Other", &ProjectPasscode::None));
    {
        let field = app
            .state_mut()
            .modal_stack
            .last_mut()
            .unwrap()
            .text_field_mut()
            .unwrap();
        field.select_all();
        field.delete_backward();
        for c in NFD_UPPER.chars() {
            field.insert_char(c);
        }
    }
    refused(&mut app, NFD_UPPER);
    let name = |app: &App| {
        app.state()
            .projects
            .iter()
            .find(|p| p.id == pid)
            .unwrap()
            .name
            .clone()
    };
    assert_eq!(name(&app), "Other", "the colliding rename was refused");
    assert!(!app.state().project_name_conflict("OTHER", Some(pid)));
}

#[test]
fn colliding_projects_start_messaging_for_none_of_them() {
    let (mut app, a, b) = two_colliding();
    let c = add(&mut app, "Unrelated", Some(PASS));
    app.sync_messaging_hosts();
    assert_eq!(hosts(&app), vec![c], "only the project with a unique name");
    for pid in [a, b] {
        assert_eq!(app.ensure_messaging_host(pid), Err(NAME_COLLISION.into()));
        assert_eq!(app.no_host_reason(pid), NAME_COLLISION);
    }
}

#[test]
fn the_collision_reason_comes_before_a_missing_passcode() {
    let mut app = App::new_test_app().unwrap();
    let a = add(&mut app, NFC, None);
    add(&mut app, NFD_UPPER, Some(PASS));
    assert_eq!(app.no_host_reason(a), NAME_COLLISION);
}

#[test]
fn a_running_epoch_ends_when_its_project_comes_to_collide() {
    let mut app = App::new_test_app().unwrap();
    let a = add(&mut app, "Alpha", Some(PASS));
    let b = add(&mut app, "Beta", Some(PASS));
    app.sync_messaging_hosts();
    assert_eq!(hosts(&app).len(), 2);
    let epoch_before = app.messaging_nets[&b].guard.live_epoch();
    rename(&mut app, b, "ALPHA");
    app.sync_messaging_hosts();
    assert!(hosts(&app).is_empty(), "both hosts left service");
    let _ = a;
    assert!(
        app.messaging_nets[&b].guard.live_epoch() > epoch_before,
        "the colliding project's epoch ended through the epoch path"
    );
}

#[test]
fn renaming_one_restores_messaging_for_both_through_a_new_epoch() {
    let mut app = App::new_test_app().unwrap();
    let a = add(&mut app, "Alpha", Some(PASS));
    let b = add(&mut app, "Beta", Some(PASS));
    app.sync_messaging_hosts();
    assert_eq!(hosts(&app).len(), 2, "both run before the collision");
    let live = |app: &App, pid| app.messaging_nets[&pid].guard.live_epoch();
    let host_epoch = |app: &App, pid| app.messaging_hosts()[&pid].guard().epoch();
    let first = (host_epoch(&app, a), host_epoch(&app, b));
    let steps = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = steps.clone();
    app.test_watch_epoch_steps(move |pid, step| sink.borrow_mut().push((pid, step)));
    // A rename that collides ends both epochs through the cutover path (the guards move on).
    rename(&mut app, b, "ALPHA");
    app.sync_messaging_hosts();
    assert!(hosts(&app).is_empty());
    let off = (live(&app, a), live(&app, b));
    assert!(off.0 > first.0 && off.1 > first.1, "{first:?} -> {off:?}");
    steps.borrow_mut().clear();
    // Renaming it away starts the next epoch: a new host pinned to the live epoch, which is not the first one.
    rename(&mut app, b, "Brasserie");
    app.sync_messaging_hosts();
    let mut want = vec![a, b];
    want.sort_by_key(|p| p.into_uuid());
    assert_eq!(hosts(&app), want);
    assert_eq!(app.ensure_messaging_host(a), Ok(()));
    for pid in [a, b] {
        assert!(
            steps.borrow().contains(&(pid, EpochStep::NewHostStarting)),
            "a new host was started for {pid:?}"
        );
    }
    assert_eq!(host_epoch(&app, a), live(&app, a));
    assert_eq!(host_epoch(&app, b), live(&app, b));
    assert!(
        host_epoch(&app, a) > first.0,
        "not the epoch it ran in before"
    );
    assert!(
        host_epoch(&app, b) > first.1,
        "not the epoch it ran in before"
    );
}

#[test]
fn every_colliding_project_is_notified_once_per_run_under_its_policy_key() {
    let (mut app, a, b) = two_colliding();
    drain_commands(&app);
    app.sync_name_collision_notices();
    let mut keys = posted_keys(&app.window().test_os_notify_commands());
    keys.sort_by_key(|k| format!("{k:?}"));
    let mut want = vec![NotifyKey::PasscodePolicy(a), NotifyKey::PasscodePolicy(b)];
    want.sort_by_key(|k| format!("{k:?}"));
    assert_eq!(keys, want);
    app.sync_name_collision_notices();
    assert!(
        posted_keys(&app.window().test_os_notify_commands()).is_empty(),
        "once per app run"
    );
}

#[test]
fn a_project_that_does_not_collide_is_not_notified() {
    let mut app = App::new_test_app().unwrap();
    add(&mut app, "Alpha", Some(PASS));
    add(&mut app, "Beta", Some(PASS));
    drain_commands(&app);
    app.sync_name_collision_notices();
    assert!(posted_keys(&app.window().test_os_notify_commands()).is_empty());
}

#[test]
fn nothing_is_posted_while_os_notifications_are_off_or_the_os_will_not_show_them() {
    for (setting, availability) in [
        (false, OsNotifyAvailability::Available),
        (
            true,
            OsNotifyAvailability::Unavailable(UnavailableReason::DeniedBySystem),
        ),
    ] {
        let (mut app, _, _) = two_colliding();
        app.settings.notification.os_notifications = setting;
        app.window().test_set_os_notify_availability(availability);
        drain_commands(&app);
        app.sync_name_collision_notices();
        assert!(
            posted_keys(&app.window().test_os_notify_commands()).is_empty(),
            "{setting} {availability:?}"
        );
    }
}

/// Confirm the top modal and let its close animation run until the modal is gone; a modal that stays open is a
/// failure of the test (the refusal tests assert it directly instead of waiting).
fn confirm_and_settle(app: &mut App) {
    app.confirm_top_modal();
    for _ in 0..200 {
        app.drive_modal_animation();
        if app.state().modal_stack.is_empty() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the modal never closed");
}

/// Save is off for the dialog on top and Enter and the button both leave it open and change nothing: no timing.
fn refused(app: &mut App, what: &str) {
    let modal = app.state().modal_stack.last().expect("a dialog");
    assert!(
        !modal.primary_enabled(&app.state().projects),
        "{what:?} disables Save"
    );
    let before = app.state().projects.len();
    // A save starts the close animation and changes the project list only when it ends, so a refusal is the top
    // modal not closing, not the stack length alone.
    let not_closing = |app: &App, how: &str| {
        assert_eq!(app.state().modal_stack.len(), 1, "{what:?}: {how}");
        assert!(
            !matches!(
                app.state().modal_stack.last().unwrap().animation,
                crate::state::modal::ModalAnimation::Closing { .. }
            ),
            "{what:?}: {how} (the dialog is closing)"
        );
    };
    app.confirm_top_modal();
    not_closing(app, "Enter did not save");
    app.dispatch(crate::dispatch::WidgetAction::ModalPrimary);
    not_closing(app, "the button did not save");
    assert_eq!(app.state().projects.len(), before);
}

#[test]
fn the_dialogs_accept_a_name_that_only_looks_close() {
    let mut app = App::new_test_app().unwrap();
    add(&mut app, NFC, None);
    app.push_modal(Modal::new_project());
    {
        let field = app
            .state_mut()
            .modal_stack
            .last_mut()
            .unwrap()
            .text_field_mut()
            .unwrap();
        for c in "Cafe".chars() {
            field.insert_char(c);
        }
    }
    let before = app.state().projects.len();
    confirm_and_settle(&mut app);
    assert_eq!(app.state().projects.len(), before + 1);
}

/// The frame a loaded workspace runs first: projects that already collide (made by an older version) get no host
/// and one notice each, and a project with a unique name and a passcode still gets its host. Goes through
/// `render()`, the only caller of the Phase A syncs, not through the sync functions.
#[test]
fn a_rendered_frame_with_already_colliding_projects_starts_none_and_tells_each_once() {
    let (mut app, a, b) = two_colliding();
    let c = add(&mut app, "Unrelated", Some(PASS));
    app.settings.notification.os_notifications = true;
    app.window()
        .test_set_os_notify_availability(OsNotifyAvailability::Available);
    drain_commands(&app);
    app.render().unwrap();
    assert_eq!(hosts(&app), vec![c], "no host for either colliding project");
    let mut keys = posted_keys(&app.window().test_os_notify_commands());
    keys.sort_by_key(|k| format!("{k:?}"));
    let mut want = vec![NotifyKey::PasscodePolicy(a), NotifyKey::PasscodePolicy(b)];
    want.sort_by_key(|k| format!("{k:?}"));
    assert_eq!(keys, want, "exactly one notice per colliding project");
    app.render().unwrap();
    assert!(
        posted_keys(&app.window().test_os_notify_commands()).is_empty(),
        "a second frame posts nothing more"
    );
    assert_eq!(hosts(&app), vec![c]);
}
