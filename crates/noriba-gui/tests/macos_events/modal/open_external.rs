use objc2_app_kit::{NSEventModifierFlags as F, NSEventType};

use noriba_gui::platform::macos::side_effects::{self, SideEffect};
use noriba_gui::platform::macos::test_synth::{
    MacHarness,
    events::{self, kc},
};
use noriba_gui::state::modal::Modal;
use noriba_gui::widget_id::WidgetId;

use super::{sheet_key, sheet_widget_point, top_modal_kind};

fn open_external_sheet(h: &MacHarness) {
    h.with_app(|app| {
        app.push_modal(Modal::open_external(
            noriba_viewer::link::ExternalKind::Url,
            "https://a.example/x".into(),
        ))
    });
    h.wait_for_sheets(1);
    assert_eq!(top_modal_kind(h), Some("OpenExternal"));
}

/// OpenExternal starts on Cancel, so Enter closes the sheet and opens nothing.
pub fn open_external_enter_is_cancel_and_opens_nothing() {
    let h = MacHarness::new();
    h.seed_fake_session();
    open_external_sheet(&h);
    side_effects::take_for_test();
    sheet_key(&h, F::empty(), "\r", "\r", kc::RETURN);
    h.pump_until("closed", |h| {
        h.render();
        h.main.window.attachedSheet().is_none()
    });
    assert!(h.with_app(|app| app.modal_stack().is_empty()));
    let effects = side_effects::take_for_test();
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, SideEffect::OpenUrl(_) | SideEffect::OpenPath(_))),
        "{effects:?}"
    );
}

/// Clicking Open ends the sheet and opens the URL exactly once.
pub fn open_external_open_button_opens_the_url() {
    let h = MacHarness::new();
    h.seed_fake_session();
    open_external_sheet(&h);
    let p = sheet_widget_point(&h, &WidgetId::ModalDestructiveButton);
    side_effects::take_for_test();
    let sheet = h.sheet(0).expect("sheet");
    for kind in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
        sheet.sendEvent(&events::mouse(kind, sheet.windowNumber(), p, F::empty(), 1));
    }
    h.pump_until("sheet ended", |h| {
        h.render();
        h.with_app(|a| a.modal_stack().is_empty()) && h.main.window.attachedSheet().is_none()
    });
    let opened: Vec<_> = side_effects::take_for_test()
        .into_iter()
        .filter(|e| matches!(e, SideEffect::OpenUrl(_)))
        .collect();
    assert_eq!(opened, [SideEffect::OpenUrl("https://a.example/x".into())]);
}
