//! v0.5.1 sidebar collapse against a headless test `App` (both OSes):
//! the toggle itself here; the rail's hit targets and clicks through the
//! OS-neutral `InputRouter` are added by later tasks.

use noriba_gui::app::App;
use noriba_gui::dispatch::WidgetAction;

#[test]
fn toggle_flips_the_flag_and_keeps_the_width() {
    let mut app = App::new_test_app().expect("test app");
    app.state_mut().sidebar_width = 333.0;
    assert!(!app.state().sidebar_collapsed);
    app.toggle_sidebar();
    assert!(app.state().sidebar_collapsed);
    assert_eq!(app.state().sidebar_width, 333.0);
    app.toggle_sidebar();
    assert!(!app.state().sidebar_collapsed);
    assert_eq!(app.state().sidebar_width, 333.0);
}

#[test]
fn dispatching_toggle_sidebar_toggles() {
    let mut app = App::new_test_app().expect("test app");
    app.dispatch(WidgetAction::ToggleSidebar);
    assert!(app.state().sidebar_collapsed);
    app.dispatch(WidgetAction::ToggleSidebar);
    assert!(!app.state().sidebar_collapsed);
}

/// Review Focus #3: a toggle during a splitter drag ends the drag, so the
/// pointer can no longer resize the hidden sidebar.
#[test]
fn toggling_ends_a_splitter_drag() {
    let mut app = App::new_test_app().expect("test app");
    let width = app.state().sidebar_width;
    app.start_splitter_drag(300.0);
    assert!(app.is_splitter_dragging());
    app.toggle_sidebar();
    assert!(!app.is_splitter_dragging());
    app.drag_splitter_to(380.0);
    assert_eq!(app.state().sidebar_width, width);
}
