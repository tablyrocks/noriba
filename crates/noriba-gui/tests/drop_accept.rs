//! v0.5.0-mac.4 (spec §4-1): `App::drop_would_accept` answers the drop
//! gate without side effects (macOS `draggingEntered:` / `draggingUpdated:`
//! feedback), and `App::on_drop_files` quotes with `DropQuoting::current()`.
//! Runs on both OSes against a headless test `App` with a `FakePty` session.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use noriba_gui::app::App;
use noriba_gui::state::modal::Modal;
use noriba_pty::FakePty;

/// A test app with one active FakePty-backed terminal and one rendered
/// frame, so `main_terminal_body_rect` (the gate's geometry) exists.
fn rendered_app() -> (App, Arc<Mutex<FakePty>>) {
    let mut app = App::new_test_app().expect("test app");
    let (_tid, fake) = app.test_seed_fake_session();
    let _ = app.render();
    (app, fake)
}

/// The centre of the main terminal body, in client physical px.
fn body_center_px(app: &App) -> (i32, i32) {
    let r = app
        .main_terminal_body_rect()
        .expect("body rect after the first frame");
    let s = app.present_scale();
    (
        ((r.x + r.width / 2.0) * s) as i32,
        ((r.y + r.height / 2.0) * s) as i32,
    )
}

fn outgoing(fake: &Mutex<FakePty>) -> Vec<u8> {
    fake.lock().unwrap().outgoing().to_vec()
}

#[test]
fn drop_would_accept_inside_main_terminal_body() {
    let (app, _fake) = rendered_app();
    let (x, y) = body_center_px(&app);
    assert!(app.drop_would_accept(x, y));
}

#[test]
fn drop_would_accept_rejects_outside_main_terminal_body() {
    let (app, _fake) = rendered_app();
    // The window's top-left corner is padding / sidebar, never the body.
    assert!(!app.drop_would_accept(0, 0));
}

#[test]
fn drop_would_accept_rejects_while_a_modal_is_open() {
    let (mut app, _fake) = rendered_app();
    let (x, y) = body_center_px(&app);
    app.push_modal(Modal::new_project());
    assert!(!app.drop_would_accept(x, y));
}

#[test]
fn drop_would_accept_rejects_without_an_active_terminal() {
    let mut app = App::new_test_app().expect("test app");
    let _ = app.render();
    assert!(app.main_terminal_body_rect().is_none());
    assert!(!app.drop_would_accept(400, 300));
}

#[test]
fn drop_would_accept_has_no_side_effects() {
    let (app, fake) = rendered_app();
    let (x, y) = body_center_px(&app);
    for _ in 0..3 {
        let _ = app.drop_would_accept(x, y);
    }
    assert!(outgoing(&fake).is_empty());
    assert!(app.modal_stack().is_empty());
}

#[test]
fn on_drop_files_sends_plain_path_verbatim() {
    let (mut app, fake) = rendered_app();
    let (x, y) = body_center_px(&app);
    app.on_drop_files(vec![PathBuf::from("/tmp/plain.txt")], x, y);
    assert_eq!(outgoing(&fake), b"/tmp/plain.txt");
}

#[test]
fn on_drop_files_outside_body_sends_nothing() {
    let (mut app, fake) = rendered_app();
    app.on_drop_files(vec![PathBuf::from("/tmp/plain.txt")], 0, 0);
    assert!(outgoing(&fake).is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn on_drop_files_uses_backslash_quoting_on_macos() {
    let (mut app, fake) = rendered_app();
    let (x, y) = body_center_px(&app);
    app.on_drop_files(
        vec![PathBuf::from("/tmp/a b.txt"), PathBuf::from("/tmp/it's")],
        x,
        y,
    );
    assert_eq!(outgoing(&fake), b"/tmp/a\\ b.txt /tmp/it\\'s");
}

#[cfg(target_os = "windows")]
#[test]
fn on_drop_files_keeps_double_quote_form_on_windows() {
    let (mut app, fake) = rendered_app();
    let (x, y) = body_center_px(&app);
    app.on_drop_files(vec![PathBuf::from("C:\\a b.txt")], x, y);
    assert_eq!(outgoing(&fake), b"\"C:\\a b.txt\"");
}
