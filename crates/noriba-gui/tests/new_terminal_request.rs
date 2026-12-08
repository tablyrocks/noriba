//! v0.5.0-mac.4 Task 4 (spec §4-3): `App::request_new_terminal` is the one
//! entry for every "new terminal" request. These drive
//! `request_new_terminal_from` with an injected candidate list so both
//! plans run on either OS without spawning a real shell. The macOS
//! "single candidate spawns immediately" happy path spawns the user's
//! login shell, so it runs hermetically in a child process in
//! `tests/new_terminal_spawn_macos.rs` (QA SESS-007), not here.

use noriba_gui::app::App;
use noriba_gui::state::modal::Modal;
use noriba_gui::state::shell_choice::{NewTerminalPlan, PickerShellEntry};
use noriba_gui::widget_id::NewTerminalShell;

const LOGIN_ONLY: [PickerShellEntry; 1] = [PickerShellEntry {
    shell: NewTerminalShell::LoginShell,
    label: "Shell",
    mnemonic_digit: 0x31,
}];

const WINDOWS_THREE: [PickerShellEntry; 3] = [
    PickerShellEntry {
        shell: NewTerminalShell::Ps5,
        label: "PS 5",
        mnemonic_digit: 0x31,
    },
    PickerShellEntry {
        shell: NewTerminalShell::Ps7,
        label: "PS 7",
        mnemonic_digit: 0x32,
    },
    PickerShellEntry {
        shell: NewTerminalShell::Wsl,
        label: "WSL",
        mnemonic_digit: 0x33,
    },
];

fn top_modal_kind(app: &App) -> Option<&'static str> {
    app.modal_stack().last().map(|m| m.form.kind_name())
}

#[test]
fn three_candidates_open_the_shell_picker() {
    let mut app = App::new_test_app().expect("test app");
    let plan = app.request_new_terminal_from(&WINDOWS_THREE);
    assert_eq!(plan, Some(NewTerminalPlan::OpenPicker));
    assert_eq!(top_modal_kind(&app), Some("ShellPicker"));
}

#[test]
fn single_candidate_is_refused_while_a_modal_is_open() {
    let mut app = App::new_test_app().expect("test app");
    app.push_modal(Modal::new_project());
    let before = app.state().live_terminal_count();

    let plan = app.request_new_terminal_from(&LOGIN_ONLY);

    assert_eq!(plan, None, "no direct spawn under an open modal");
    assert_eq!(app.state().live_terminal_count(), before);
    assert_eq!(app.modal_stack().len(), 1);
    assert_eq!(top_modal_kind(&app), Some("NewProject"));
}

/// Windows behavior is unchanged: 3 shells → every entry point still
/// opens the picker (merge condition: Windows non-regression).
#[cfg(target_os = "windows")]
mod windows_unchanged {
    use super::*;
    use noriba_gui::dispatch::WidgetAction;
    use noriba_gui::shortcut::ShortcutAction;
    use noriba_gui::widget_id::WidgetId;

    #[test]
    fn request_new_terminal_opens_the_picker() {
        let mut app = App::new_test_app().expect("test app");
        app.request_new_terminal();
        assert_eq!(top_modal_kind(&app), Some("ShellPicker"));
    }

    #[test]
    fn plus_button_action_opens_the_picker() {
        let mut app = App::new_test_app().expect("test app");
        app.dispatch(WidgetAction::OpenShellPicker);
        assert_eq!(top_modal_kind(&app), Some("ShellPicker"));
    }

    fn focused_picker_button(app: &App) -> WidgetId {
        app.modal_stack()
            .last()
            .expect("a modal is open")
            .focused_widget_id()
    }

    /// QA SESS-001 (Windows half): the picker opens with the shell that was
    /// spawned last already focused, through both "new terminal" entry points.
    #[test]
    fn picker_opens_with_the_last_spawned_shell_focused_through_the_app() {
        // WSL is neither the PS7 default nor the first button.
        let mut app = App::new_test_app().expect("test app");
        app.state_mut().last_spawned_shell = Some(NewTerminalShell::Wsl);
        assert!(app.dispatch_shortcut(ShortcutAction::OpenShellPicker));
        assert_eq!(focused_picker_button(&app), WidgetId::ShellPickerButton(2));

        let mut app = App::new_test_app().expect("test app");
        app.state_mut().last_spawned_shell = Some(NewTerminalShell::Ps5);
        app.dispatch(WidgetAction::OpenShellPicker);
        assert_eq!(focused_picker_button(&app), WidgetId::ShellPickerButton(0));
    }

    #[test]
    fn new_terminal_shortcut_opens_the_picker() {
        let mut app = App::new_test_app().expect("test app");
        assert!(app.dispatch_shortcut(ShortcutAction::OpenShellPicker));
        assert_eq!(top_modal_kind(&app), Some("ShellPicker"));
    }
}

/// #359: the Notice modal (one OK button) closes through the app's confirm path.
#[cfg(target_os = "windows")]
mod notice_modal {
    use super::*;

    #[test]
    fn notice_confirm_closes_the_modal() {
        let mut app = App::new_test_app().expect("test app");
        app.push_modal(Modal::notice("T", &["x".to_string()]));
        assert_eq!(top_modal_kind(&app), Some("Notice"));
        app.confirm_top_modal();
        for _ in 0..200 {
            app.drive_modal_animation();
            if app.modal_stack().is_empty() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the notice never closed");
    }
}

/// #359: a direct spawn (macOS login shell) that fails queues a Notice, shown
/// once the modal stack is empty. The fake seam keeps it hermetic.
#[cfg(target_os = "macos")]
#[test]
fn a_failed_direct_spawn_queues_a_notice() {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    app.test_fail_next_spawn("os error 2");
    let before = app.state().live_terminal_count();

    app.request_new_terminal_from(&LOGIN_ONLY);

    assert_eq!(app.state().live_terminal_count(), before);
    assert_eq!(app.test_pending_notice_count(), 1);
    app.flush_pending_notices();
    assert_eq!(top_modal_kind(&app), Some("Notice"));
    let lines = app.modal_stack().last().unwrap().notice_lines().unwrap();
    assert!(lines.iter().any(|l| l.contains("os error 2")));
}
