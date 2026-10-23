//! v0.4.20: modal sheets through the real main window and run loop.

use objc2::msg_send;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSEvent, NSEventModifierFlags as F, NSEventType, NSScreen, NSTrackingAreaOptions, NSView,
    NSWindow,
};
use objc2_foundation::{NSPoint, NSRange, NSRect, NSString};

use noriba_config::settings::ClipboardSettings;
use noriba_gui::platform::macos::os_state;

use noriba_gui::platform::macos::event_loop::PendingInput;
use noriba_gui::platform::macos::test_synth::{
    MacHarness,
    events::{self, kc},
};
use noriba_gui::state::modal::{Modal, ModalForm, ModalPresentation};
use noriba_gui::widget_id::WidgetId;

fn open_new_project(h: &MacHarness) {
    let ev = events::key_down(h.window_number(), F::Command, "n", "n", kc::N);
    assert!(h.main.window.performKeyEquivalent(&ev), "Cmd+N consumed");
    h.wait_for_sheets(1);
}

/// Frames presented by the sheet at `index` (0 when it does not exist).
fn sheet_frames(h: &MacHarness, index: usize) -> u64 {
    h.with_app(|app| app.window().test_modal_present_count(index))
        .unwrap_or(0)
}

/// Ruling R4: no harness window (main or sheet) overlaps a real screen.
fn assert_off_screen(h: &MacHarness, window: &NSWindow, what: &str) {
    let frame = window.frame();
    for screen in NSScreen::screens(h.mtm).iter() {
        let s = screen.frame();
        let overlaps = frame.origin.x < s.origin.x + s.size.width
            && s.origin.x < frame.origin.x + frame.size.width
            && frame.origin.y < s.origin.y + s.size.height
            && s.origin.y < frame.origin.y + frame.size.height;
        assert!(!overlaps, "{what} {frame:?} overlaps screen {s:?}");
    }
}

pub fn mev017_cmd_n_attaches_a_sheet_and_the_main_tree_has_no_modal() {
    let h = MacHarness::new();
    h.seed_fake_session();
    open_new_project(&h);
    let sheet = h.sheet(0).expect("sheet");
    assert!(
        sheet
            .sheetParent()
            .is_some_and(|p| std::ptr::eq(&*p, &*h.main.window)),
        "the sheet is attached to the main window"
    );
    assert!(
        sheet.canBecomeKeyWindow(),
        "titled sheet can take key input (spec §3.3)"
    );
    assert_off_screen(&h, &h.main.window, "the main window");
    assert_off_screen(&h, &sheet, "the sheet");
    h.with_app(|app| {
        assert!(app.modal_is_native());
        assert_eq!(
            app.state().modal_presentation,
            ModalPresentation::NativeWindow
        );
    });
    h.render();
    assert!(
        h.with_app(|app| app.test_widget_rect_px(&WidgetId::ModalFrame))
            .is_none(),
        "the main window lays out no modal"
    );
}

pub fn mev017_popping_the_modal_detaches_the_sheet() {
    let h = MacHarness::new();
    open_new_project(&h);
    h.with_app(|app| app.close_top_modal_cancel());
    h.pump_until("modal popped and sheet detached", |h| {
        h.render();
        h.with_app(|app| app.modal_stack().is_empty()) && h.main.window.attachedSheet().is_none()
    });
    assert!(h.sheet(0).is_none(), "no live sheet is left");
    assert_off_screen(&h, &h.main.window, "the main window after endSheet:");
}

pub fn mev017_the_sheet_paints_and_feeds_the_hit_map() {
    let h = MacHarness::new();
    open_new_project(&h);
    h.pump_until("first sheet frame", |h| {
        h.with_app(|app| {
            app.test_modal_widget_center_px(&WidgetId::ModalFrame)
                .is_some()
        })
    });
    assert!(sheet_frames(&h, 0) > 0, "the sheet's own backend presented");
}

pub fn modal011_a_failed_sheet_falls_back_to_inline() {
    let h = MacHarness::new();
    h.with_app(|app| app.window().test_fail_next_modal_surface());
    let ev = events::key_down(h.window_number(), F::Command, "n", "n", kc::N);
    assert!(h.main.window.performKeyEquivalent(&ev));
    h.pump_until("fallback applied", |h| {
        h.with_app(|app| !app.modal_is_native())
    });
    assert!(h.main.window.attachedSheet().is_none());
    h.with_app(|app| {
        assert_eq!(app.modal_stack().len(), 1, "the modal itself stays open");
        assert_eq!(app.state().modal_presentation, ModalPresentation::Inline);
    });
    h.render();
    assert!(
        h.with_app(|app| app.test_widget_rect_px(&WidgetId::ModalFrame))
            .is_some(),
        "the fallback modal is drawn inline in the main window"
    );
}

