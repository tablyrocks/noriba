use crate::app::App;

fn app_with_viewer() -> App {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    app.test_state_mut()
        .viewer
        .open(tid, std::path::PathBuf::from("/w/a.md"), true);
    app.test_layout_frame();
    app
}

#[test]
fn no_viewer_means_no_split() {
    let mut app = App::new_test_app().unwrap();
    app.test_seed_active_terminal();
    app.test_layout_frame();
    assert!(app.test_viewer_split().is_none());
}

#[test]
fn dragging_the_viewer_splitter_updates_the_ratio_and_persists_on_release() {
    let mut app = app_with_viewer();
    let split = app.test_viewer_split().expect("viewer is laid out");
    app.start_viewer_splitter_drag(split.splitter.x);
    assert!(app.is_viewer_splitter_dragging());
    app.drag_viewer_splitter_to(split.splitter.x - 100.0);
    assert!(app.state().viewer.width_ratio > 0.5);
    app.end_viewer_splitter_drag();
    assert_eq!(
        app.settings().viewer.width_ratio,
        app.state().viewer.width_ratio
    );
    assert!(!app.is_viewer_splitter_dragging());
}
