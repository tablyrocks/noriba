//! NSEvent → `noriba_input::KeyEvent` translation (mac.3) and the
//! text-input entry point (mac.4).
//!
//! CRITICAL (mac.0 spike-05, undocumented by Apple, found in winit's
//! source): conforming to `NSTextInputClient` alone fires nothing. The
//! view MUST override `keyDown:` and forward the event to
//! `-interpretKeyEvents:` so AppKit routes it to `insertText:` /
//! `setMarkedText:` / `doCommandBySelector:`. Build this path from the
//! first real implementation.

use objc2_app_kit::{NSEvent, NSEventModifierFlags};

/// Translate a key-down event into a terminal key event, or `None` when
/// the event is consumed by the text-input system (IME).
pub fn translate_key_down(_event: &NSEvent) -> Option<noriba_input::KeyEvent> {
    todo!("v0.5.0-mac.3: NSEvent keyCode/modifierFlags → KeyEvent")
}

pub use crate::dispatch::MouseButton;

pub const MOD_CTRL: u32 = 1;
pub const MOD_ALT: u32 = 2;
pub const MOD_SHIFT: u32 = 4;

/// AppKit modifier flags → `MOD_*` bits (D13). Only Control and Shift
/// map: Option is left to AppKit's character generation (Option-as-Meta
/// is a mac.4 setting) and Command keys never reach the router.
pub fn ns_modifiers_to_mods(flags: NSEventModifierFlags) -> u32 {
    let mut mods = 0;
    if flags.contains(NSEventModifierFlags::Control) {
        mods |= MOD_CTRL;
    }
    if flags.contains(NSEventModifierFlags::Shift) {
        mods |= MOD_SHIFT;
    }
    mods
}

pub const MB_LEFT: u32 = 1;
pub const MB_MIDDLE: u32 = 2;
pub const MB_RIGHT: u32 = 4;

/// `NSEvent.pressedMouseButtons` (bit 0 = left, 1 = right, 2 = middle,
/// higher bits = extra buttons) → `MB_*` bits. Extra buttons are dropped
/// (only the left button is wired, Windows parity).
pub fn pressed_buttons_to_mask(pressed: usize) -> u32 {
    let mut mask = 0;
    if pressed & (1 << 0) != 0 {
        mask |= MB_LEFT;
    }
    if pressed & (1 << 1) != 0 {
        mask |= MB_RIGHT;
    }
    if pressed & (1 << 2) != 0 {
        mask |= MB_MIDDLE;
    }
    mask
}

/// `WHEEL_DELTA`: raw units per wheel notch, the unit `InputRouter::on_wheel`
/// accumulates.
const WHEEL_DELTA: f64 = 120.0;

/// A `scrollWheel:` delta (AppKit sign: positive = scroll up) → raw
/// `WHEEL_DELTA` units (spec §4.1).
///
/// - Line-based deltas (`hasPreciseScrollingDeltas == NO`, a notched
///   mouse wheel) are lines: `delta_y × 120`.
/// - Precise deltas (trackpad / Magic Mouse) are DIPs:
///   `delta_y / cell_height_dip × 120 / scroll_lines`, so one notch of
///   `scroll_lines` lines costs `cell_height_dip × scroll_lines` DIP of
///   travel and the scrollback follows the finger. The sub-unit fraction
///   is kept in `carry` (dropped on a direction reversal, as
///   `wheel::accumulate_wheel` does) so slow gestures are not truncated
///   to zero.
///
/// Zero / non-finite metrics clamp to 1 and a non-finite delta yields 0,
/// so a bogus event can never poison `carry`.
pub fn wheel_delta_to_raw(
    delta_y: f64,
    precise: bool,
    cell_height_dip: f32,
    scroll_lines: u32,
    carry: &mut f64,
) -> i32 {
    if !delta_y.is_finite() {
        return 0;
    }
    if !precise {
        *carry = 0.0;
        return (delta_y * WHEEL_DELTA).round() as i32;
    }
    let cell_h = f64::from(cell_height_dip);
    let cell_h = if cell_h.is_finite() && cell_h >= 1.0 {
        cell_h
    } else {
        1.0
    };
    let lines = f64::from(scroll_lines.max(1));
    if (*carry > 0.0 && delta_y < 0.0) || (*carry < 0.0 && delta_y > 0.0) {
        *carry = 0.0;
    }
    let units = *carry + delta_y / cell_h * WHEEL_DELTA / lines;
    let raw = units.trunc();
    *carry = units - raw;
    raw as i32
}