pub fn modal010_a_stacked_modal_is_a_sheet_on_the_sheet_below() {
    let h = MacHarness::new();
    open_new_project(&h);
    h.with_app(|app| app.push_modal(Modal::new_project()));
    h.wait_for_sheets(2);
    let (lower, upper) = (h.sheet(0).expect("lower"), h.sheet(1).expect("upper"));
    assert!(
        upper
            .sheetParent()
            .is_some_and(|p| std::ptr::eq(&*p, &*lower)),
        "the upper sheet is attached to the lower one (spec §3.4)"
    );
    assert_off_screen(&h, &h.main.window, "the main window");
    assert_off_screen(&h, &lower, "the lower sheet");
    assert_off_screen(&h, &upper, "the upper sheet");
    h.with_app(|app| {
        app.pop_modal();
    });
    h.pump_until("upper sheet ended, lower kept", |h| {
        h.sheet(1).is_none() && h.sheet(0).is_some()
    });
    assert!(lower.attachedSheet().is_none(), "the upper sheet was ended");
    assert_off_screen(&h, &h.main.window, "the main window after endSheet:");
    assert_off_screen(&h, &lower, "the lower sheet after endSheet:");
}

pub fn modal013_dropping_the_app_ends_the_sheet() {
    let h = MacHarness::new();
    open_new_project(&h);
    let sheet = h.sheet(0).expect("sheet");
    let mut host = h.main.view.test_take_host().expect("a booted host");
    host.app.test_shutdown_saves();
    drop(host);
    assert!(sheet.sheetParent().is_none(), "App drop ended the sheet");
    assert!(!sheet.isVisible(), "the ended sheet is ordered out");
    assert!(h.main.window.attachedSheet().is_none());
}

/// Ruling R6: sheet frames are skipped while the main window is hidden
/// (`render_modal_surface`), so the sheet must be repainted once the main
/// window is shown again: minimized -> restored, then occluded -> visible.
pub fn modal_sheets_repaint_when_the_main_window_is_restored() {
    let h = MacHarness::new();
    open_new_project(&h);
    h.pump_until("first sheet frame, no modal animation", |h| {
        h.render();
        sheet_frames(h, 0) > 0 && !h.with_app(|app| app.is_modal_animating())
    });
    for (hide, show) in [
        (
            PendingInput::Minimized(true),
            PendingInput::Minimized(false),
        ),
        (PendingInput::Occluded(true), PendingInput::Occluded(false)),
    ] {
        h.main.view.test_dispatch(hide);
        h.pump();
        let hidden = sheet_frames(&h, 0);
        h.with_app(|app| app.window().invalidate_modal_surfaces());
        h.pump();
        h.pump();
        assert_eq!(
            sheet_frames(&h, 0),
            hidden,
            "no sheet frame while the main window is hidden"
        );
        h.main.view.test_dispatch(show);
        h.pump_until("a sheet frame once the main window is shown", |h| {
            sheet_frames(h, 0) > hidden
        });
    }
}

// ---- v0.4.20 Task 5: input through `ModalView` ----

/// The top sheet's content view (`ModalView`).
fn sheet_view(h: &MacHarness) -> Retained<NSView> {
    h.sheet(0).expect("sheet").contentView().expect("ModalView")
}

/// `keyDown:` straight on the sheet's view (the path AppKit takes for a
/// non-Command key in the key sheet).
fn sheet_key(h: &MacHarness, flags: F, chars: &str, ignoring: &str, code: u16) {
    let sheet = h.sheet(0).expect("sheet");
    let ev = events::key_down(sheet.windowNumber(), flags, chars, ignoring, code);
    sheet_view(h).keyDown(&ev);
}

fn sheet_insert(h: &MacHarness, s: &str) {
    let text = NSString::from_str(s);
    let none = NSRange::new(usize::MAX >> 1, 0);
    let view = sheet_view(h);
    // SAFETY: ModalView implements insertText:replacementRange:.
    let _: () = unsafe { msg_send![&*view, insertText: &*text, replacementRange: none] };
}

fn sheet_set_marked(h: &MacHarness, s: &str, selected: NSRange) {
    let text = NSString::from_str(s);
    let none = NSRange::new(usize::MAX >> 1, 0);
    let view = sheet_view(h);
    // SAFETY: ModalView implements setMarkedText:selectedRange:replacementRange:.
    let _: () = unsafe {
        msg_send![&*view, setMarkedText: &*text, selectedRange: selected, replacementRange: none]
    };
}

/// The top modal's text field contents ("" when it has none).
fn field_text(h: &MacHarness) -> String {
    h.with_app(|app| {
        app.modal_stack()
            .last()
            .and_then(|m| m.text_field())
            .map(|t| t.text.clone())
            .unwrap_or_default()
    })
}

fn outgoing(fake: &std::sync::Mutex<noriba_pty::FakePty>) -> Vec<u8> {
    fake.lock().unwrap().outgoing().to_vec()
}

