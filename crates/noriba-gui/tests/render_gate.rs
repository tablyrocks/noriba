//! v0.4.7 — App::render Phase A / Gate 1 / Phase B integration tests.
//! Uses FakePty so no real shell spawns; drives App::render directly.

use noriba_gui::app::App;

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
