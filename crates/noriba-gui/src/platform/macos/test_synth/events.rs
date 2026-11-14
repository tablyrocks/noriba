//! `NSEvent` builders for the main-thread harness. Key codes are the
//! macOS virtual key codes (`kVK_*`).

use objc2::rc::Retained;
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{CGEvent, CGScrollEventUnit};
use objc2_foundation::{NSPoint, NSString};

/// `kVK_*` key codes used by the tests.
pub mod kc {
    pub const A: u16 = 0x00;
    pub const B: u16 = 0x0B;
    pub const C: u16 = 0x08;
    pub const X: u16 = 0x07;
    pub const Z: u16 = 0x06;
    pub const E: u16 = 0x0E;
    pub const H: u16 = 0x04;
    pub const K: u16 = 0x28;
    pub const M: u16 = 0x2E;
    pub const N: u16 = 0x2D;
    pub const Q: u16 = 0x0C;
    pub const T: u16 = 0x11;
    pub const W: u16 = 0x0D;
    pub const F: u16 = 0x03;
    pub const J: u16 = 0x26;
    pub const V: u16 = 0x09;
    pub const COMMA: u16 = 0x2B;
    pub const TWO: u16 = 0x13;
    pub const RETURN: u16 = 0x24;
    pub const ESCAPE: u16 = 0x35;
    pub const HOME: u16 = 0x73;
    pub const UP: u16 = 0x7E;
    pub const DOWN: u16 = 0x7D;
    pub const LEFT: u16 = 0x7B;
    pub const COMMAND: u16 = 0x37;
    /// JIS keyboards' ¥ key (`kVK_JIS_Yen`).
    pub const JIS_YEN: u16 = 0x5D;
}

/// Device-dependent bits AppKit sets next to `Option` (IOKit `NX_DEVICE*ALTKEYMASK`).
pub const LEFT_OPTION_BIT: usize = 0x20;
pub const RIGHT_OPTION_BIT: usize = 0x40;

/// `Option` plus the left side's device bit.
pub fn left_option() -> NSEventModifierFlags {
    NSEventModifierFlags::from_bits_retain(NSEventModifierFlags::Option.bits() | LEFT_OPTION_BIT)
}

/// `Option` plus the right side's device bit.
pub fn right_option() -> NSEventModifierFlags {
    NSEventModifierFlags::from_bits_retain(NSEventModifierFlags::Option.bits() | RIGHT_OPTION_BIT)
}

/// A timestamp no other synthetic key event has: real events never share
/// one, and the browser tells WebKit's second pass of a chord by it.
fn next_timestamp() -> f64 {
    thread_local! {
        static LAST: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
    }
    LAST.with(|last| {
        let next = last.get() + 1.0;
        last.set(next);
        next
    })
}

fn key(
    kind: NSEventType,
    window: isize,
    flags: NSEventModifierFlags,
    chars: &str,
    chars_ignoring: &str,
    code: u16,
) -> Retained<NSEvent> {
    NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        kind,
        NSPoint::ZERO,
        flags,
        next_timestamp(),
        window,
        None,
        &NSString::from_str(chars),
        &NSString::from_str(chars_ignoring),
        false,
        code,
    )
    .expect("keyEventWithType")
}

/// A keydown for window `window` (its `windowNumber`).
pub fn key_down(
    window: isize,
    flags: NSEventModifierFlags,
    chars: &str,
    chars_ignoring: &str,
    code: u16,
) -> Retained<NSEvent> {
    key(
        NSEventType::KeyDown,
        window,
        flags,
        chars,
        chars_ignoring,
        code,
    )
}

/// A keyup for window `window`.
pub fn key_up(
    window: isize,
    flags: NSEventModifierFlags,
    chars: &str,
    chars_ignoring: &str,
    code: u16,
) -> Retained<NSEvent> {
    key(
        NSEventType::KeyUp,
        window,
        flags,
        chars,
        chars_ignoring,
        code,
    )
}

/// A modifier change (`flagsChanged:`) to `flags` caused by key `code`.
pub fn flags_changed(window: isize, flags: NSEventModifierFlags, code: u16) -> Retained<NSEvent> {
    key(NSEventType::FlagsChanged, window, flags, "", "", code)
}

/// A mouse event at `location` (window coordinates, bottom-left origin).
pub fn mouse(
    kind: NSEventType,
    window: isize,
    location: NSPoint,
    flags: NSEventModifierFlags,
    clicks: isize,
) -> Retained<NSEvent> {
    NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        kind, location, flags, 0.0, window, None, 0, clicks, 1.0,
    )
    .expect("mouseEventWithType")
}

/// A pixel-precise scroll of `dy` points (positive = towards older
/// scrollback) whose `locationInWindow` is `at`. An `NSEvent` made from a
/// `CGEvent` has no window, so AppKit reports its Cocoa screen location as
/// `locationInWindow`; placing the CGEvent at the Quartz point (top-left
/// origin, `primary_height - y`) of `at` makes `locationInWindow == at`
/// whatever the real cursor position is (spec §9.1 Q7). Deliver it with
/// the ordered test window's `sendEvent:` (or `view.scrollWheel`
/// directly); `NSApp.sendEvent:` drops it.
pub fn scroll(dy: i32, at: NSPoint, primary_height: f64) -> Retained<NSEvent> {
    let cg = CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Pixel, 1, dy, 0, 0)
        .expect("CGEventCreateScrollWheelEvent2");
    CGEvent::set_location(Some(&cg), CGPoint::new(at.x, primary_height - at.y));
    let ev = NSEvent::eventWithCGEvent(&cg).expect("eventWithCGEvent");
    let got = ev.locationInWindow();
    assert!(
        (got.x - at.x).abs() < 0.5 && (got.y - at.y).abs() < 0.5,
        "scroll event location {got:?} != {at:?}"
    );
    ev
}