/// Pump until the top sheet has painted `id` into the modal hit map; its
/// centre, in the sheet view's window coordinates (bottom-left origin).
fn sheet_widget_point(h: &MacHarness, id: &WidgetId) -> NSPoint {
    h.pump_until("the sheet painted the widget", |h| {
        h.with_app(|app| app.test_modal_widget_center_px(id).is_some())
    });
    let (x, y) = h
        .with_app(|app| app.test_modal_widget_center_px(id))
        .expect("painted");
    let scale = h.sheet(0).expect("sheet").backingScaleFactor();
    sheet_view(h).convertPoint_toView(
        NSPoint::new(f64::from(x) / scale, f64::from(y) / scale),
        None,
    )
}

pub fn mev018_typing_in_the_sheet_fills_the_field_and_reaches_no_shell() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    open_new_project(&h);
    sheet_insert(&h, "日本語");
    sheet_key(&h, F::empty(), "a", "a", kc::A);
    h.pump();
    assert_eq!(field_text(&h), "日本語a");
    assert!(outgoing(&fake).is_empty(), "nothing reached the shell");
}

/// Spec §3.2: between the declaration and the sheet, keys still arrive at
/// the main view and the router's focus trap hands them to the modal.
pub fn typing_before_the_sheet_attaches_fills_the_text_field() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    let ev = events::key_down(h.window_number(), F::Command, "n", "n", kc::N);
    assert!(h.main.window.performKeyEquivalent(&ev));
    assert!(h.sheet(0).is_none(), "precondition: no pump, no sheet yet");
    let text = NSString::from_str("x");
    let none = NSRange::new(usize::MAX >> 1, 0);
    // SAFETY: TerminalView implements insertText:replacementRange:.
    let _: () = unsafe { msg_send![h.view_object(), insertText: &*text, replacementRange: none] };
    h.wait_for_sheets(1);
    assert_eq!(field_text(&h), "x");
    assert!(outgoing(&fake).is_empty(), "nothing reached the shell");
}

/// Spec §3.2 / §7: a composition started in the main view before the
/// sheet existed is dropped (not committed) once the sheet's view becomes
/// first responder.
pub fn a_pre_sheet_composition_is_dropped_when_the_sheet_takes_the_keys() {
    let h = MacHarness::new();
    let ev = events::key_down(h.window_number(), F::Command, "n", "n", kc::N);
    assert!(h.main.window.performKeyEquivalent(&ev));
    let marked = NSString::from_str("か");
    let none = NSRange::new(usize::MAX >> 1, 0);
    // SAFETY: TerminalView implements setMarkedText:selectedRange:replacementRange:.
    let _: () = unsafe {
        msg_send![h.view_object(), setMarkedText: &*marked, selectedRange: NSRange::new(1, 0), replacementRange: none]
    };
    assert_eq!(
        h.with_app(|a| a.ime_marked_utf16_len()),
        Some(1),
        "precondition: the main view composes into the modal's field"
    );
    h.wait_for_sheets(1);
    h.pump();
    assert!(h.with_app(|a| a.ime_marked_utf16_len()).is_none());
    assert_eq!(field_text(&h), "", "the preedit was dropped, not committed");
}

pub fn mev018_escape_in_the_sheet_closes_it() {
    let h = MacHarness::new();
    open_new_project(&h);
    sheet_key(&h, F::empty(), "\u{1b}", "\u{1b}", kc::ESCAPE);
    h.pump_until("closed", |h| {
        h.render();
        h.main.window.attachedSheet().is_none()
    });
    assert!(h.with_app(|app| app.modal_stack().is_empty()));
}

pub fn double_escape_closes_one_modal_and_sends_nothing() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    open_new_project(&h);
    sheet_key(&h, F::empty(), "\u{1b}", "\u{1b}", kc::ESCAPE);
    sheet_key(&h, F::empty(), "\u{1b}", "\u{1b}", kc::ESCAPE);
    h.pump_until("closed", |h| {
        h.render();
        h.with_app(|app| app.modal_stack().is_empty()) && h.main.window.attachedSheet().is_none()
    });
    h.pump();
    assert!(outgoing(&fake).is_empty(), "no ESC reached the shell");
}

pub fn mev019_clicking_create_in_the_sheet_creates_the_project() {
    let h = MacHarness::new();
    open_new_project(&h);
    sheet_insert(&h, "sheet-proj");
    let p = sheet_widget_point(&h, &WidgetId::ModalPrimaryButton);
    let sheet = h.sheet(0).expect("sheet");
    for kind in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
        sheet.sendEvent(&events::mouse(kind, sheet.windowNumber(), p, F::empty(), 1));
    }
    h.pump_until("project created", |h| {
        h.render();
        h.with_app(|a| a.state().projects.iter().any(|p| p.name == "sheet-proj"))
    });
}

