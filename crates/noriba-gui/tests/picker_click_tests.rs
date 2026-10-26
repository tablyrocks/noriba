//! Mouse clicks on the profile picker resolve against the profiles the open
//! modal shows, not the legacy PS 5 / PS 7 / WSL list (regression for the
//! "clicking row N launches the wrong shell" bug found in dogfooding).

use std::time::{Duration, Instant};

use noriba_config::{PersistedShellChoice, Profile};
use noriba_gui::app::App;
use noriba_gui::dispatch::{ClickCtx, MouseButton, WidgetAction, widget_id_to_action};
use noriba_gui::widget_id::WidgetId;

/// A shell this OS can run (`or_platform_default` keeps it, the picker
/// offers it): PowerShell 7 on Windows, the login shell on macOS.
fn local_shell() -> PersistedShellChoice {
    if cfg!(target_os = "windows") {
        PersistedShellChoice::PowerShell7
    } else {
        PersistedShellChoice::LoginShell
    }
}

/// Four profiles on a shell this OS can run (so the picker offers them all).
fn profiles() -> Vec<Profile> {
    vec![
        Profile::new_agent("Claude Code", local_shell(), "claude"),
        Profile::new_agent("Antigravity CLI", local_shell(), "agy"),
        Profile::new_agent("Codex CLI", local_shell(), "codex"),
        Profile::new_plain_shell("Plain shell", local_shell()),
    ]
}

/// Run the modal's closing animation to its end (it pops the modal and then
/// runs the confirmed action).
fn finish_modal_animation(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !app.modal_stack().is_empty() && Instant::now() < deadline {
        app.drive_modal_animation();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(app.modal_stack().is_empty(), "the modal closed in time");
}

#[test]
fn picker_button_click_carries_its_row_index() {
    let ctx = ClickCtx {
        button: MouseButton::Left,
        click_count: 1,
        mods: 0,
    };
    // Row 7 is far beyond the legacy 3-entry list: the index must survive
    // untouched so the app can resolve it against the open modal's profiles.
    assert_eq!(
        widget_id_to_action(WidgetId::ShellPickerButton(7), 0.0, 0.0, None, &ctx),
        Some(WidgetAction::ShellPickerButton(7))
    );
    assert_eq!(
        widget_id_to_action(WidgetId::ShellPickerButton(0), 0.0, 0.0, None, &ctx),
        Some(WidgetAction::ShellPickerButton(0))
    );
}

#[test]
fn clicking_fourth_profile_row_launches_that_profile() {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    let ps = profiles();
    app.settings.profiles = ps.clone();
    app.push_shell_picker_modal();

    app.dispatch(WidgetAction::ShellPickerButton(3));
    finish_modal_animation(&mut app);

    let spawns = app.test_fake_spawns();
    assert_eq!(spawns.len(), 1, "exactly one terminal spawned");
    let pid = app.state().active_project.expect("active project");
    let project = app
        .state()
        .projects
        .iter()
        .find(|p| p.id == pid)
        .expect("project");
    let spec = project.terminals.last().expect("spawned terminal spec");
    assert_eq!(spec.name, "Plain shell");
    assert_eq!(spec.profile_id, Some(ps[3].id));
    assert_eq!(spec.command, None);
}

#[test]
fn clicking_agent_profile_row_launches_its_command() {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    app.settings.profiles = profiles();
    app.push_shell_picker_modal();

    app.dispatch(WidgetAction::ShellPickerButton(2));
    finish_modal_animation(&mut app);

    let spawns = app.test_fake_spawns();
    assert_eq!(spawns.len(), 1, "exactly one terminal spawned");
    let pid = app.state().active_project.expect("active project");
    let project = app
        .state()
        .projects
        .iter()
        .find(|p| p.id == pid)
        .expect("project");
    let spec = project.terminals.last().expect("spawned terminal spec");
    assert_eq!(spec.name, "Codex CLI");
    assert_eq!(spec.command.as_deref(), Some("codex"));
}

#[test]
fn clicking_out_of_range_row_is_ignored() {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    app.settings.profiles = profiles();
    app.push_shell_picker_modal();

    app.dispatch(WidgetAction::ShellPickerButton(9));

    assert_eq!(app.modal_stack().len(), 1, "the picker stays open");
    assert!(app.test_fake_spawns().is_empty(), "nothing spawned");
}

#[cfg(target_os = "windows")]
#[test]
fn clicking_with_no_profiles_falls_back_to_legacy_shell_list() {
    use noriba_gui::widget_id::NewTerminalShell;

    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    app.settings.profiles = Vec::new();
    app.push_shell_picker_modal();

    // Legacy list: 0 = PS 5, 1 = PS 7, 2 = WSL.
    app.dispatch(WidgetAction::ShellPickerButton(1));
    finish_modal_animation(&mut app);

    assert_eq!(app.test_fake_spawns().len(), 1);
    assert_eq!(app.state().last_spawned_shell, Some(NewTerminalShell::Ps7));
}
