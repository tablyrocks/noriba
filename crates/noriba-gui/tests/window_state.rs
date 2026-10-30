//! v0.4.7 — AppState-level tests for the WindowState / power / blink
//! composite predicate matrix. Follows MEMORY
//! `feedback_apptest_appstate_pattern`: App::new_test_app + direct
//! AppState mutation, no OS event loop.

use noriba_config::settings::SettingsState;
use noriba_gui::app::App;
use noriba_gui::state::window_state::PowerSource;

#[test]
fn boot_predicate_is_true_when_active_terminal_present() {
    let mut app = App::new_test_app().unwrap();
    // Seed an active terminal so the `is_some()` clause holds.
    let tid = app.test_seed_active_terminal();
    assert_eq!(app.state().active_terminal, Some(tid));
    // Boot defaults: focused=true, minimized=false, no modal.
    assert!(app.should_blink_tick(), "boot with active terminal → wake");
}

#[test]
fn predicate_falls_when_unfocused() {
    let mut app = App::new_test_app().unwrap();
    let _tid = app.test_seed_active_terminal();
    app.set_window_focus(false);
    assert!(!app.should_blink_tick(), "unfocused → park");
}

#[test]
fn predicate_falls_when_minimized() {
    let mut app = App::new_test_app().unwrap();
    let _tid = app.test_seed_active_terminal();
    app.set_window_minimized(true);
    assert!(!app.should_blink_tick(), "minimized → park");
}

#[test]
fn predicate_falls_on_empty_state_even_when_focused() {
    // Review Focus #3 — active_terminal=None must park blink.
    let app = App::new_test_app().unwrap();
    // Test app defaults to no sessions; active_terminal is None.
    assert!(app.state().active_terminal.is_none());
    assert!(app.state().window_state.focused);
    assert!(!app.state().window_state.minimized);
    assert!(app.state().modal_stack.is_empty());
    assert!(
        !app.should_blink_tick(),
        "empty state → park regardless of focus"
    );
}

#[test]
fn predicate_falls_when_cursor_blinking_setting_false() {
    let mut app = App::new_test_app().unwrap();
    let _tid = app.test_seed_active_terminal();
    app.test_set_cursor_blinking(false);
    assert!(!app.should_blink_tick(), "cursor_blinking=false → park");
}

#[test]
fn set_window_focus_is_idempotent() {
    // Review Focus #2 spillover — repeated calls with same value must not
    // touch condvar / repaint.
    let mut app = App::new_test_app().unwrap();
    let _tid = app.test_seed_active_terminal();
    let initial = app.state().window_state.focused;
    app.set_window_focus(initial);
    app.set_window_focus(initial);
    app.set_window_focus(initial);
    assert_eq!(app.state().window_state.focused, initial);
}

#[test]
fn set_window_minimized_is_idempotent_on_restore_when_already_visible() {
    // Review Focus #2 — SIZE_RESTORED from normal resize.
    let mut app = App::new_test_app().unwrap();
    let _tid = app.test_seed_active_terminal();
    assert!(!app.state().window_state.minimized);
    app.set_window_minimized(false);
    app.set_window_minimized(false);
    app.set_window_minimized(false);
    assert!(!app.state().window_state.minimized);
}

#[test]
fn ambient_frame_interval_matrix() {
    let mut app = App::new_test_app().unwrap();
    // AC + fg → 100
    app.set_window_focus(true);
    app.set_power_source(PowerSource::Ac);
    assert_eq!(app.ambient_frame_interval_ms(), 100);
    // AC + bg → 100
    app.set_window_focus(false);
    app.set_power_source(PowerSource::Ac);
    assert_eq!(app.ambient_frame_interval_ms(), 100);
    // DC + fg → 100 (UX priority)
    app.set_window_focus(true);
    app.set_power_source(PowerSource::Battery);
    assert_eq!(app.ambient_frame_interval_ms(), 100);
    // DC + bg + defer=on → 250
    app.set_window_focus(false);
    app.set_power_source(PowerSource::Battery);
    assert!(app.settings().power.battery_defer_background_ticks);
    assert_eq!(app.ambient_frame_interval_ms(), 250);
    // DC + bg + defer=off → 100 (opt-out respected)
    let mut opt_out = SettingsState::default();
    opt_out.power.battery_defer_background_ticks = false;
    let mut app2 = App::new_test_app_with_settings(opt_out).unwrap();
    app2.set_window_focus(false);
    app2.set_power_source(PowerSource::Battery);
    assert_eq!(app2.ambient_frame_interval_ms(), 100);
    // Unknown power → 100 (Review Focus #4 fallback)
    let mut app3 = App::new_test_app().unwrap();
    app3.set_window_focus(false);
    app3.set_power_source(PowerSource::Unknown);
    assert_eq!(app3.ambient_frame_interval_ms(), 100);
}

#[test]
fn invalidate_for_blink_does_not_panic_on_empty_state() {
    // Empty state → main_terminal_body_rect() returns None → fallback to
    // full invalidate. The window is a test window with no children, but
    // the call must not panic.
    let app = App::new_test_app().unwrap();
    app.invalidate_for_blink();
}

#[test]
fn spawning_first_terminal_from_empty_state_refreshes_blink() {
    // Empty state predicate = false. After spawn (fake) an active
    // terminal, the predicate flips to true.
    let mut app = App::new_test_app().unwrap();
    assert!(!app.should_blink_tick(), "empty → park");
    let _tid = app.test_seed_active_terminal();
    // In production, spawn_terminal() would call refresh_blink_tick_awake.
    // test_seed_active_terminal() just mutates AppState; we invoke the
    // refresh manually and verify the predicate now agrees.
    app.refresh_blink_tick_awake();
    assert!(app.should_blink_tick(), "seeded active terminal → wake");
}

#[test]
fn closing_last_terminal_parks_blink() {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    app.refresh_blink_tick_awake();
    assert!(app.should_blink_tick());
    // Mark the terminal closed at AppState level (does not spawn/despawn a Session).
    app.test_close_terminal(tid);
    app.refresh_blink_tick_awake();
    assert!(!app.should_blink_tick(), "no active terminal → park");
}

#[test]
fn opening_modal_parks_blink() {
    let mut app = App::new_test_app().unwrap();
    let _tid = app.test_seed_active_terminal();
    app.refresh_blink_tick_awake();
    assert!(app.should_blink_tick());
    app.test_push_dummy_modal();
    app.refresh_blink_tick_awake();
    assert!(!app.should_blink_tick(), "modal open → park");
    app.test_pop_modal();
    app.refresh_blink_tick_awake();
    assert!(app.should_blink_tick(), "modal closed → wake");
}

#[cfg(target_os = "windows")]
#[test]
fn windows_never_takes_the_partial_redraw_path() {
    let app = App::new_test_app().unwrap();
    assert!(!app.window().supports_partial_redraw());
}
