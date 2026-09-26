//! NSEvent → `noriba_input::KeyEvent` translation (mac.3) and the
//! text-input entry point (mac.4).
//!
//! CRITICAL (mac.0 spike-05, undocumented by Apple, found in winit's
//! source): conforming to `NSTextInputClient` alone fires nothing. The
//! view MUST override `keyDown:` and forward the event to
//! `-interpretKeyEvents:` so AppKit routes it to `insertText:` /
//! `setMarkedText:` / `doCommandBySelector:`. Build this path from the
//! first real implementation.

use objc2_app_kit::NSEvent;

/// Translate a key-down event into a terminal key event, or `None` when
/// the event is consumed by the text-input system (IME).
pub fn translate_key_down(_event: &NSEvent) -> Option<noriba_input::KeyEvent> {
    todo!("v0.5.0-mac.3: NSEvent keyCode/modifierFlags → KeyEvent")
}
