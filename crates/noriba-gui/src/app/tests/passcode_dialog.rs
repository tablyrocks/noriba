//! #332: the Project dialog saves, clears and deletes through the store,
//! over a `FakeStore` only.

use uuid::Uuid;

use crate::app::App;
use crate::app::passcodes::{REMOVE_FAILED_BODY, SAVE_FAILED_BODY};
use crate::os_notify::OsNotifyCommand;
use crate::passcode_store::{FakeCall, FakeStore, StoreError, StoreOutcome};
use crate::state::ids::ProjectId;
use crate::state::modal::{Modal, ModalForm};
use crate::state::project::{PasscodeHome, ProjectPasscode};

const SECRET: &str = "s3cret-332-ok";

fn app_with_fake() -> (App, FakeStore) {
    let mut app = App::new_test_app().expect("App::new_test_app");
    let fake = FakeStore::new();
    app.test_use_passcode_store(fake.clone());
    (app, fake)
}

fn type_into_focused(app: &mut App, text: &str) {
    let modal = app.state_mut().modal_stack.last_mut().expect("modal");
    let field = modal.text_field_mut().expect("a text field is focused");
    field.select_all();
    // A masked field refuses `cut`; deleting the selection works for both.
    field.delete_backward();
    for c in text.chars() {
        field.insert_char(c);
    }
}

