//! v0.5.0-mac.5a (spec §2-2): Low Power Mode is a second power-saving
//! axis next to AC / battery. `App::set_window_low_power_mode` caches it
//! in `WindowState`, and `App::ambient_frame_interval_ms` defers the
//! background ambient tick for it exactly as it does on battery. Runs on
//! both OSes against a headless test `App` (Windows never sets the flag in
//! production, but the setter and predicate are shared code).

use noriba_config::settings::SettingsState;
use noriba_gui::app::App;
use noriba_gui::state::window_state::PowerSource;

#[test]
fn low_power_mode_defers_the_background_tick_on_ac() {
    let mut app = App::new_test_app().expect("test app");
    app.set_power_source(PowerSource::Ac);
    app.set_window_focus(false);
    assert_eq!(app.ambient_frame_interval_ms(), 100, "AC + bg → 100");

    app.set_window_low_power_mode(true);
    assert!(app.state().window_state.low_power_mode);
    assert_eq!(app.ambient_frame_interval_ms(), 250, "AC + bg + LPM → 250");

    app.set_window_focus(true);
    assert_eq!(app.ambient_frame_interval_ms(), 100, "foreground wins");

    app.set_window_focus(false);
    app.set_window_low_power_mode(false);
    assert!(!app.state().window_state.low_power_mode);
    assert_eq!(app.ambient_frame_interval_ms(), 100, "LPM off → 100");
}

#[test]
fn low_power_mode_respects_the_opt_out() {
    let mut opt_out = SettingsState::default();
    opt_out.power.battery_defer_background_ticks = false;
    let mut app = App::new_test_app_with_settings(opt_out).expect("test app");
    app.set_window_focus(false);
    app.set_window_low_power_mode(true);
    assert_eq!(app.ambient_frame_interval_ms(), 100);
}

#[test]
fn set_window_low_power_mode_is_idempotent() {
    let mut app = App::new_test_app().expect("test app");
    assert!(!app.state().window_state.low_power_mode, "boot: off");
    app.set_window_low_power_mode(false);
    app.set_window_low_power_mode(true);
    app.set_window_low_power_mode(true);
    assert!(app.state().window_state.low_power_mode);
}
