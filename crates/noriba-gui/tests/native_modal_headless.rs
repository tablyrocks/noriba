#![cfg(target_os = "macos")]
//! v0.4.20: App-level native modal behaviour on a headless macOS window.

use noriba_gui::app::App;
use noriba_gui::state::modal::{Modal, ModalPresentation};
use noriba_gui::widget_id::WidgetId;

fn test_app() -> App {
    App::new_test_app().expect("headless test app")
}

#[test]
fn headless_modals_stay_inline_by_default() {
    let mut app = test_app();
    app.push_modal(Modal::new_project());
    assert!(!app.modal_is_native());
    assert_eq!(app.state().modal_presentation, ModalPresentation::Inline);
}

#[test]
fn opted_in_headless_modal_is_native_from_the_declaration_on() {
    let mut app = test_app();
    app.test_headless_native_modals();
    app.push_modal(Modal::new_project());
    assert!(
        app.modal_is_native(),
        "native before any surface exists (spec §3.2)"
    );
    assert_eq!(
        app.state().modal_presentation,
        ModalPresentation::NativeWindow
    );
    // No surface painted yet: a click anywhere lands on the modal frame.
    assert_eq!(app.hit_test_at(5.0, 5.0), Some(WidgetId::ModalFrame));
    app.test_render_modal_surfaces();
    let center = app
        .test_modal_widget_center_px(&WidgetId::ModalPrimaryButton)
        .expect("primary button painted");
    let s = app.input_scale();
    assert_eq!(
        app.hit_test_at(center.0 as f32 / s, center.1 as f32 / s),
        Some(WidgetId::ModalPrimaryButton)
    );
}

#[test]
fn a_failed_surface_falls_back_to_inline_until_the_stack_empties() {
    let mut app = test_app();
    app.test_headless_native_modals();
    app.window().test_fail_next_modal_surface();
    app.push_modal(Modal::new_project());
    assert!(!app.modal_is_native());
    assert_eq!(app.state().modal_presentation, ModalPresentation::Inline);
    app.pop_modal();
    app.push_modal(Modal::new_project());
    assert!(
        app.modal_is_native(),
        "an emptied stack clears the fallback"
    );
}