pub fn mev020_ime_preedit_commit_and_candidate_rect_in_the_sheet() {
    let h = MacHarness::new();
    open_new_project(&h);
    // The field's caret rect comes from the sheet's first frame.
    sheet_widget_point(&h, &WidgetId::ModalTextField);
    sheet_set_marked(&h, "にほん", NSRange::new(3, 0));
    h.pump();
    let view = sheet_view(&h);
    // SAFETY: ModalView implements the NSTextInputClient queries.
    let has: bool = unsafe { msg_send![&*view, hasMarkedText] };
    assert!(has, "the sheet's view reports the preedit");
    let marked: NSRange = unsafe { msg_send![&*view, markedRange] };
    assert_eq!((marked.location, marked.length), (0, 3));
    let rect: NSRect = unsafe {
        msg_send![&*view, firstRectForCharacterRange: NSRange::new(0, 0), actualRange: std::ptr::null_mut::<NSRange>()]
    };
    let sheet_frame = h.sheet(0).expect("sheet").frame();
    assert!(
        rect.origin.x >= sheet_frame.origin.x
            && rect.origin.x + rect.size.width <= sheet_frame.origin.x + sheet_frame.size.width
            && rect.origin.y >= sheet_frame.origin.y
            && rect.origin.y + rect.size.height <= sheet_frame.origin.y + sheet_frame.size.height,
        "candidate anchor {rect:?} lies inside the sheet {sheet_frame:?}"
    );
    sheet_insert(&h, "日本");
    h.pump();
    assert_eq!(field_text(&h), "日本");
    assert!(h.with_app(|a| a.ime_marked_utf16_len()).is_none());
    let has: bool = unsafe { msg_send![&*view, hasMarkedText] };
    assert!(!has, "the commit ended the preedit");
}

/// Pump until the top sheet has painted and stopped repainting on its own
/// (no modal animation, no frame across three quiet turns).
fn settle_sheet(h: &MacHarness) {
    h.pump_until("first sheet frame, no modal animation", |h| {
        sheet_frames(h, 0) > 0 && !h.with_app(|app| app.is_modal_animating())
    });
    let mut quiet = 0;
    let mut last = sheet_frames(h, 0);
    h.pump_until("the sheet stopped repainting", |h| {
        let now = sheet_frames(h, 0);
        quiet = if now == last { quiet + 1 } else { 0 };
        last = now;
        quiet >= 3
    });
}

/// Issue #2: while composing no key reaches the router (`key_down_for`
/// skips it with marked text) and the blink is parked under a modal, so
/// every IME callback must repaint the sheet itself.
pub fn ime_callbacks_repaint_the_sheet() {
    let h = MacHarness::new();
    open_new_project(&h);
    settle_sheet(&h);
    let step = |what: &str, f: &dyn Fn(&MacHarness)| {
        let before = sheet_frames(&h, 0);
        f(&h);
        h.pump_until(what, |h| sheet_frames(h, 0) > before);
    };
    step("a sheet frame for the first preedit", &|h| {
        sheet_set_marked(h, "て", NSRange::new(1, 0))
    });
    step("a sheet frame for the updated preedit", &|h| {
        sheet_set_marked(h, "てす", NSRange::new(2, 0))
    });
    step("a sheet frame for the commit", &|h| sheet_insert(h, "てす"));
    assert_eq!(field_text(&h), "てす");
    step("a sheet frame for the next preedit", &|h| {
        sheet_set_marked(h, "と", NSRange::new(1, 0))
    });
    step("a sheet frame for the cancel", &|h| {
        sheet_set_marked(h, "", NSRange::new(0, 0))
    });
    assert!(h.with_app(|a| a.ime_marked_utf16_len()).is_none());
    assert_eq!(field_text(&h), "てす");
    step("a sheet frame for the preedit before unmarkText", &|h| {
        sheet_set_marked(h, "と", NSRange::new(1, 0))
    });
    step("a sheet frame for the unmarkText commit", &|h| {
        let view = sheet_view(h);
        // SAFETY: ModalView implements unmarkText.
        let _: () = unsafe { msg_send![&*view, unmarkText] };
    });
    assert!(h.with_app(|a| a.ime_marked_utf16_len()).is_none());
    assert_eq!(field_text(&h), "てすと");
}

/// With marked text the first Escape belongs to the IME (`key_down_for`
/// skips the router), the second closes the modal.
pub fn escape_with_marked_text_ends_composition_then_closes() {
    let h = MacHarness::new();
    open_new_project(&h);
    sheet_set_marked(&h, "か", NSRange::new(1, 0));
    h.pump();
    sheet_key(&h, F::empty(), "\u{1b}", "\u{1b}", kc::ESCAPE);
    h.pump();
    assert_eq!(
        h.with_app(|a| a.modal_stack().len()),
        1,
        "the first Escape belongs to the IME"
    );
    // The IME answers Escape by removing the marked text.
    sheet_set_marked(&h, "", NSRange::new(0, 0));
    h.pump();
    assert!(h.with_app(|a| a.ime_marked_utf16_len()).is_none());
    sheet_key(&h, F::empty(), "\u{1b}", "\u{1b}", kc::ESCAPE);
    h.pump_until("closed", |h| {
        h.render();
        h.with_app(|a| a.modal_stack().is_empty())
    });
}

