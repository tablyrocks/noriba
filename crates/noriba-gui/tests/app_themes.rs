//! v0.5.3: app themes through App with a recording test window (spec §6).
//! Runs on both OSes.

use noriba_gui::app::App;

#[test]
fn a_test_window_records_dark_chrome_requests() {
    let app = App::new_test_app().expect("test app");
    let _ = app.window().test_dark_chrome_requests(); // drain boot-time calls
    app.window().set_dark_chrome(true);
    app.window().set_dark_chrome(false);
    assert_eq!(app.window().test_dark_chrome_requests(), vec![true, false]);
    assert!(
        app.window().test_dark_chrome_requests().is_empty(),
        "drained"
    );
}
