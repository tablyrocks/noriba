//! v0.5.0-mac.4 Task 4 (spec §4-3): `App::request_new_terminal` is the one
//! entry for every "new terminal" request. These drive
//! `request_new_terminal_from` with an injected candidate list so both
//! plans run on either OS without spawning a real shell. The macOS
//! "single candidate spawns immediately" happy path spawns the user's
//! login shell, so it is covered by manual QA (M: ShellPicker single
//! candidate), not here.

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

    #[test]
    fn new_terminal_shortcut_opens_the_picker() {
        let mut app = App::new_test_app().expect("test app");
        assert!(app.dispatch_shortcut(ShortcutAction::OpenShellPicker));
        assert_eq!(top_modal_kind(&app), Some("ShellPicker"));
    }
}