pub fn mev021_cmd_v_pastes_into_the_sheet_field() {
    let h = MacHarness::new();
    h.with_app(|a| assert!(a.window().write_clipboard_text("pasted")));
    open_new_project(&h);
    let sheet = h.sheet(0).expect("sheet");
    let ev = events::key_down(sheet.windowNumber(), F::Command, "v", "v", kc::V);
    assert!(
        sheet.performKeyEquivalent(&ev),
        "the sheet's view routed Cmd+V"
    );
    h.pump();
    assert_eq!(field_text(&h), "pasted");
}

/// Spec §4.1 / spike Q5: one router decision per chord even when AppKit
/// also offers the chord to the main window.
pub fn mev021_an_unbound_chord_reaches_the_router_once() {
    let h = MacHarness::new();
    open_new_project(&h);
    h.take_key_routed();
    let sheet = h.sheet(0).expect("sheet");
    let ev = events::key_down(sheet.windowNumber(), F::Command, "j", "j", kc::J);
    if !sheet.performKeyEquivalent(&ev) {
        let _ = h.main.window.performKeyEquivalent(&ev);
    }
    assert_eq!(
        h.take_key_routed().len(),
        1,
        "one router decision for one chord"
    );
}

pub fn mev022_terminal_settings_wheel_and_right_click_in_the_sheet() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    h.with_app(|app| {
        app.set_clipboard_settings(ClipboardSettings {
            copy_on_select: false,
            right_click_paste: true,
        });
        assert!(app.window().write_clipboard_text("must-not-paste"));
    });
    let ev = events::key_down(h.window_number(), F::Command, ",", ",", kc::COMMA);
    assert!(h.main.window.performKeyEquivalent(&ev));
    h.wait_for_sheets(1);
    let p = sheet_widget_point(&h, &WidgetId::TerminalSettingsColorSchemeList);
    let before = scheme_scroll_top(&h);
    let sheet = h.sheet(0).expect("sheet");
    // Downwards, several rows: a precise delta under one row is carried.
    sheet.sendEvent(&events::scroll(-400, p, h.primary_screen_height()));
    for kind in [NSEventType::RightMouseDown, NSEventType::RightMouseUp] {
        sheet.sendEvent(&events::mouse(kind, sheet.windowNumber(), p, F::empty(), 1));
    }
    h.pump();
    assert!(
        scheme_scroll_top(&h) > before,
        "the wheel scrolled the list under the pointer"
    );
    assert_eq!(
        h.with_app(|a| a.modal_stack().len()),
        1,
        "a right click neither closes the modal"
    );
    assert!(outgoing(&fake).is_empty(), "nor pastes into the shell");
}

/// The color-scheme list's scroll position of the open Terminal Settings.
fn scheme_scroll_top(h: &MacHarness) -> usize {
    h.with_app(|app| match &app.modal_stack().last().expect("modal").form {
        ModalForm::TerminalSettings(state) => state.scheme_list_scroll_top,
        _ => panic!("Terminal Settings expected"),
    })
}

fn open_terminal_settings(h: &MacHarness) {
    let ev = events::key_down(h.window_number(), F::Command, ",", ",", kc::COMMA);
    assert!(h.main.window.performKeyEquivalent(&ev), "Cmd+, consumed");
    h.wait_for_sheets(1);
}

/// The font list's scroll position of the open Terminal Settings.
fn font_scroll_top(h: &MacHarness) -> usize {
    h.with_app(|app| match &app.modal_stack().last().expect("modal").form {
        ModalForm::TerminalSettings(state) => state.font_list_scroll_top,
        _ => panic!("Terminal Settings expected"),
    })
}

/// `mouseDown:` / `mouseDragged:` / `mouseUp:` through the sheet's
/// `sendEvent:`: dragging the font-list scrollbar thumb scrolls the list.
pub fn mev019_dragging_the_font_scrollbar_in_the_sheet_scrolls_the_list() {
    let h = MacHarness::new();
    open_terminal_settings(&h);
    let p = sheet_widget_point(&h, &WidgetId::TerminalSettingsFontScrollbar);
    let top = font_scroll_top(&h);
    let sheet = h.sheet(0).expect("sheet");
    let win = sheet.windowNumber();
    os_state::update_overrides_for_test(|o| o.pressed_mouse_buttons = Some(0b1));
    sheet.sendEvent(&events::mouse(
        NSEventType::LeftMouseDown,
        win,
        p,
        F::empty(),
        1,
    ));
    h.pump();
    assert!(
        h.with_app(|app| app.is_font_scrollbar_dragging()),
        "the press grabbed the thumb"
    );
    // Window coordinates have a bottom-left origin: 60 points lower.
    let below = NSPoint::new(p.x, p.y - 60.0);
    sheet.sendEvent(&events::mouse(
        NSEventType::LeftMouseDragged,
        win,
        below,
        F::empty(),
        1,
    ));
    h.pump();
    assert!(
        font_scroll_top(&h) > top,
        "dragging the thumb down scrolled the font list"
    );
    os_state::update_overrides_for_test(|o| o.pressed_mouse_buttons = Some(0));
    sheet.sendEvent(&events::mouse(
        NSEventType::LeftMouseUp,
        win,
        below,
        F::empty(),
        1,
    ));
    h.pump();
    assert!(
        !h.with_app(|app| app.is_font_scrollbar_dragging()),
        "the release ended the drag"
    );
}

