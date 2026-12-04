//! #332: the App side of the passcode store, over a `FakeStore` only.

use uuid::Uuid;

use crate::app::App;
use crate::app::passcodes::MIGRATION_FAILED_BODY;
use crate::os_notify::OsNotifyCommand;
use crate::passcode_store::{FakeCall, FakeStore, StoreError};
use crate::state::ids::ProjectId;
use crate::state::project::{PasscodeHome, ProjectPasscode};

const SECRET: &str = "s3cret-332";

fn app_with_project(passcode: ProjectPasscode) -> (App, ProjectId, Uuid) {
    let mut app = App::new_test_app().expect("App::new_test_app");
    let pid = app.state_mut().add_project("Alpha".into());
    set(&mut app, pid, passcode);
    (app, pid, pid.into_uuid())
}

fn set(app: &mut App, pid: ProjectId, passcode: ProjectPasscode) {
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .expect("project")
        .passcode = passcode;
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

fn plain(value: &str) -> ProjectPasscode {
    ProjectPasscode::Set {
        value: value.into(),
        home: PasscodeHome::File,
    }
}

/// What the next save would write (a temp dir, never the real workspace).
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
fn plain_text_passcode_is_migrated_and_leaves_the_toml() {
    let (mut app, pid, id) = app_with_project(plain(SECRET));
    let fake = FakeStore::new();
    app.test_use_passcode_store(fake.clone());
    app.test_drain_passcode_store();
    assert_eq!(fake.entries().get(&id).map(String::as_str), Some(SECRET));
    assert_eq!(
        passcode_of(&app, pid),
        ProjectPasscode::set_in_store(SECRET)
    );
    let text = saved_text(&app);
    assert!(!text.contains(SECRET), "{text}");
    assert!(text.contains("passcode_in_store = true"), "{text}");
}

#[test]
fn failed_migration_keeps_plain_text_and_messaging() {
    let (mut app, pid, _) = app_with_project(plain(SECRET));
    let fake = FakeStore::new();
    fake.fail_next_write(StoreError::Os(5));
    app.test_use_passcode_store(fake.clone());
    app.test_drain_passcode_store();
    assert_eq!(passcode_of(&app, pid), plain(SECRET));
    assert!(saved_text(&app).contains(&format!("passcode = \"{SECRET}\"")));
    assert!(
        app.state()
            .projects
            .iter()
            .find(|p| p.id == pid)
            .unwrap()
            .passcode
            .as_set()
            .is_some()
    );
}

#[test]
fn marker_loads_then_messaging_starts() {
    let (mut app, pid, id) = app_with_project(ProjectPasscode::Loading);
    app.sync_messaging_hosts();
    assert!(!app.messaging_hosts().contains_key(&pid));
    app.test_use_passcode_store(FakeStore::new().with_entry(id, "pw"));
    app.test_drain_passcode_store();
    assert_eq!(passcode_of(&app, pid), ProjectPasscode::set_in_store("pw"));
    for _ in 0..100 {
        app.sync_messaging_hosts();
        if app.messaging_hosts().contains_key(&pid) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the host never came up");
}

#[test]
fn missing_entry_is_unreadable_missing() {
    let (mut app, pid, _) = app_with_project(ProjectPasscode::Loading);
    app.test_use_passcode_store(FakeStore::new());
    app.test_drain_passcode_store();
    assert_eq!(
        passcode_of(&app, pid),
        ProjectPasscode::Unreadable(StoreError::Missing)
    );
}

#[test]
fn denied_load_marks_unreadable_and_never_writes_plain_text() {
    let (mut app, pid, _) = app_with_project(ProjectPasscode::Loading);
    let other = app.state_mut().add_project("Beta".into());
    set(&mut app, other, plain("other-plain"));
    let fake = FakeStore::new();
    fake.fail_next_load(StoreError::Denied);
    app.test_use_passcode_store(fake.clone());
    app.test_drain_passcode_store();
    assert_eq!(
        passcode_of(&app, pid),
        ProjectPasscode::Unreadable(StoreError::Denied)
    );
    assert_eq!(passcode_of(&app, other), plain("other-plain"));
    assert!(
        !fake.calls().iter().any(|c| matches!(c, FakeCall::Set(_))),
        "{:?}",
        fake.calls()
    );
    let text = saved_text(&app);
    let first_block = text
        .split("[[projects]]")
        .find(|b| b.contains("name = \"Alpha\""))
        .expect("Alpha block");
    assert!(!first_block.contains("passcode ="), "{first_block}");
}

#[test]
fn no_marker_means_no_load_call() {
    let (mut app, _, _) = app_with_project(plain("pw"));
    let fake = FakeStore::new();
    app.test_use_passcode_store(fake.clone());
    app.test_drain_passcode_store();
    assert!(
        !fake.calls().iter().any(|c| matches!(c, FakeCall::Load(_))),
        "{:?}",
        fake.calls()
    );
}

#[test]
fn fresh_workspace_never_touches_the_store() {
    let (mut app, _, _) = app_with_project(ProjectPasscode::None);
    let other = Uuid::from_u128(0xdead);
    let fake = FakeStore::new().with_entry(other, "kept");
    app.test_use_passcode_store(fake.clone());
    app.test_drain_passcode_store();
    assert_eq!(fake.entries().get(&other).map(String::as_str), Some("kept"));
    assert!(fake.calls().is_empty(), "{:?}", fake.calls());
}

#[test]
fn a_project_changed_during_migration_is_left_alone() {
    let (mut app, pid, _) = app_with_project(plain(SECRET));
    app.test_use_passcode_store(FakeStore::new());
    let changed = ProjectPasscode::Set {
        value: "new".into(),
        home: PasscodeHome::Pending,
    };
    set(&mut app, pid, changed.clone());
    app.test_drain_passcode_store();
    assert_eq!(passcode_of(&app, pid), changed);
}

#[test]
fn a_failed_migration_notifies_once_without_a_passcode_or_id() {
    let (mut app, pid, id) = app_with_project(plain(SECRET));
    app.window().test_os_notify_commands();
    let fake = FakeStore::new();
    fake.fail_next_write(StoreError::Os(5));
    app.test_use_passcode_store(fake);
    app.test_drain_passcode_store();
    let cmds = app.window().test_os_notify_commands();
    let posts: Vec<_> = cmds
        .iter()
        .filter(|c| matches!(c, OsNotifyCommand::Post { .. }))
        .collect();
    assert_eq!(posts.len(), 1, "{cmds:?}");
    assert!(matches!(
        posts[0],
        OsNotifyCommand::Post { body, .. } if body == MIGRATION_FAILED_BODY
    ));
    let dump = format!("{cmds:?}");
    assert!(!dump.contains(SECRET), "{dump}");
    assert!(!dump.contains(&id.to_string()), "{dump}");
    assert_eq!(passcode_of(&app, pid), plain(SECRET));
    assert!(saved_text(&app).contains(&format!("passcode = \"{SECRET}\"")));
}

#[test]
fn a_loaded_passcode_starts_the_host_in_the_same_pass() {
    let (mut app, pid, id) = app_with_project(ProjectPasscode::Loading);
    app.test_use_passcode_store(FakeStore::new().with_entry(id, "pw"));
    // Let the worker answer, but apply nothing yet: the one render below must
    // apply the answer (`sync_passcode_store`) before it reconciles the hosts
    // (`sync_messaging_hosts`).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while !app.passcode_store.is_idle() {
        assert!(std::time::Instant::now() < deadline, "worker never idle");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!app.messaging_hosts().contains_key(&pid));
    app.render().expect("render");
    assert_eq!(passcode_of(&app, pid), ProjectPasscode::set_in_store("pw"));
    assert!(
        app.messaging_starting.contains_key(&pid) || app.messaging_hosts().contains_key(&pid),
        "the host did not start in the pass that applied the passcode"
    );
}
