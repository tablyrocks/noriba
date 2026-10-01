//! Mouse, scroll and drag-and-drop events through the real window and
//! `TerminalView` (v0.4.18 Task 7). Mouse and scroll events only reach the
//! view through `NSWindow.sendEvent:` on an ordered window (spec §9.1), so
//! the tests deliver them that way.

use objc2::msg_send;
use objc2_app_kit::{
    NSApplication, NSDragOperation, NSEvent, NSEventModifierFlags as F, NSEventType as T,
    NSTrackingAreaOptions,
};
use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{CGEvent, CGScrollEventUnit};
use objc2_foundation::NSPoint;

use noriba_config::settings::ClipboardSettings;
use noriba_gui::platform::macos::event_loop::PendingInput;
use noriba_gui::platform::macos::input::{MOD_SHIFT, pressed_buttons_to_mask};
use noriba_gui::platform::macos::os_state;
use noriba_gui::platform::macos::test_synth::MacHarness;
use noriba_gui::platform::macos::test_synth::dragging::FakeDraggingInfo;
use noriba_gui::platform::macos::test_synth::events;
use noriba_gui::widget_id::WidgetId;
use noriba_gui::window::MouseButton;

fn outgoing(fake: &std::sync::Mutex<noriba_pty::FakePty>) -> Vec<u8> {
    fake.lock().unwrap().outgoing().to_vec()
}

/// A press and release at `at`, sent through the window.
fn click(h: &MacHarness, down: T, up: T, at: NSPoint, flags: F) {
    let win = h.window_number();
    h.main
        .window
        .sendEvent(&events::mouse(down, win, at, flags, 1));
    h.main
        .window
        .sendEvent(&events::mouse(up, win, at, flags, 1));
}

fn clipboard_on(h: &MacHarness, text: &str) {
    h.with_app(|app| {
        app.set_clipboard_settings(ClipboardSettings {
            copy_on_select: false,
            right_click_paste: true,
        });
        assert!(app.window().write_clipboard_text(text));
    });
}

pub fn mev004_left_click_takes_first_responder_and_reports_physical_px() {
    let h = MacHarness::new();
    let (_tid, _fake) = h.seed_fake_session();
    h.main.window.makeFirstResponder(None);
    let before = h.main.window.firstResponder().expect("a responder");
    assert!(
        !std::ptr::eq(
            &*before as *const _ as *const (),
            h.view_object() as *const _ as *const ()
        ),
        "precondition: the view is not first responder"
    );
    let at = h.cell_point(3, 2);
    let expected = h
        .with_app(|app| app.test_cell_center_px(3, 2))
        .expect("laid out");
    h.take_dispatched();
    // Straight on the view: through `window.sendEvent:` AppKit itself makes
    // an `acceptsFirstResponder` view first responder, which would hide a
    // missing `makeFirstResponder:` in noriba's own handler.
    let win = h.window_number();
    h.main
        .view
        .mouseDown(&events::mouse(T::LeftMouseDown, win, at, F::empty(), 1));
    h.main
        .view
        .mouseUp(&events::mouse(T::LeftMouseUp, win, at, F::empty(), 1));
    let first = h.main.window.firstResponder().expect("first responder");
    assert!(
        std::ptr::eq(
            &*first as *const _ as *const (),
            h.view_object() as *const _ as *const ()
        ),
        "the click made the view first responder"
    );
    let dispatched = h.take_dispatched();
    let down = dispatched
        .iter()
        .find_map(|i| match i {
            PendingInput::MouseDown {
                button: MouseButton::Left,
                x,
                y,
                mods,
            } => Some((*x, *y, *mods)),
            _ => None,
        })
        .expect("MouseDown");
    assert!(
        (down.0 - expected.0).abs() <= 1 && (down.1 - expected.1).abs() <= 1,
        "{down:?} vs {expected:?}"
    );
    assert_eq!(down.2, 0);
    assert!(
        dispatched.iter().any(
            |i| matches!(i, PendingInput::MouseUp { button: MouseButton::Left, x, y }
                if (x - expected.0).abs() <= 1 && (y - expected.1).abs() <= 1)
        ),
        "{dispatched:?}"
    );
}