/// `mouseMoved:` over a sheet button hovers it; `mouseExited:` clears it.
pub fn mev019_hover_in_the_sheet_follows_moves_and_exits() {
    let h = MacHarness::new();
    open_new_project(&h);
    let p = sheet_widget_point(&h, &WidgetId::ModalPrimaryButton);
    let sheet = h.sheet(0).expect("sheet");
    let view = sheet_view(&h);
    let on = events::mouse(
        NSEventType::MouseMoved,
        sheet.windowNumber(),
        p,
        F::empty(),
        0,
    );
    view.mouseMoved(&on);
    h.pump();
    assert_eq!(
        h.with_app(|app| app.hover_widget()),
        Some(WidgetId::ModalPrimaryButton),
        "the pointer hovers the sheet's primary button"
    );
    // SAFETY: a null user-data pointer is allowed; the view never reads it.
    let exit = unsafe {
        NSEvent::enterExitEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_trackingNumber_userData(
            NSEventType::MouseExited,
            NSPoint::new(1.0, 1.0),
            F::empty(),
            0.0,
            sheet.windowNumber(),
            None,
            0,
            0,
            std::ptr::null_mut(),
        )
    }
    .expect("enterExitEvent");
    view.mouseExited(&exit);
    h.pump();
    assert_eq!(
        h.with_app(|app| app.hover_widget()),
        None,
        "the exit cleared the hover"
    );
}

/// The sheet's view owns a hover tracking area (moves + enter / exit over
/// its visible rect), so AppKit delivers `mouseMoved:` / `mouseExited:`.
pub fn mev019_the_sheet_view_has_a_hover_tracking_area() {
    let h = MacHarness::new();
    open_new_project(&h);
    let view = sheet_view(&h);
    let wants = NSTrackingAreaOptions::MouseMoved
        | NSTrackingAreaOptions::MouseEnteredAndExited
        | NSTrackingAreaOptions::InVisibleRect;
    let hover = view.trackingAreas().iter().any(|a| {
        a.options().contains(wants)
            && a.owner().is_some_and(|o| {
                std::ptr::eq(
                    &*o as *const _ as *const (),
                    &*view as *const _ as *const (),
                )
            })
    });
    assert!(
        hover,
        "a tracking area with {wants:?} owned by the sheet's view"
    );
}

// ---- v0.4.20 Task 6: focus and backing scale with a sheet ----

/// Post an `NSWindow` notification for `window` (reaches its delegate).
fn post(window: &NSWindow, name: &objc2_foundation::NSNotificationName) {
    let object: &objc2::runtime::AnyObject = window;
    // SAFETY: a valid notification name, and the window as its object
    // (what AppKit itself posts).
    unsafe {
        objc2_foundation::NSNotificationCenter::defaultCenter()
            .postNotificationName_object(name, Some(object))
    };
}

fn focused(h: &MacHarness) -> bool {
    h.with_app(|app| app.state().window_state.focused)
}

pub fn mev023_focus_survives_the_sheet_taking_key() {
    let h = MacHarness::new();
    h.with_app(|app| app.set_window_focus(true));
    open_new_project(&h);
    h.notify_window(unsafe { objc2_app_kit::NSWindowDidResignKeyNotification });
    h.pump();
    assert!(focused(&h), "main resigning to its sheet keeps focus");
    let sheet = h.sheet(0).expect("sheet");
    post(&sheet, unsafe {
        objc2_app_kit::NSWindowDidResignKeyNotification
    });
    // Tests never have a key window, so the deferred check finds "not ours".
    h.pump_until("focus lost after the sheet resigned", |h| !focused(h));
    post(&sheet, unsafe {
        objc2_app_kit::NSWindowDidBecomeKeyNotification
    });
    h.pump();
    assert!(focused(&h), "the sheet becoming key is focus");
}

pub fn mev023_a_sheet_resigning_to_our_own_window_keeps_focus() {
    let h = MacHarness::new();
    h.with_app(|app| app.set_window_focus(true));
    open_new_project(&h);
    // The key window found on the deferred turn is ours (main or sheet).
    os_state::update_overrides_for_test(|o| o.key_window = Some(true));
    let sheet = h.sheet(0).expect("sheet");
    h.take_dispatched();
    post(&sheet, unsafe {
        objc2_app_kit::NSWindowDidResignKeyNotification
    });
    h.pump();
    h.pump();
    assert!(focused(&h), "key stayed inside noriba");
    assert!(
        !h.take_dispatched()
            .iter()
            .any(|i| matches!(i, PendingInput::Focus(_))),
        "no focus report at all"
    );
}

