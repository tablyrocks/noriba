#![cfg(target_os = "windows")]

//! v0.4.7 — App::render Phase A / Gate 1 / Phase B integration tests.
//! Uses FakePty so no real shell spawns; drives App::render directly.

use noriba_gui::app::App;
use noriba_gui::state::session_status::{RunBy, SessionStatus};
use noriba_terminal::ShellIntegrationEvent;
use std::time::{Duration, Instant};

#[test]
fn render_visible_calls_present() {
    let mut app = App::new_test_app().unwrap();
    let before = app.test_present_count();
    let _ = app.render();
    let after = app.test_present_count();
    assert!(
        after > before,
        "visible render must call Present at least once"
    );
}

#[test]
fn render_minimized_does_not_call_present() {
    let mut app = App::new_test_app().unwrap();
    app.set_window_minimized(true);
    let before = app.test_present_count();
    let _ = app.render();
    let _ = app.render();
    let _ = app.render();
    let after = app.test_present_count();
    assert_eq!(after, before, "minimized render must skip Present entirely");
}

#[test]
fn render_minimized_still_pumps_sessions() {
    // Phase A must run even while minimized: PTY output must land in
    // Session.terminal() so background OSC 133 / bell / crash events
    // continue to fire.
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_fake_session_with_pending_bytes(b"hello\n");
    app.set_window_minimized(true);
    let _ = app.render();
    let terminal_content = app.test_session_visible_text(tid);
    assert!(
        terminal_content.contains("hello"),
        "Phase A pump must run under minimize (got: {terminal_content:?})"
    );
}

#[test]
fn render_after_restore_calls_present_again() {
    let mut app = App::new_test_app().unwrap();
    app.set_window_minimized(true);
    let _ = app.render();
    let mid = app.test_present_count();
    app.set_window_minimized(false);
    let _ = app.render();
    let after = app.test_present_count();
    assert!(
        after > mid,
        "restore must resume Present (got {mid} → {after})"
    );
}

/// Regression for QA-6 (v0.4.7 manual QA): when the window is minimized and a
/// long-running command reports completion via OSC 133 D, `App::render`'s
/// Phase A must still drive the notification pipeline — queueing a completion
/// notification AND flashing the taskbar — even though Phase B is skipped by
/// Gate 1. Pairs with the wnd_proc-level fix that dispatches `on_paint`
/// directly on `WM_NORIBA_WAKE` while iconic, so `App::render` actually
/// runs to reach this code path in production.
#[test]
fn render_minimized_processes_completion_event_and_fires_taskbar_flash() {
    let mut app = App::new_test_app().unwrap();
    // Session must exist for push_shell_event_for_test / set_session_status_for_test.
    let tid = app.test_seed_fake_session_with_pending_bytes(b"");

    // Simulate: WM_SIZE(SIZE_MINIMIZED) fired (cached state) AND the OS
    // reports the window as not active — the real `is_window_active()`
    // returns false when `IsIconic(hwnd)` is true, so this mirrors what
    // `sync_shell_integration_events` observes in production.
    app.set_window_minimized(true);
    app.set_window_active_for_test(false);

    // Seed a Running status past the 5s default threshold, then queue a
    // successful CommandFinish event — the OSC 133 D shape that
    // `sleep 6; echo done` produces when its shell is still alive.
    app.set_session_status_for_test(
        tid,
        SessionStatus::Running {
            command: Some("sleep 6; echo done".into()),
            start: Instant::now() - Duration::from_secs(6),
            by: RunBy::Process,
        },
    );
    app.push_shell_event_for_test(
        tid,
        ShellIntegrationEvent::CommandFinish { exit_code: Some(0) },
    );

    let before_flash = app.flash_taskbar_call_count();
    let _ = app.render();
    let after_flash = app.flash_taskbar_call_count();

    assert!(
        after_flash > before_flash,
        "flash_taskbar must fire when Phase A processes CommandFinish while minimized (was {before_flash}, now {after_flash})"
    );
}
