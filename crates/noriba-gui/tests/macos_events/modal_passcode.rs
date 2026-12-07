//! #354: the project modal's passcode sheet limits text input to Roman input sources.

use objc2::rc::Retained;
use objc2_app_kit::{NSAllRomanInputSourcesLocaleIdentifier, NSEventModifierFlags as F, NSView};

use noriba_gui::platform::macos::test_synth::{
    MacHarness,
    events::{self, kc},
};

/// The top sheet's content view (`ModalView`).
fn sheet_view(h: &MacHarness) -> Retained<NSView> {
    h.sheet(0).expect("sheet").contentView().expect("ModalView")
}

pub fn mev047_the_passcode_sheet_allows_only_roman_input_sources() {
    let h = MacHarness::new();
    h.seed_fake_session();
    let ev = events::key_down(h.window_number(), F::Command, "n", "n", kc::N);
    assert!(h.main.window.performKeyEquivalent(&ev), "Cmd+N consumed");
    h.wait_for_sheets(1);

    h.with_app(|app| app.window().set_ime_allowed(false));
    let context = sheet_view(&h).inputContext().expect("input context");
    let locales = context
        .allowedInputSourceLocales()
        .expect("the sheet is limited to a set of input sources");
    assert_eq!(locales.len(), 1, "exactly one allowed locale");
    // SAFETY: reading an AppKit string constant.
    let roman = unsafe { NSAllRomanInputSourcesLocaleIdentifier };
    assert!(locales.objectAtIndex(0).isEqualToString(roman));

    h.with_app(|app| app.window().set_ime_allowed(true));
    assert!(
        context.allowedInputSourceLocales().is_none(),
        "allowing the IME lifts the limit"
    );
}