pub fn mev024_a_backing_change_updates_the_sheet_scale() {
    let h = MacHarness::new();
    open_new_project(&h);
    let sheet = h.sheet(0).expect("sheet");
    let real = sheet.backingScaleFactor();
    let stale = real + 1.0;
    // Make the stored scale and the layer stale, as after a move to a
    // screen with another backing scale.
    h.with_app(|app| app.window().test_set_modal_surface_scale(0, stale as f32));
    let view = sheet_view(&h);
    let layer = view.layer().expect("layer");
    layer.setContentsScale(stale);
    assert_eq!(
        h.with_app(|app| app.input_scale()),
        stale as f32,
        "precondition"
    );
    h.pump_until("the sheet painted once", |h| sheet_frames(h, 0) > 0);
    let frames = sheet_frames(&h, 0);
    h.take_dispatched();
    // SAFETY: NSView implements viewDidChangeBackingProperties.
    let _: () = unsafe { msg_send![&*view, viewDidChangeBackingProperties] };
    h.pump();
    assert_eq!(h.with_app(|app| app.input_scale()), real as f32);
    assert_eq!(layer.contentsScale(), real, "layer follows the backing");
    assert!(
        h.take_dispatched()
            .contains(&PendingInput::ModalSurfacesChanged),
        "App is told"
    );
    h.pump_until("the sheet repainted", |h| sheet_frames(h, 0) > frames);
}

pub fn mev023_main_resigning_while_a_sheet_is_only_declared_keeps_focus() {
    let h = MacHarness::new();
    h.with_app(|app| app.set_window_focus(true));
    let ev = events::key_down(h.window_number(), F::Command, "n", "n", kc::N);
    assert!(h.main.window.performKeyEquivalent(&ev), "Cmd+N consumed");
    // No pump: the sheet is declared but its apply has not run yet.
    assert!(h.sheet(0).is_none(), "not attached yet");
    assert!(h.with_app(|app| app.modal_is_native()), "declared native");
    h.notify_window(unsafe { objc2_app_kit::NSWindowDidResignKeyNotification });
    assert!(focused(&h), "a declared sheet keeps focus");
    h.wait_for_sheets(1);
}

pub fn mev023_the_attached_sheet_read_goes_through_os_state() {
    let h = MacHarness::new();
    h.with_app(|app| app.set_window_focus(true));
    os_state::update_overrides_for_test(|o| o.attached_sheet = Some(true));
    h.notify_window(unsafe { objc2_app_kit::NSWindowDidResignKeyNotification });
    assert!(focused(&h), "an (overridden) attached sheet keeps focus");
    os_state::update_overrides_for_test(|o| o.attached_sheet = Some(false));
    h.notify_window(unsafe { objc2_app_kit::NSWindowDidResignKeyNotification });
    assert!(!focused(&h), "no sheet: resigning key is a focus loss");
}

// ---- v0.4.20 Task 7: close / quit with a sheet, sheet open time ----

use noriba_gui::platform::macos::side_effects::{self, SideEffect};
use objc2_app_kit::NSApplicationTerminateReply;

fn top_modal_kind(h: &MacHarness) -> Option<&'static str> {
    h.with_app(|a| a.modal_stack().last().map(|m| m.form.kind_name()))
}

fn window_should_close(h: &MacHarness) -> bool {
    let window: &NSWindow = &h.main.window;
    // SAFETY: TerminalView implements `windowShouldClose:` with this signature.
    unsafe { msg_send![h.view_object(), windowShouldClose: window] }
}

/// The ✕ (`windowShouldClose:`) with a live terminal opens ExitApp as a
/// sheet on the main window, which AppKit never closes itself.
pub fn mev025_window_should_close_opens_exit_app_as_a_sheet() {
    let h = MacHarness::new();
    h.seed_fake_session();
    assert!(!window_should_close(&h), "AppKit never closes the window");
    h.wait_for_sheets(1);
    assert_eq!(top_modal_kind(&h), Some("ExitApp"));
    let sheet = h.sheet(0).expect("sheet");
    assert!(
        sheet
            .sheetParent()
            .is_some_and(|p| std::ptr::eq(&*p, &*h.main.window)),
        "ExitApp is a sheet on the main window"
    );
    assert!(h.with_app(|a| a.modal_is_native()));
}

/// ⌘Q / Dock Quit while a sheet is up: cancelled, and the re-asked close
/// request adds no second modal (it brings noriba forward instead, so the
/// open sheet can be answered).
pub fn mev025_terminate_while_a_sheet_is_up_is_ignored() {
    let h = MacHarness::new();
    h.seed_fake_session();
    open_new_project(&h);
    side_effects::take_for_test();
    assert_eq!(
        h.app_should_terminate(),
        NSApplicationTerminateReply::TerminateCancel
    );
    h.pump_until("the close request ran", |h| {
        h.take_dispatched().contains(&PendingInput::CloseRequest)
    });
    h.pump();
    assert_eq!(h.with_app(|a| a.modal_stack().len()), 1, "no second modal");
    assert_eq!(top_modal_kind(&h), Some("NewProject"));
    assert!(h.sheet(1).is_none(), "no second sheet");
    let effects = side_effects::take_for_test();
    assert!(
        !effects.contains(&SideEffect::Terminate),
        "no quit: {effects:?}"
    );
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, SideEffect::BringForward { .. })),
        "brought forward to answer the sheet: {effects:?}"
    );
}

