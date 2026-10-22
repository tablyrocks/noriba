//! v0.5.17: the remote reply field through the real `TerminalView`: IME
//! marked text, the commit, Enter while composing and the Command chords of
//! the field.

use objc2::msg_send;
use objc2_app_kit::NSEventModifierFlags as F;
use objc2_foundation::{NSRange, NSRect, NSString};

use noriba_gui::app::KeyRouted;
use noriba_gui::dispatch::{RemoteInputAction, WidgetAction};
use noriba_gui::platform::macos::test_synth::MacHarness;
use noriba_gui::platform::macos::test_synth::events::{self, kc};
use noriba_gui::widget_id::WidgetId;
use noriba_messaging::mirror::InputAction;

fn key_down(h: &MacHarness, flags: F, chars: &str, code: u16) {
    let ev = events::key_down(h.window_number(), flags, chars, chars, code);
    h.main.view.keyDown(&ev);
    h.pump();
}

/// A Command chord through the window's key-equivalent search (the
/// ContainerView asks the router).
fn command(h: &MacHarness, chars: &str, code: u16) -> Vec<KeyRouted> {
    let ev = events::key_down(h.window_number(), F::Command, chars, chars, code);
    h.main.window.performKeyEquivalent(&ev);
    h.pump();
    h.take_key_routed()
}

fn set_marked(h: &MacHarness, s: &str, selected: NSRange) {
    let text = NSString::from_str(s);
    let none = NSRange::new(usize::MAX >> 1, 0);
    // SAFETY: TerminalView implements setMarkedText:selectedRange:replacementRange:.
    unsafe {
        let _: () = msg_send![h.view_object(), setMarkedText: &*text, selectedRange: selected, replacementRange: none];
    }
    h.pump();
}

fn insert_text(h: &MacHarness, s: &str) {
    let text = NSString::from_str(s);
    let none = NSRange::new(usize::MAX >> 1, 0);
    // SAFETY: TerminalView implements insertText:replacementRange:.
    let _: () = unsafe { msg_send![h.view_object(), insertText: &*text, replacementRange: none] };
    h.pump();
}

fn has_marked(h: &MacHarness) -> bool {
    // SAFETY: TerminalView implements hasMarkedText.
    unsafe { msg_send![h.view_object(), hasMarkedText] }
}

/// `(text, preedit)` of the reply field.
fn field(h: &MacHarness) -> (String, Option<String>) {
    h.with_app(|app| {
        let f = &app.state().remote_input.as_ref().expect("panel open").field;
        (f.text.clone(), f.ime.as_ref().map(|i| i.text.clone()))
    })
}

fn sent(h: &MacHarness) -> Vec<InputAction> {
    h.with_app(|app| {
        app.test_remote_input_sends()
            .into_iter()
            .map(|s| s.3)
            .collect()
    })
}

/// MEV-043: setMarkedText: shows the preedit in the reply field (reported by
/// hasMarkedText, candidate rect at the field's caret), insertText: commits it
/// there, a Return while marked goes to the IME only, and the next Return
/// sends once; ⌘A reaches the field through performKeyEquivalent:.
pub fn mev043_remote_input_field_takes_marked_text() {
    let h = MacHarness::new();
    let (_local, fake) = h.seed_fake_session();
    h.with_app(|app| {
        let pid = app.state().active_project.expect("seeded project");
        let rid = app.test_seed_remote_terminal(pid, 80, 24, b"$ ");
        app.test_record_remote_input_sends(true);
        app.dispatch(WidgetAction::RemoteInput(RemoteInputAction::Toggle(rid)));
        assert_eq!(app.focused_widget(), WidgetId::RemoteInputField);
    });
    // A frame lays the field out.
    h.render();

    set_marked(&h, "ぷっしゅ", NSRange::new(4, 0));
    assert!(has_marked(&h), "the field's preedit is reported to the IME");
    assert_eq!(field(&h), (String::new(), Some("ぷっしゅ".into())));
    assert!(
        h.with_app(|a| a.composition().is_none()),
        "no terminal preedit"
    );

    // The candidate window anchors at the field's caret, in the window.
    // SAFETY: TerminalView implements firstRectForCharacterRange:actualRange:.
    let rect: NSRect = unsafe {
        msg_send![h.view_object(), firstRectForCharacterRange: NSRange::new(0, 0), actualRange: std::ptr::null_mut::<NSRange>()]
    };
    let caret = h
        .with_app(|a| a.focused_text_field_rect_px())
        .expect("field caret");
    let at = h
        .main
        .window
        .convertPointToScreen(h.px_to_window_point(caret.x.round() as i32, 0));
    assert!(
        (rect.origin.x - at.x).abs() < 1.0,
        "anchor x {} is the field caret's ({})",
        rect.origin.x,
        at.x
    );
    let win = h.main.window.frame();
    assert!(
        rect.origin.y >= win.origin.y
            && rect.origin.y + rect.size.height <= win.origin.y + win.size.height,
        "anchor {rect:?} lies inside the window {win:?}"
    );

    // Return while marked is the IME's: the router is not asked and
    // nothing is sent (the harness bypasses the input method, so the
    // preedit stays until insertText:).
    h.take_key_routed();
    key_down(&h, F::empty(), "\r", kc::RETURN);
    assert!(h.take_key_routed().is_empty(), "the router never saw it");
    assert!(sent(&h).is_empty());

    insert_text(&h, "プッシュ");
    assert_eq!(field(&h), ("プッシュ".into(), None));
    assert!(!has_marked(&h), "the commit ended the preedit");
    assert!(sent(&h).is_empty(), "a commit sends nothing");

    // The next Return sends the field once (the router consumed it, so
    // interpretKeyEvents: adds no second copy).
    key_down(&h, F::empty(), "\r", kc::RETURN);
    assert_eq!(h.take_key_routed(), vec![KeyRouted::Consumed]);
    assert_eq!(sent(&h), vec![InputAction::Text("プッシュ".into())]);
    assert_eq!(field(&h), (String::new(), None));

    // ⌘A selects the field's text: the typed "z" replaces it.
    insert_text(&h, "ab");
    assert_eq!(command(&h, "a", kc::A), vec![KeyRouted::Consumed]);
    insert_text(&h, "z");
    assert_eq!(field(&h).0, "z");

    assert!(fake.lock().unwrap().outgoing().is_empty());
}