fn confirm_and_settle(app: &mut App) {
    app.confirm_top_modal();
    for _ in 0..100 {
        app.drive_modal_animation();
        if app.state().modal_stack.is_empty() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the modal never closed");
}

fn passcode_of(app: &App, pid: ProjectId) -> ProjectPasscode {
    app.state()
        .projects
        .iter()
        .find(|p| p.id == pid)
        .expect("project")
        .passcode
        .clone()
}

fn set_state(app: &mut App, pid: ProjectId, passcode: ProjectPasscode) {
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .expect("project")
        .passcode = passcode;
}

/// Create a project through the modal; `passcode` empty means none.
fn create(app: &mut App, name: &str, passcode: &str) -> ProjectId {
    app.push_modal(Modal::new_project());
    type_into_focused(app, name);
    if !passcode.is_empty() {
        app.state_mut().modal_stack.last_mut().unwrap().focus_next();
        type_into_focused(app, passcode);
    }
    confirm_and_settle(app);
    app.state()
        .projects
        .iter()
        .find(|p| p.name == name)
        .expect("created project")
        .id
}

/// Open the rename modal and, when `passcode` is `Some`, replace the field.
fn rename(app: &mut App, pid: ProjectId, name: &str, passcode: Option<&str>) {
    let (current_name, current) = {
        let p = app.state().projects.iter().find(|p| p.id == pid).unwrap();
        (p.name.clone(), p.passcode.clone())
    };
    app.push_modal(Modal::rename_project(pid, &current_name, &current));
    type_into_focused(app, name);
    if let Some(text) = passcode {
        app.state_mut().modal_stack.last_mut().unwrap().focus_next();
        type_into_focused(app, text);
    }
    confirm_and_settle(app);
}

fn saved_text(app: &App) -> String {
    let dir = tempfile::TempDir::new().unwrap();
    let path = noriba_config::workspace_io::WorkspacePath {
        file: dir.path().join("workspace.toml"),
    };
    noriba_config::workspace_io::save_atomic(&path, &crate::state::persist::snapshot(app.state()))
        .unwrap();
    std::fs::read_to_string(dir.path().join("workspace.toml")).unwrap()
}

#[test]
fn setting_a_passcode_writes_the_store_and_marks_it_in_store() {
    let (mut app, fake) = app_with_fake();
    let pid = create(&mut app, "Lan", SECRET);
    assert!(matches!(
        passcode_of(&app, pid),
        ProjectPasscode::Set {
            home: PasscodeHome::Pending,
            ..
        }
    ));
    app.test_drain_passcode_store();
    assert_eq!(
        fake.entries().get(&pid.into_uuid()).map(String::as_str),
        Some(SECRET)
    );
    assert_eq!(
        passcode_of(&app, pid),
        ProjectPasscode::set_in_store(SECRET)
    );
    let text = saved_text(&app);
    assert!(!text.contains(SECRET), "{text}");
    assert!(text.contains("passcode_in_store = true"), "{text}");
}

#[test]
fn a_failed_save_is_session_only_and_never_plain_text() {
    let (mut app, fake) = app_with_fake();
    fake.fail_next_write(StoreError::Os(5));
    let pid = create(&mut app, "Lan", SECRET);
    app.test_drain_passcode_store();
    assert_eq!(
        passcode_of(&app, pid),
        ProjectPasscode::Set {
            value: SECRET.into(),
            home: PasscodeHome::SessionOnly
        }
    );
    assert_eq!(passcode_of(&app, pid).as_set(), Some(SECRET));
    let text = saved_text(&app);
    assert!(!text.contains(SECRET), "{text}");
    assert!(text.contains("passcode_in_store = true"), "{text}");
}

#[test]
fn re_entering_a_session_only_passcode_retries_the_save() {
    let (mut app, fake) = app_with_fake();
    fake.fail_next_write(StoreError::Os(5));
    let pid = create(&mut app, "Lan", SECRET);
    app.test_drain_passcode_store();
    assert!(matches!(
        passcode_of(&app, pid),
        ProjectPasscode::Set {
            home: PasscodeHome::SessionOnly,
            ..
        }
    ));
    assert!(fake.entries().is_empty());
    // Confirm the prefilled, unchanged text: the save is tried again.
    rename(&mut app, pid, "Lan", None);
    app.test_drain_passcode_store();
    assert_eq!(
        fake.entries().get(&pid.into_uuid()).map(String::as_str),
        Some(SECRET)
    );
    assert_eq!(
        passcode_of(&app, pid),
        ProjectPasscode::set_in_store(SECRET)
    );
}

#[test]
fn clearing_a_passcode_removes_the_entry() {
    let (mut app, fake) = app_with_fake();
    let pid = create(&mut app, "Lan", SECRET);
    app.test_drain_passcode_store();
    assert!(fake.entries().contains_key(&pid.into_uuid()));
    rename(&mut app, pid, "Lan", Some(""));
    app.test_drain_passcode_store();
    assert!(fake.entries().is_empty(), "{:?}", fake.calls());
    assert_eq!(passcode_of(&app, pid), ProjectPasscode::None);
}

/// Every notification the fake window recorded since the last call, as the
/// `Post` bodies only.
fn posted_bodies(app: &App) -> Vec<String> {
    app.window()
        .test_os_notify_commands()
        .into_iter()
        .filter_map(|c| match c {
            OsNotifyCommand::Post { body, .. } => Some(body),
            _ => None,
        })
        .collect()
}

#[test]
fn clearing_with_a_failed_remove_keeps_none_and_notifies() {
    let (mut app, fake) = app_with_fake();
    let pid = create(&mut app, "Lan", SECRET);
    app.test_drain_passcode_store();
    assert!(fake.entries().contains_key(&pid.into_uuid()));
    // Drop the notifications so far.
    posted_bodies(&app);
    fake.fail_next_write(StoreError::Os(5));
    rename(&mut app, pid, "Lan", Some(""));
    app.test_drain_passcode_store();
    assert_eq!(passcode_of(&app, pid), ProjectPasscode::None);
    let text = saved_text(&app);
    assert!(!text.contains(SECRET), "{text}");
    assert!(!text.contains("passcode_in_store"), "{text}");
    assert!(!text.contains("passcode ="), "{text}");
    let cmds = app.window().test_os_notify_commands();
    let bodies: Vec<_> = cmds
        .iter()
        .filter_map(|c| match c {
            OsNotifyCommand::Post { body, .. } => Some(body.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(bodies, vec![REMOVE_FAILED_BODY.to_string()], "{cmds:?}");
    assert_eq!(
        REMOVE_FAILED_BODY,
        "Couldn't remove a project passcode from the OS credential store."
    );
    let dump = format!("{cmds:?}");
    assert!(!dump.contains(SECRET), "{dump}");
    assert!(!dump.contains(&pid.into_uuid().to_string()), "{dump}");
}

#[test]
fn a_failed_save_notification_carries_no_passcode_or_id() {
    let (mut app, fake) = app_with_fake();
    // Drop the notifications so far.
    posted_bodies(&app);
    fake.fail_next_write(StoreError::Os(5));
    let pid = create(&mut app, "Lan", SECRET);
    app.test_drain_passcode_store();
    let cmds = app.window().test_os_notify_commands();
    let posts: Vec<_> = cmds
        .iter()
        .filter(|c| matches!(c, OsNotifyCommand::Post { .. }))
        .collect();
    assert_eq!(posts.len(), 1, "{cmds:?}");
    assert!(matches!(
        posts[0],
        OsNotifyCommand::Post { body, .. } if body == SAVE_FAILED_BODY
    ));
    let dump = format!("{cmds:?}");
    assert!(!dump.contains(SECRET), "{dump}");
    assert!(!dump.contains(&pid.into_uuid().to_string()), "{dump}");
}

#[test]
fn clearing_or_deleting_a_project_without_a_passcode_sends_nothing() {
    let (mut app, fake) = app_with_fake();
    let pid = create(&mut app, "Plain", "");
    rename(&mut app, pid, "Plain2", Some(""));
    app.push_modal(Modal::delete_project(pid, "Plain2".into(), 0));
    app.state_mut().modal_stack.last_mut().unwrap().focus_next();
    confirm_and_settle(&mut app);
    assert!(app.state().projects.iter().all(|p| p.id != pid), "deleted");
    app.test_drain_passcode_store();
    assert_eq!(fake.calls(), Vec::<FakeCall>::new());
}

#[test]
fn deleting_a_project_removes_its_entry() {
    let (mut app, fake) = app_with_fake();
    let pid = create(&mut app, "Lan", SECRET);
    app.test_drain_passcode_store();
    app.push_modal(Modal::delete_project(pid, "Lan".into(), 0));
    // Cancel has the focus; Delete is the next button.
    app.state_mut().modal_stack.last_mut().unwrap().focus_next();
    confirm_and_settle(&mut app);
    app.test_drain_passcode_store();
    assert!(fake.entries().is_empty());
    assert!(fake.calls().contains(&FakeCall::Remove(pid.into_uuid())));
}

#[test]
fn renaming_only_sends_no_store_job() {
    let (mut app, fake) = app_with_fake();
    let pid = create(&mut app, "Lan", SECRET);
    app.test_drain_passcode_store();
    let before = fake.calls();
    rename(&mut app, pid, "Lan2", None);
    app.test_drain_passcode_store();
    assert_eq!(fake.calls(), before);
    assert_eq!(
        passcode_of(&app, pid),
        ProjectPasscode::set_in_store(SECRET)
    );
}

#[test]
fn empty_field_keeps_an_unreadable_passcode() {
    let (mut app, fake) = app_with_fake();
    let pid = create(&mut app, "Lan", "");
    set_state(
        &mut app,
        pid,
        ProjectPasscode::Unreadable(StoreError::Denied),
    );
    rename(&mut app, pid, "Lan2", None);
    app.test_drain_passcode_store();
    assert_eq!(
        passcode_of(&app, pid),
        ProjectPasscode::Unreadable(StoreError::Denied)
    );
    assert_eq!(fake.calls(), Vec::<FakeCall>::new());
}

#[test]
fn a_stale_save_outcome_is_ignored() {
    let (mut app, fake) = app_with_fake();
    let pid = create(&mut app, "Lan", "first-passcode-1");
    rename(&mut app, pid, "Lan", Some("second-passcode-2"));
    app.test_drain_passcode_store();
    assert_eq!(
        passcode_of(&app, pid),
        ProjectPasscode::set_in_store("second-passcode-2")
    );
    assert_eq!(
        fake.entries().get(&pid.into_uuid()).map(String::as_str),
        Some("second-passcode-2")
    );
    // A late answer of the first save (seq 1) must not touch the state.
    set_state(
        &mut app,
        pid,
        ProjectPasscode::Set {
            value: "second-passcode-2".into(),
            home: PasscodeHome::Pending,
        },
    );
    app.test_apply_store_outcome(StoreOutcome::Saved {
        id: pid.into_uuid(),
        seq: 1,
        result: Err(StoreError::Os(5)),
    });
    assert!(matches!(
        passcode_of(&app, pid),
        ProjectPasscode::Set {
            home: PasscodeHome::Pending,
            ..
        }
    ));
    app.test_apply_store_outcome(StoreOutcome::Saved {
        id: pid.into_uuid(),
        seq: 2,
        result: Ok(()),
    });
    assert_eq!(
        passcode_of(&app, pid),
        ProjectPasscode::set_in_store("second-passcode-2")
    );
}

#[test]
fn an_outcome_for_a_gone_project_is_ignored() {
    let (mut app, _fake) = app_with_fake();
    let pid = create(&mut app, "Lan", SECRET);
    app.test_drain_passcode_store();
    let before = passcode_of(&app, pid);
    let projects = app.state().projects.len();
    // Drop the notifications so far.
    posted_bodies(&app);
    app.test_apply_store_outcome(StoreOutcome::Saved {
        id: Uuid::from_u128(9),
        seq: 1,
        result: Err(StoreError::Os(5)),
    });
    assert_eq!(app.state().projects.len(), projects, "no project appears");
    assert_eq!(passcode_of(&app, pid), before, "no other project changes");
    assert!(posted_bodies(&app).is_empty(), "nothing is said");
}

fn placeholder_of(modal: &Modal) -> String {
    match &modal.form {
        ModalForm::RenameProject { passcode_field, .. } => passcode_field.placeholder.clone(),
        _ => panic!("not a rename modal"),
    }
}

#[test]
fn unreadable_dialog_shows_the_placeholder() {
    let m = Modal::rename_project(
        ProjectId::new(),
        "Lan",
        &ProjectPasscode::Unreadable(StoreError::Denied),
    );
    assert_eq!(
        placeholder_of(&m),
        "Couldn't read from the OS credential store. Type it again"
    );
}

#[test]
fn loading_dialog_shows_the_placeholder() {
    let m = Modal::rename_project(ProjectId::new(), "Lan", &ProjectPasscode::Loading);
    assert_eq!(placeholder_of(&m), "Reading from the OS credential store…");
    let m = Modal::rename_project(ProjectId::new(), "Lan", &ProjectPasscode::None);
    assert_eq!(placeholder_of(&m), "Passcode (optional)");
}

/// A passcode that meets the policy (#357), for the tests below that need one.
const GOOD_PASSCODE: &str = "tulip-garden-2026";

/// A save starts the close animation and changes the project list only when it ends, so a dialog that was
/// not saved is the top modal not closing, not the stack length alone.
fn assert_stays_open(app: &App, what: &str) {
    assert_eq!(app.state().modal_stack.len(), 1, "{what}");
    assert!(
        !matches!(
            app.state().modal_stack.last().unwrap().animation,
            crate::state::modal::ModalAnimation::Closing { .. }
        ),
        "{what} (the dialog is closing)"
    );
}

fn field_text(app: &App) -> String {
    match &app.state().modal_stack.last().expect("modal").form {
        ModalForm::NewProject { passcode_field, .. }
        | ModalForm::RenameProject { passcode_field, .. } => passcode_field.text.clone(),
        _ => panic!("not a project dialog"),
    }
}

#[test]
fn a_refused_passcode_keeps_the_new_project_dialog_open() {
    let (mut app, fake) = app_with_fake();
    let before = app.state().projects.len();
    app.push_modal(Modal::new_project());
    type_into_focused(&mut app, "Lan");
    app.state_mut().modal_stack.last_mut().unwrap().focus_next();
    type_into_focused(&mut app, "short");
    app.confirm_top_modal();
    assert_stays_open(&app, "Enter did not save");
    app.dispatch(crate::dispatch::WidgetAction::ModalPrimary);
    assert_stays_open(&app, "the button did not save");
    assert_eq!(app.state().projects.len(), before);
    app.test_drain_passcode_store();
    assert_eq!(fake.calls(), Vec::<FakeCall>::new());
}

#[test]
fn a_refused_passcode_keeps_the_rename_dialog_open_and_the_old_one() {
    let (mut app, fake) = app_with_fake();
    let pid = create(&mut app, "Lan", GOOD_PASSCODE);
    app.test_drain_passcode_store();
    let calls = fake.calls();
    app.push_modal(Modal::rename_project(pid, "Lan", &passcode_of(&app, pid)));
    app.state_mut().modal_stack.last_mut().unwrap().focus_next();
    type_into_focused(&mut app, "1234567890");
    app.confirm_top_modal();
    app.dispatch(crate::dispatch::WidgetAction::ModalPrimary);
    assert_stays_open(&app, "the rename was not saved");
    app.test_drain_passcode_store();
    assert_eq!(fake.calls(), calls);
    assert_eq!(
        passcode_of(&app, pid),
        ProjectPasscode::set_in_store(GOOD_PASSCODE)
    );
}

#[test]
fn clicking_generate_fills_selects_and_focuses_the_passcode_field_and_it_saves() {
    let (mut app, fake) = app_with_fake();
    app.push_modal(Modal::new_project());
    type_into_focused(&mut app, "Lan");
    app.dispatch(crate::dispatch::WidgetAction::ModalGeneratePasscode);
    let generated = field_text(&app);
    assert_eq!(generated.chars().count(), 23, "{generated}");
    let modal = app.state().modal_stack.last().unwrap();
    assert_eq!(modal.focused_ordinal, 1, "the passcode field has the focus");
    assert_eq!(
        modal.text_field().unwrap().selection,
        Some(0..generated.len())
    );
    confirm_and_settle(&mut app);
    app.test_drain_passcode_store();
    let pid = app
        .state()
        .projects
        .iter()
        .find(|p| p.name == "Lan")
        .expect("created")
        .id;
    assert_eq!(
        fake.entries().get(&pid.into_uuid()).map(String::as_str),
        Some(generated.as_str())
    );
}

#[test]
fn enter_on_the_generate_button_generates_and_does_not_save() {
    let (mut app, _fake) = app_with_fake();
    let before = app.state().projects.len();
    app.push_modal(Modal::new_project());
    type_into_focused(&mut app, "Lan");
    app.state_mut()
        .modal_stack
        .last_mut()
        .unwrap()
        .focused_ordinal = 4;
    app.confirm_top_modal();
    assert_stays_open(&app, "the dialog stays open");
    assert_eq!(app.state().projects.len(), before);
    assert_eq!(field_text(&app).chars().count(), 23);
}

#[test]
fn generate_is_a_no_op_without_a_project_dialog() {
    let (mut app, _fake) = app_with_fake();
    app.dispatch(crate::dispatch::WidgetAction::ModalGeneratePasscode);
    assert!(app.state().modal_stack.is_empty());
}

#[test]
fn the_commit_itself_refuses_a_failing_passcode() {
    // `commit_primary_action` re-validates: it is not only behind the enabled gate.
    let (mut app, fake) = app_with_fake();
    let before = app.state().projects.len();
    app.push_modal(Modal::new_project());
    type_into_focused(&mut app, "Lan");
    app.state_mut().modal_stack.last_mut().unwrap().focus_next();
    type_into_focused(&mut app, "short");
    app.commit_primary_action();
    for _ in 0..30 {
        app.drive_modal_animation();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(app.state().modal_stack.len(), 1, "the dialog stays open");
    assert_eq!(app.state().projects.len(), before);
    app.test_drain_passcode_store();
    assert_eq!(fake.calls(), Vec::<FakeCall>::new());
}