/// ExitApp's Enter is Cancel (focus starts on Cancel), so the quit is
/// confirmed by clicking its destructive button through the sheet: the
/// sheet ends and `terminate:` is asked for exactly once.
pub fn exit_app_sheet_confirm_quits_once() {
    let h = MacHarness::new();
    h.seed_fake_session();
    assert!(!window_should_close(&h));
    h.wait_for_sheets(1);
    assert_eq!(top_modal_kind(&h), Some("ExitApp"));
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
    h.pump();
    h.render();
    let effects = side_effects::take_for_test();
    assert_eq!(
        effects
            .iter()
            .filter(|e| matches!(e, SideEffect::Terminate))
            .count(),
        1,
        "{effects:?}"
    );
    assert_eq!(
        h.with_app(|a| a.test_session_count()),
        0,
        "sessions dropped"
    );
    // `post_quit` confirmed the quit: AppKit's own request now passes.
    assert_eq!(
        h.app_should_terminate(),
        NSApplicationTerminateReply::TerminateNow
    );
}

/// Dock Quit while minimized: the close request brings noriba forward
/// (deminiaturize) before ExitApp's sheet is attached (both are in the
/// one ordered side-effect log: `BringForward` before `SheetAttached`),
/// and the sheet paints once the window is restored (ruling R6).
pub fn dock_quit_while_minimized_brings_forward_then_attaches_the_sheet() {
    let h = MacHarness::new();
    h.seed_fake_session();
    os_state::update_overrides_for_test(|o| o.miniaturized = Some(true));
    h.notify_window(unsafe { objc2_app_kit::NSWindowDidMiniaturizeNotification });
    h.pump();
    assert!(
        h.with_app(|a| a.state().window_state.minimized),
        "precondition"
    );
    side_effects::take_for_test();
    assert_eq!(
        h.app_should_terminate(),
        NSApplicationTerminateReply::TerminateCancel
    );
    h.pump_until("ExitApp sheet attached", |h| {
        h.sheet(0).is_some_and(|s| s.sheetParent().is_some())
    });
    assert_eq!(top_modal_kind(&h), Some("ExitApp"));
    let effects = side_effects::take_for_test();
    let forward = effects.iter().position(|e| {
        *e == SideEffect::BringForward {
            deminiaturize: true,
        }
    });
    let attached = effects
        .iter()
        .position(|e| matches!(e, SideEffect::SheetAttached { .. }));
    assert!(
        matches!((forward, attached), (Some(f), Some(a)) if f < a),
        "brought forward (deminiaturized) before the sheet attached: {effects:?}"
    );
    // AppKit's `windowDidDeminiaturize:` after the bring-forward: the
    // sheet, skipped while minimized, paints.
    os_state::update_overrides_for_test(|o| o.miniaturized = Some(false));
    h.notify_window(unsafe { objc2_app_kit::NSWindowDidDeminiaturizeNotification });
    h.pump_until("the sheet painted after the restore", |h| {
        sheet_frames(h, 0) > 0
    });
}

/// Spec §5.5 measurement (opt-in: `--include-ignored`): time from the
/// declaration (⌘N / ⌘, through the real main window) to the sheet's first
/// successful frame, 5 opens + closes each of New Project and Terminal
/// Settings in one harness. Prints the samples and medians.
pub fn sheet_open_time_measurement() {
    let h = MacHarness::new();
    h.seed_fake_session();
    let mut report = String::new();
    for (name, chars, code) in [
        ("NewProject", "n", kc::N),
        ("TerminalSettings", ",", kc::COMMA),
    ] {
        let mut samples = Vec::new();
        for _ in 0..5 {
            h.with_app(|a| a.window().test_take_last_sheet_open_time());
            let ev = events::key_down(h.window_number(), F::Command, chars, chars, code);
            assert!(h.main.window.performKeyEquivalent(&ev), "{name} chord");
            let mut taken = None;
            h.pump_until("the sheet's first frame", |h| {
                taken = h.with_app(|a| a.window().test_take_last_sheet_open_time());
                taken.is_some()
            });
            let (_, elapsed) = taken.expect("measured");
            samples.push(elapsed.as_secs_f64() * 1000.0);
            assert_eq!(top_modal_kind(&h), Some(name));
            sheet_key(&h, F::empty(), "\u{1b}", "\u{1b}", kc::ESCAPE);
            h.pump_until("closed", |h| {
                h.render();
                h.with_app(|a| a.modal_stack().is_empty())
                    && h.main.window.attachedSheet().is_none()
            });
        }
        let mut sorted = samples.clone();
        sorted.sort_by(f64::total_cmp);
        let fmt: Vec<String> = samples.iter().map(|s| format!("{s:.1}")).collect();
        report.push_str(&format!(
            "sheet open time {name}: samples ms [{}] median {:.1} ms\n",
            fmt.join(", "),
            sorted[2]
        ));
    }
    eprint!("{report}");
}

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
