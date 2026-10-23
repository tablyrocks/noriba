//! Issue #3 Task 8: `flagsChanged:` reports a Command press (not only its
//! release) so holding Command over a link updates the hover without a move.

use objc2_app_kit::{NSEventModifierFlags as F, NSEventType};

use noriba_gui::platform::macos::event_loop::PendingInput;
use noriba_gui::platform::macos::test_synth::MacHarness;
use noriba_gui::platform::macos::test_synth::events::{self, kc};
use noriba_gui::window::MOD_CMD;

/// MEV-045: a Command press alone dispatches `ModifiersChanged(MOD_CMD)` and
/// no `KeyUp`; applied, it hovers the link under the still pointer. The
/// release dispatches `ModifiersChanged(0)` plus the existing single `KeyUp`
/// and drops the hover.
pub fn mev045_cmd_press_alone_reports_modifiers_changed() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    fake.lock()
        .unwrap()
        .push_incoming(b"see https://a.example/x");
    h.with_app(|app| app.test_pump_all_sessions());
    h.render();
    let win = h.window_number();
    let on = events::mouse(
        NSEventType::MouseMoved,
        win,
        h.cell_point(6, 0),
        F::empty(),
        0,
    );
    h.main.view.mouseMoved(&on);
    assert_eq!(h.with_app(|app| app.test_link_hover_spans()), None);
    h.take_dispatched();

    h.main
        .view
        .flagsChanged(&events::flags_changed(win, F::Command, kc::COMMAND));
    let pressed = h.take_dispatched();
    assert!(
        pressed.contains(&PendingInput::ModifiersChanged(MOD_CMD)),
        "{pressed:?}"
    );
    assert!(
        !pressed.iter().any(|i| matches!(i, PendingInput::KeyUp(_))),
        "{pressed:?}"
    );
    assert_eq!(
        h.with_app(|app| app.test_link_hover_spans()),
        Some(vec![(0, 4, 22)]),
        "the press hovers the link under the pointer"
    );

    h.main
        .view
        .flagsChanged(&events::flags_changed(win, F::empty(), kc::COMMAND));
    let released = h.take_dispatched();
    assert!(
        released.contains(&PendingInput::ModifiersChanged(0)),
        "{released:?}"
    );
    assert_eq!(
        released
            .iter()
            .filter(|i| matches!(i, PendingInput::KeyUp(_)))
            .count(),
        1
    );
    assert_eq!(h.with_app(|app| app.test_link_hover_spans()), None);
}