pub fn mev004_drag_reports_the_pressed_buttons() {
    let h = MacHarness::new();
    let (_tid, _fake) = h.seed_fake_session();
    os_state::update_overrides_for_test(|o| o.pressed_mouse_buttons = Some(0b1));
    let ev = events::mouse(
        T::LeftMouseDragged,
        h.window_number(),
        h.cell_point(5, 1),
        F::empty(),
        1,
    );
    h.main.view.mouseDragged(&ev);
    let buttons = h.take_dispatched().into_iter().find_map(|i| match i {
        PendingInput::MouseMove { buttons, .. } => Some(buttons),
        _ => None,
    });
    let want = pressed_buttons_to_mask(0b1);
    assert_ne!(want, 0);
    assert_eq!(buttons, Some(want));
}

pub fn mev004_shift_press_reports_the_shift_modifier() {
    let h = MacHarness::new();
    let (_tid, _fake) = h.seed_fake_session();
    h.take_dispatched();
    let win = h.window_number();
    let at = h.cell_point(3, 2);
    h.main
        .view
        .mouseDown(&events::mouse(T::LeftMouseDown, win, at, F::Shift, 1));
    h.main
        .view
        .mouseUp(&events::mouse(T::LeftMouseUp, win, at, F::Shift, 1));
    let mods = h.take_dispatched().into_iter().find_map(|i| match i {
        PendingInput::MouseDown {
            button: MouseButton::Left,
            mods,
            ..
        } => Some(mods),
        _ => None,
    });
    assert_eq!(
        mods,
        Some(MOD_SHIFT),
        "Shift reaches the press as MOD_SHIFT"
    );
}

pub fn mev005_right_click_on_the_body_pastes() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    clipboard_on(&h, "pasted");
    click(
        &h,
        T::RightMouseDown,
        T::RightMouseUp,
        h.cell_point(2, 2),
        F::empty(),
    );
    assert!(String::from_utf8_lossy(&outgoing(&fake)).contains("pasted"));
}

