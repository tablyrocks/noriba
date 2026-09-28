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
