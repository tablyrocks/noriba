//! #359: the Notice modal (one OK button) closes through the app's confirm path.
#![cfg(target_os = "windows")]

use std::time::Duration;

use crate::app::App;
use crate::state::modal::Modal;

#[test]
fn notice_confirm_closes_the_modal() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(Modal::notice("T", &["x".to_string()]));
    assert_eq!(app.state().modal_stack.len(), 1);
    app.confirm_top_modal();
    for _ in 0..200 {
        app.drive_modal_animation();
        if app.state().modal_stack.is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the notice never closed");
}
