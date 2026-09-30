//! QA WIN-009: minimizing parks the animation tick thread and restoring
//! wakes it again while an animation is still running (v0.5.0-mac.5b: the
//! awake predicate now includes `!is_hidden()` on both OSes).
//!
//! The awake bit is one process-wide flag, so this file holds a single test:
//! a second test running in parallel would overwrite it.

use noriba_gui::animation::SplitterDrag;
use noriba_gui::app::App;

#[test]
fn minimize_parks_the_anim_tick_and_restore_wakes_it_again() {
    let mut app = App::new_test_app().expect("test app");
    let tid = app.test_seed_active_terminal();
    assert_eq!(app.state().active_terminal, Some(tid));

    // A hover fade starts the thread...
    app.on_hover_change(
        None,
        Some(noriba_gui::widget_id::WidgetId::TerminalListItem(tid)),
    );
    assert!(app.test_anim_tick_awake(), "a hover fade wakes the tick");

    // ...and a splitter drag keeps an animation active without a timer, so
    // the restore step below does not race the 100 ms hover fade.
    app.animations_mut().splitter_drag = Some(SplitterDrag {
        drag_start_x: 300.0,
        drag_start_width: 288.0,
    });

    app.set_window_minimized(true);
    assert!(
        !app.test_anim_tick_awake(),
        "a minimized window parks the anim tick even mid-animation"
    );

    app.set_window_minimized(false);
    assert!(
        app.test_anim_tick_awake(),
        "restoring wakes the anim tick for the running animation"
    );

    // Occlusion (macOS) behaves the same way.
    app.set_window_occluded(true);
    assert!(!app.test_anim_tick_awake());
    app.set_window_occluded(false);
    assert!(app.test_anim_tick_awake());
}
