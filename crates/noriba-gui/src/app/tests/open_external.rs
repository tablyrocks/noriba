//! Issue #3 Task 6: the confirmation modal before a link / file leaves the
//! viewer. Enter / Esc are Cancel, only the Open button opens anything.
#![cfg(target_os = "windows")]

use std::path::PathBuf;
use std::time::Duration;

use noriba_viewer::link::ExternalKind;

use crate::app::App;
use crate::state::modal::Modal;

fn settle(app: &mut App) {
    for _ in 0..200 {
        app.drive_modal_animation();
        if app.state().modal_stack.is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the modal never closed");
}

fn opened(app: &App) -> (Vec<String>, Vec<PathBuf>) {
    (
        app.window().test_opened_urls(),
        app.window().test_opened_paths(),
    )
}

#[test]
fn open_external_starts_on_cancel_and_enter_cancels() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(Modal::open_external(
        ExternalKind::Url,
        "https://a.example/x".into(),
    ));
    app.confirm_top_modal(); // Enter on the initially focused Cancel
    settle(&mut app);
    assert_eq!(opened(&app), (vec![], vec![]));
}

#[test]
fn open_external_escape_cancels() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(Modal::open_external(
        ExternalKind::Url,
        "https://a.example/x".into(),
    ));
    app.close_top_modal_cancel();
    settle(&mut app);
    assert_eq!(opened(&app), (vec![], vec![]));
}

#[test]
fn open_external_open_button_opens_the_url() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(Modal::open_external(
        ExternalKind::Url,
        "https://a.example/x".into(),
    ));
    app.state_mut().modal_stack.last_mut().unwrap().focus_next(); // Tab -> Open
    app.confirm_top_modal();
    settle(&mut app);
    assert_eq!(
        opened(&app),
        (vec!["https://a.example/x".to_string()], vec![])
    );
}

#[test]
fn open_external_open_button_opens_the_path() {
    let path = PathBuf::from(r"C:\work\docs");
    for kind in [
        ExternalKind::Folder,
        ExternalKind::File,
        ExternalKind::Image,
    ] {
        let mut app = App::new_test_app().unwrap();
        app.push_modal(Modal::open_external(kind, path.display().to_string()));
        app.state_mut().modal_stack.last_mut().unwrap().focus_next();
        app.confirm_top_modal();
        settle(&mut app);
        assert_eq!(opened(&app), (vec![], vec![path.clone()]), "{kind:?}");
        assert_eq!(
            app.window().test_opened_path_is_dir(),
            [kind == ExternalKind::Folder],
            "{kind:?}"
        );
    }
}
