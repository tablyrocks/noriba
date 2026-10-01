#![cfg(target_os = "windows")]
//! QA WIN-009 through the real `wnd_proc` + `Runner`: the OS's
//! `WM_SIZE(SIZE_MINIMIZED / SIZE_RESTORED)` parks and wakes the anim tick.
//! The awake bit is one process-wide flag (`ANIM_TICK_WAKE`), so this file
//! holds a single test (same reason as `anim_tick_wake.rs`).

use noriba_config::settings::SettingsState;
use noriba_gui::animation::SplitterDrag;
use noriba_gui::app::App;
use noriba_gui::widget_id::WidgetId;
use noriba_gui::window::test_synth::install_handler_for_test;
use noriba_gui::window::{Runner, Window};

#[test]
fn os_minimize_parks_the_anim_tick_and_os_restore_wakes_it_through_the_runner() {
    let window = Window::create_test_with_real_proc().expect("window");
    let mut app = App::new_test_app_on(window, SettingsState::default(), Vec::new()).expect("app");
    let tid = app.test_seed_active_terminal();
    app.on_hover_change(None, Some(WidgetId::TerminalListItem(tid)));
    app.animations_mut().splitter_drag = Some(SplitterDrag {
        drag_start_x: 300.0,
        drag_start_width: 288.0,
    });
    let mut h = install_handler_for_test(window, Runner::new(app));
    assert!(h.handler().app().test_anim_tick_awake());

    h.minimize_no_activate();
    assert!(
        !h.handler().app().test_anim_tick_awake(),
        "WM_SIZE(SIZE_MINIMIZED) parks it"
    );
    h.restore_no_activate();
    assert!(
        h.handler().app().test_anim_tick_awake(),
        "WM_SIZE(SIZE_RESTORED) wakes it"
    );
}
