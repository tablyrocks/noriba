//! Quit flow (v0.5.0-mac.4 Task 6, spec §2-3).

use super::test_host;
use crate::platform::macos::event_loop::PendingInput;
use crate::platform::macos::window::{
    QUIT_CONFIRMED, TerminateReply, Window, close_request_brings_app_forward, terminate_reply,
};

#[test]
fn terminate_reply_lets_only_a_confirmed_quit_through() {
    assert_eq!(terminate_reply(true), TerminateReply::Now);
    assert_eq!(
        terminate_reply(false),
        TerminateReply::CancelAndRequestClose
    );
}

#[test]
fn close_request_brings_the_app_forward_only_for_a_visible_answer() {
    // ExitApp (or the modal that blocked the quit) must be seen, even
    // after Dock ▸ Quit / logout while noriba is hidden or minimized.
    assert!(close_request_brings_app_forward(Some(true), false));
    // A busy host still has the request queued: it may show ExitApp.
    assert!(close_request_brings_app_forward(None, false));
    // Nothing to show, or the quit is already on its way.
    assert!(!close_request_brings_app_forward(Some(false), false));
    assert!(!close_request_brings_app_forward(Some(true), true));
    assert!(!close_request_brings_app_forward(None, true));
}

#[test]
fn headless_post_quit_never_arms_the_terminate_gate() {
    // No test creates an AppKit-backed `Window`, so nothing else in this
    // binary can set the flag.
    Window::headless().post_quit();
    assert!(!QUIT_CONFIRMED.load(std::sync::atomic::Ordering::SeqCst));
}

#[test]
fn close_request_while_a_modal_is_open_does_nothing() {
    // The ⌘Q cancel path re-enters `App::on_close_request` through
    // `PendingInput::CloseRequest`; with a modal up it must be a no-op
    // (Windows parity: ✕ under a modal is ignored).
    let Some(mut host) = test_host() else { return };
    host.app.test_seed_active_terminal();
    host.app
        .push_modal(crate::state::modal::Modal::new_project());

    host.apply(PendingInput::CloseRequest);

    assert_eq!(host.app.modal_stack().len(), 1);
    assert_eq!(
        host.app.modal().map(|m| m.form.kind_name()),
        Some("NewProject")
    );
}

#[test]
fn second_cmd_q_while_exit_app_is_open_neither_stacks_nor_quits() {
    // ⌘Q #1 → applicationShouldTerminate: cancels and re-asks through
    // CloseRequest → ExitApp modal. ⌘Q #2 arrives while that modal is
    // still open: the gate must cancel again (nothing called post_quit)
    // and the re-asked on_close_request must be a no-op — no second
    // ExitApp is stacked and the app does not quit.
    let Some(mut host) = test_host() else { return };
    host.app.test_seed_active_terminal();

    // ⌘Q #1.
    assert_eq!(
        terminate_reply(QUIT_CONFIRMED.load(std::sync::atomic::Ordering::SeqCst)),
        TerminateReply::CancelAndRequestClose
    );
    host.apply(PendingInput::CloseRequest);
    assert_eq!(host.app.modal_stack().len(), 1);
    assert_eq!(
        host.app.modal().map(|m| m.form.kind_name()),
        Some("ExitApp")
    );

    // ⌘Q #2, ExitApp still up.
    assert_eq!(
        terminate_reply(QUIT_CONFIRMED.load(std::sync::atomic::Ordering::SeqCst)),
        TerminateReply::CancelAndRequestClose
    );
    host.apply(PendingInput::CloseRequest);
    assert_eq!(host.app.modal_stack().len(), 1, "no second ExitApp stacked");
    assert_eq!(
        host.app.modal().map(|m| m.form.kind_name()),
        Some("ExitApp")
    );
    assert!(
        !QUIT_CONFIRMED.load(std::sync::atomic::Ordering::SeqCst),
        "the repeated ⌘Q must not confirm a quit"
    );
}
