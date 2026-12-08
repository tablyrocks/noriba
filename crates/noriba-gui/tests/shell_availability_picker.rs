//! #359 Task 6: the App probes the shells at each picker open and feeds the
//! result to the open picker; a shell this PC cannot start is not confirmed.
#![cfg(target_os = "windows")]

use std::sync::atomic::Ordering;

use noriba_gui::app::App;
use noriba_gui::state::modal::ModalAnimation;
use noriba_gui::state::shell_choice::{PickerShellEntry, ShellAvailability};
use noriba_gui::widget_id::NewTerminalShell;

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

fn ps7_missing() -> ShellAvailability {
    ShellAvailability {
        ps5: Some(true),
        ps7: Some(false),
        wsl: Some(true),
    }
}

fn open_picker_with_ps7_missing(app: &mut App) -> std::sync::Arc<std::sync::atomic::AtomicUsize> {
    let calls = app.test_set_shell_probe_answer(ps7_missing());
    app.request_new_terminal_from(&WINDOWS_THREE);
    app.test_wait_shell_probe();
    calls
}

#[test]
fn the_probe_answer_reaches_the_open_picker_and_the_state() {
    let mut app = App::new_test_app().expect("test app");
    open_picker_with_ps7_missing(&mut app);
    let picker = app.modal_stack().last().expect("picker");
    assert_eq!(
        picker.shell_availability().expect("picker").ps7,
        Some(false)
    );
    assert_eq!(app.state().shell_availability.ps7, Some(false));
}

#[test]
fn a_probe_answer_that_adds_notes_resizes_the_open_pickers_window() {
    let mut app = App::new_test_app().expect("test app");
    app.test_set_shell_probe_answer(ShellAvailability {
        ps5: Some(true),
        ps7: Some(false),
        wsl: Some(false),
    });
    app.request_new_terminal_from(&WINDOWS_THREE);
    let (_, before) = app
        .window()
        .test_modal_surface_size_dip(0)
        .expect("the picker has a native window");
    app.test_wait_shell_probe();
    let (_, after) = app
        .window()
        .test_modal_surface_size_dip(0)
        .expect("the picker keeps its native window");
    assert!(
        after > before,
        "two notes make the window taller: {before} -> {after}"
    );
    let wanted = app.modal_stack().last().expect("picker").desired_size().1;
    assert!((after - wanted).abs() < 0.5, "{after} vs {wanted}");
}

#[test]
fn opening_the_picker_issues_one_probe() {
    let mut app = App::new_test_app().expect("test app");
    let calls = app.test_set_shell_probe_answer(ps7_missing());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    app.request_new_terminal_from(&WINDOWS_THREE);
    app.test_wait_shell_probe();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn a_missing_shell_is_not_confirmed() {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    open_picker_with_ps7_missing(&mut app);
    app.confirm_shell_picker(NewTerminalShell::Ps7);
    let top = app.modal_stack().last().expect("picker stays");
    assert!(!matches!(top.animation, ModalAnimation::Closing { .. }));
    assert!(app.test_fake_spawns().is_empty());
}

#[test]
fn an_available_shell_is_confirmed() {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    open_picker_with_ps7_missing(&mut app);
    app.confirm_shell_picker(NewTerminalShell::Ps5);
    let top = app.modal_stack().last().expect("picker closing");
    assert!(matches!(top.animation, ModalAnimation::Closing { .. }));
}

#[test]
fn a_picker_opened_after_a_cached_answer_is_built_from_it() {
    let mut app = App::new_test_app().expect("test app");
    let calls = open_picker_with_ps7_missing(&mut app);
    app.test_pop_modal();

    app.request_new_terminal_from(&WINDOWS_THREE);

    // Before the re-probe answers: the picker must come from the cached state.
    let picker = app.modal_stack().last().expect("picker");
    assert_eq!(
        picker.shell_availability().expect("picker").ps7,
        Some(false)
    );
    assert_ne!(
        picker.focused_ordinal, 1,
        "focus is not on the missing PS 7"
    );

    app.test_wait_shell_probe();
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

fn fail_one_spawn(app: &mut App, msg: &str) {
    app.test_fail_next_spawn(msg);
    app.request_new_terminal_from(&WINDOWS_THREE);
    app.test_wait_shell_probe();
    app.confirm_shell_picker(NewTerminalShell::Ps5);
    app.test_finish_modal_close();
}

fn top_notice_lines(app: &App) -> Vec<String> {
    let top = app.modal_stack().last().expect("a modal");
    assert_eq!(top.form.kind_name(), "Notice");
    top.notice_lines().expect("notice lines").to_vec()
}

#[test]
fn a_failed_start_shows_a_notice_with_the_error() {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    let before = app.state().live_terminal_count();
    fail_one_spawn(&mut app, "os error 2");
    app.flush_pending_notices();
    assert!(
        top_notice_lines(&app)
            .iter()
            .any(|l| l.contains("os error 2"))
    );
    assert_eq!(app.state().live_terminal_count(), before);
}

#[test]
fn a_notice_waits_while_another_modal_is_open() {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    fail_one_spawn(&mut app, "os error 2");
    app.push_modal(noriba_gui::state::modal::Modal::new_project());
    app.flush_pending_notices();
    assert_eq!(
        app.modal_stack().last().unwrap().form.kind_name(),
        "NewProject"
    );
    assert_eq!(app.test_pending_notice_count(), 1);
    app.close_top_modal_cancel();
    app.test_finish_modal_close();
    app.flush_pending_notices();
    assert_eq!(app.test_pending_notice_count(), 0);
    top_notice_lines(&app);
}

#[test]
fn two_failures_queue_two_notices_shown_one_at_a_time() {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    fail_one_spawn(&mut app, "first error");
    fail_one_spawn(&mut app, "second error");
    assert_eq!(app.test_pending_notice_count(), 2);
    app.flush_pending_notices();
    assert!(
        top_notice_lines(&app)
            .iter()
            .any(|l| l.contains("first error"))
    );
    app.flush_pending_notices();
    assert_eq!(app.test_pending_notice_count(), 1, "one at a time");
    app.close_top_modal_cancel();
    app.test_finish_modal_close();
    app.flush_pending_notices();
    assert!(
        top_notice_lines(&app)
            .iter()
            .any(|l| l.contains("second error"))
    );
}
