//! `App::request_new_terminal` with profiles (Gate 2 S2 for v0.5.22): the
//! picker opens on every OS once more than one profile is configured or a
//! scan is running; a single profile spawns at once; no profiles keeps the
//! pre-profile per-OS behaviour.

use std::sync::mpsc;

use noriba_config::{PersistedShellChoice, Profile};
use noriba_gui::app::App;
use noriba_gui::state::modal::ModalForm;
use noriba_gui::state::shell_choice::NewTerminalPlan;

/// A shell this OS can run, so the profile is offered here.
fn local_shell() -> PersistedShellChoice {
    if cfg!(target_os = "windows") {
        PersistedShellChoice::PowerShell7
    } else {
        PersistedShellChoice::LoginShell
    }
}

fn agent(name: &str, cmd: &str) -> Profile {
    Profile::new_agent(name, local_shell(), cmd)
}

fn app_with(profiles: Vec<Profile>) -> App {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    app.settings.profiles = profiles;
    app
}

fn picker_is_open(app: &App) -> bool {
    matches!(
        app.modal_stack().last().map(|m| &m.form),
        Some(ModalForm::ShellPicker { .. })
    )
}

#[test]
fn several_profiles_open_the_picker_on_every_os() {
    let mut app = app_with(vec![
        agent("Claude Code", "claude"),
        agent("Codex CLI", "codex"),
    ]);

    let plan = app.request_new_terminal();

    assert_eq!(plan, Some(NewTerminalPlan::OpenPicker));
    assert!(picker_is_open(&app));
    assert!(app.test_fake_spawns().is_empty());
}

#[test]
fn a_single_profile_spawns_at_once() {
    let only = agent("Claude Code", "claude");
    let mut app = app_with(vec![only.clone()]);

    let plan = app.request_new_terminal();

    assert_eq!(plan, Some(NewTerminalPlan::SpawnProfile(only.clone())));
    assert!(!picker_is_open(&app));
    assert_eq!(app.test_fake_spawns().len(), 1);
    let pid = app.state().active_project.expect("active project");
    let project = app.state().projects.iter().find(|p| p.id == pid).unwrap();
    let spec = project.terminals.last().expect("spawned terminal");
    assert_eq!(spec.name, "Claude Code");
    assert_eq!(spec.profile_id, Some(only.id));
}

#[test]
fn a_single_profile_is_refused_while_a_modal_is_open() {
    let mut app = app_with(vec![agent("Claude Code", "claude")]);
    app.test_push_dummy_modal();

    let plan = app.request_new_terminal();

    assert_eq!(plan, None);
    assert!(app.test_fake_spawns().is_empty());
}

#[test]
fn a_running_scan_opens_the_picker_in_its_scanning_state() {
    let mut app = app_with(Vec::new());
    let (_tx, rx) = mpsc::channel::<Vec<Profile>>();
    app.profile_detect_rx = Some(rx);
    app.state_mut().detecting_profiles = true;

    let plan = app.request_new_terminal();

    assert_eq!(plan, Some(NewTerminalPlan::OpenPicker));
    match app.modal_stack().last().map(|m| &m.form) {
        Some(ModalForm::ShellPicker { detecting, .. }) => assert!(*detecting),
        other => panic!(
            "expected the scanning picker, got {:?}",
            other.map(|f| f.kind_name())
        ),
    }
}

#[test]
fn no_profiles_keeps_the_per_os_legacy_plan() {
    let mut app = app_with(Vec::new());
    app.state_mut().detecting_profiles = false;
    app.profile_detect_rx = None;

    let plan = app.request_new_terminal();

    if cfg!(target_os = "windows") {
        assert_eq!(plan, Some(NewTerminalPlan::OpenPicker));
        assert!(picker_is_open(&app));
    } else {
        assert!(matches!(plan, Some(NewTerminalPlan::SpawnNow(_))));
        assert_eq!(app.test_fake_spawns().len(), 1);
    }
}

#[test]
fn profiles_for_another_os_are_not_offered() {
    let foreign = if cfg!(target_os = "windows") {
        Profile::new_plain_shell("Shell", PersistedShellChoice::LoginShell)
    } else {
        Profile::new_plain_shell("PowerShell 7", PersistedShellChoice::PowerShell7)
    };
    let mut app = app_with(vec![
        foreign,
        agent("Claude Code", "claude"),
        agent("Codex CLI", "codex"),
    ]);

    app.request_new_terminal();

    match app.modal_stack().last().map(|m| &m.form) {
        Some(ModalForm::ShellPicker { profiles, .. }) => {
            let names: Vec<&str> = profiles.iter().map(|p| p.name.as_str()).collect();
            assert_eq!(names, vec!["Claude Code", "Codex CLI"]);
        }
        other => panic!(
            "expected the picker, got {:?}",
            other.map(|f| f.kind_name())
        ),
    }
}