pub fn mev005_right_drag_in_a_mouse_app_reports_sgr_motion_button_2() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    clipboard_on(&h, "must-not-paste");
    // Button-event tracking (?1002) reports motion while a button is held.
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b[?1002h\x1b[?1006h");
    h.render();
    let win = h.window_number();
    h.main.window.sendEvent(&events::mouse(
        T::RightMouseDown,
        win,
        h.cell_point(2, 2),
        F::empty(),
        1,
    ));
    os_state::update_overrides_for_test(|o| o.pressed_mouse_buttons = Some(0b10));
    h.main.window.sendEvent(&events::mouse(
        T::RightMouseDragged,
        win,
        h.cell_point(6, 2),
        F::empty(),
        1,
    ));
    os_state::update_overrides_for_test(|o| o.pressed_mouse_buttons = Some(0));
    h.main.window.sendEvent(&events::mouse(
        T::RightMouseUp,
        win,
        h.cell_point(6, 2),
        F::empty(),
        1,
    ));
    let out = String::from_utf8_lossy(&outgoing(&fake)).into_owned();
    let reports: Vec<&str> = out.split("\x1b[<").skip(1).collect();
    let codes: Vec<u32> = reports
        .iter()
        .map(|r| r.split(';').next().unwrap().parse().unwrap())
        .collect();
    assert_eq!(
        codes,
        vec![2, 32 + 2, 2],
        "right press, right-button motion, right release: {out:?}"
    );
    assert!(
        reports[0].ends_with('M') && reports[2].ends_with('m'),
        "{out:?}"
    );
    assert!(!out.contains("must-not-paste"), "a mouse app gets no paste");
}

pub fn mev006_mouse_exited_clears_the_hover() {
    let h = MacHarness::new();
    let (_tid, _fake) = h.seed_fake_session();
    let id =
        h.with_app(|app| WidgetId::SidebarProject(app.test_state_mut().active_project.unwrap()));
    let on = events::mouse(
        T::MouseMoved,
        h.window_number(),
        h.widget_point(&id),
        F::empty(),
        0,
    );
    h.main.view.mouseMoved(&on);
    assert_eq!(
        h.with_app(|app| app.hover_widget()),
        Some(id),
        "precondition: the pointer hovers the sidebar row"
    );
    h.take_dispatched();
    // SAFETY: a null user-data pointer is allowed; the view never reads it.
    let exit = unsafe {
        NSEvent::enterExitEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_trackingNumber_userData(
        T::MouseExited,
        NSPoint::new(1.0, 1.0),
        F::empty(),
        0.0,
        h.window_number(),
        None,
        0,
        0,
        std::ptr::null_mut(),
    )
    }
    .expect("enterExitEvent");
    h.main.view.mouseExited(&exit);
    assert!(h.take_dispatched().contains(&PendingInput::MouseLeave));
    assert_eq!(h.with_app(|app| app.hover_widget()), None);
}

pub fn mev006_tracking_area_reports_moves_and_exits_over_the_visible_rect() {
    let h = MacHarness::new();
    let wants = NSTrackingAreaOptions::MouseMoved
        | NSTrackingAreaOptions::MouseEnteredAndExited
        | NSTrackingAreaOptions::InVisibleRect;
    let areas = h.main.view.trackingAreas();
    // AppKit may add tracking areas of its own; at least one must be the
    // view's hover area with these options.
    let hover = areas.iter().any(|a| {
        a.options().contains(wants)
            && a.owner().is_some_and(|o| {
                std::ptr::eq(
                    &*o as *const _ as *const (),
                    h.view_object() as *const _ as *const (),
                )
            })
    });
    assert!(
        hover,
        "at least one tracking area with {wants:?} owned by the view ({} areas)",
        areas.len()
    );
}

pub fn mev007_scroll_wheel_moves_the_scrollback() {
    let h = MacHarness::new();
    let (tid, fake) = h.seed_fake_session();
    let lines: String = (0..300).map(|i| format!("line {i}\r\n")).collect();
    fake.lock().unwrap().push_incoming(lines.as_bytes());
    h.render();
    let live = h.with_app(|app| app.test_session_displayed_text(tid));
    h.take_dispatched();
    h.main.window.sendEvent(&events::scroll(
        400,
        h.cell_point(5, 5),
        h.primary_screen_height(),
    ));
    h.render();
    let scrolled = h.with_app(|app| app.test_session_displayed_text(tid));
    assert!(
        h.take_dispatched().iter().any(|i| matches!(
            i,
            PendingInput::Wheel { precise: true, delta_y, .. } if *delta_y > 0.0
        )),
        "a precise, upward wheel reached the view"
    );
    assert_ne!(live, scrolled, "the viewport moved into the scrollback");
}

/// A line-unit (mouse wheel notch) scroll at `at`, located like
/// `events::scroll`.
fn line_scroll(lines: i32, at: NSPoint, primary_height: f64) -> objc2::rc::Retained<NSEvent> {
    let cg = CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Line, 1, lines, 0, 0)
        .expect("CGEventCreateScrollWheelEvent2");
    CGEvent::set_location(Some(&cg), CGPoint::new(at.x, primary_height - at.y));
    NSEvent::eventWithCGEvent(&cg).expect("eventWithCGEvent")
}

pub fn mev007_line_scroll_moves_the_scrollback() {
    let h = MacHarness::new();
    let (tid, fake) = h.seed_fake_session();
    let lines: String = (0..300).map(|i| format!("line {i}\r\n")).collect();
    fake.lock().unwrap().push_incoming(lines.as_bytes());
    h.render();
    let live = h.with_app(|app| app.test_session_displayed_text(tid));
    h.take_dispatched();
    let ev = line_scroll(5, h.cell_point(5, 5), h.primary_screen_height());
    assert!(
        !ev.hasPreciseScrollingDeltas(),
        "a line scroll is not precise"
    );
    h.main.window.sendEvent(&ev);
    h.render();
    let scrolled = h.with_app(|app| app.test_session_displayed_text(tid));
    assert!(
        h.take_dispatched().iter().any(|i| matches!(
            i,
            PendingInput::Wheel { precise: false, delta_y, .. } if *delta_y > 0.0
        )),
        "a line-unit, upward wheel reached the view"
    );
    assert_ne!(live, scrolled, "the viewport moved into the scrollback");
}

pub fn mev009_drag_and_drop_accepts_the_body_and_refuses_the_sidebar() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    let file = std::path::PathBuf::from("/tmp/noriba drop/日本.txt");
    let body = FakeDraggingInfo::new(h.mtm, h.cell_point(4, 4), std::slice::from_ref(&file));
    let id =
        h.with_app(|app| WidgetId::SidebarProject(app.test_state_mut().active_project.unwrap()));
    let sidebar = FakeDraggingInfo::new(h.mtm, h.widget_point(&id), &[file]);
    let view = h.view_object();
    // SAFETY: NSDraggingDestination selectors implemented by TerminalView.
    let op_body: NSDragOperation = unsafe { msg_send![view, draggingEntered: body.as_info()] };
    let op_side: NSDragOperation = unsafe { msg_send![view, draggingEntered: sidebar.as_info()] };
    assert_eq!(op_body, NSDragOperation::Copy);
    assert_eq!(op_side, NSDragOperation::None);
    let upd_body: NSDragOperation = unsafe { msg_send![view, draggingUpdated: body.as_info()] };
    let upd_side: NSDragOperation = unsafe { msg_send![view, draggingUpdated: sidebar.as_info()] };
    assert_eq!(
        upd_body,
        NSDragOperation::Copy,
        "draggingUpdated: over the body"
    );
    assert_eq!(
        upd_side,
        NSDragOperation::None,
        "draggingUpdated: over the sidebar"
    );
    let refused: bool = unsafe { msg_send![view, performDragOperation: sidebar.as_info()] };
    assert!(!refused);
    h.pump();
    assert!(outgoing(&fake).is_empty(), "a refused drop typed nothing");
    let accepted: bool = unsafe { msg_send![view, performDragOperation: body.as_info()] };
    assert!(accepted);
    h.pump();
    let text = String::from_utf8_lossy(&outgoing(&fake)).into_owned();
    assert!(
        text.contains("日本.txt") && !text.contains('\r') && !text.contains('\n'),
        "escaped path pasted, no Enter: {text:?}"
    );
    assert!(
        text.contains("noriba"),
        "the directory part arrived: {text:?}"
    );
    body.release();
    sidebar.release();
}

pub fn clip031_ctrl_click_in_a_mouse_app_is_a_left_click() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    clipboard_on(&h, "must-not-paste");
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b[?1000h\x1b[?1006h");
    h.render();
    click(
        &h,
        T::LeftMouseDown,
        T::LeftMouseUp,
        h.cell_point(2, 2),
        F::Control,
    );
    let out = String::from_utf8_lossy(&outgoing(&fake)).into_owned();
    let press = out.split("\x1b[<").nth(1).expect("an SGR press");
    let code: u32 = press.split(';').next().unwrap().parse().unwrap();
    assert_eq!(
        code & 0b11,
        0,
        "button bits = left (not right = 2): {out:?}"
    );
    assert!(!out.contains("must-not-paste"));
}

pub fn clip032_right_click_on_a_non_key_window_pastes() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    clipboard_on(&h, "bg-paste");
    os_state::update_overrides_for_test(|o| o.key_window = Some(false));
    // AppKit's own view of the window, not only noriba's override.
    assert!(!h.main.window.isKeyWindow());
    assert!(
        NSApplication::sharedApplication(h.mtm)
            .keyWindow()
            .is_none()
    );
    let win = h.window_number();
    let at = h.cell_point(2, 2);
    h.main
        .window
        .sendEvent(&events::mouse(T::RightMouseDown, win, at, F::empty(), 1));
    h.main
        .window
        .sendEvent(&events::mouse(T::RightMouseUp, win, at, F::empty(), 1));
    assert!(String::from_utf8_lossy(&outgoing(&fake)).contains("bg-paste"));
    assert!(
        !h.main.window.isKeyWindow(),
        "the click did not make it key"
    );
}

pub fn win008_click_focuses_without_typing() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    h.main.window.makeFirstResponder(None);
    click(
        &h,
        T::LeftMouseDown,
        T::LeftMouseUp,
        h.cell_point(1, 1),
        F::empty(),
    );
    assert!(
        std::ptr::eq(
            &*h.main.window.firstResponder().unwrap() as *const _ as *const (),
            h.view_object() as *const _ as *const ()
        ),
        "the click focused the view"
    );
    assert!(outgoing(&fake).is_empty(), "a plain click types nothing");
}

pub fn win008_resize_refits_the_grid() {
    let h = MacHarness::new();
    let (tid, _fake) = h.seed_fake_session();
    let before = h.with_app(|app| app.test_session_dims(tid));
    let mut frame = h.main.window.frame();
    frame.size.width += 200.0;
    frame.size.height += 120.0;
    h.main.window.setFrame_display(frame, false);
    h.pump();
    h.render();
    let after = h.with_app(|app| app.test_session_dims(tid));
    assert!(
        after.0 > before.0 && after.1 > before.1,
        "{before:?} -> {after:?}"
    );
}
