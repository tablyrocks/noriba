//! Win32 keyboard/mouse modifier and button decoding shared by
//! `wnd_proc.rs`. Moved out of `platform/windows/mod.rs` verbatim during
//! the v0.4.5 platform split.

use windows::Win32::Foundation::LPARAM;
use windows::Win32::System::SystemServices::{
    MK_CONTROL, MK_LBUTTON, MK_MBUTTON, MK_RBUTTON, MK_SHIFT,
};

/// Which mouse button an `on_mouse_down` / `on_mouse_up` refers to. v0.1.0
/// only wires the left button; right / middle are defined so handlers can
/// pattern-match forward-compatibly when we surface WM_RBUTTON / WM_MBUTTON.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

pub fn modifiers() -> u32 {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
    let ctrl = unsafe { (GetKeyState(VK_CONTROL.0 as i32) as u16) & 0x8000 != 0 };
    let alt = unsafe { (GetKeyState(VK_MENU.0 as i32) as u16) & 0x8000 != 0 };
    let shift = unsafe { (GetKeyState(VK_SHIFT.0 as i32) as u16) & 0x8000 != 0 };
    (ctrl as u32) | ((alt as u32) << 1) | ((shift as u32) << 2)
}

// Modifier bit-flags exposed for handlers; consumed by Task 20's input mapping.
#[allow(dead_code)]
pub const MOD_CTRL: u32 = 1;
#[allow(dead_code)]
pub const MOD_ALT: u32 = 2;
#[allow(dead_code)]
pub const MOD_SHIFT: u32 = 4;
/// macOS Command (v0.5.0-mac.4). Part of the shared `MOD_*` vocabulary so
/// the router compiles identically on both OSes; `modifiers()` never sets it.
pub const MOD_CMD: u32 = 8;

/// Which mouse buttons are currently held. Bitmask surfaced on
/// `on_mouse_move` so a handler can tell "drag" from "hover" without
/// carrying its own state. Values are stable across releases; new
/// buttons (xbutton1/2) would take new bits.
pub const MB_LEFT: u32 = 1;
pub const MB_MIDDLE: u32 = 2;
pub const MB_RIGHT: u32 = 4;

/// Decode a mouse-message `LPARAM` into a `(x, y)` client-area pixel
/// pair. `LPARAM` packs the coords as two signed 16-bit halves — the
/// upper half can be negative when the mouse is captured outside the
/// window, so we sign-extend through `i16` before widening to `i32`.
pub(super) fn client_xy(lparam: LPARAM) -> (i32, i32) {
    let raw = lparam.0 as u32;
    let x = (raw & 0xffff) as i16 as i32;
    let y = ((raw >> 16) & 0xffff) as i16 as i32;
    (x, y)
}

/// Translate the `MK_*` bits Windows carries on mouse-message `WPARAM`
/// into our compact `MB_*` bitmask so handlers don't have to reach into
/// `windows-rs` constants themselves.
pub(super) fn buttons_from_mk(mk: u32) -> u32 {
    let mut out = 0u32;
    if mk & MK_LBUTTON.0 != 0 {
        out |= MB_LEFT;
    }
    if mk & MK_MBUTTON.0 != 0 {
        out |= MB_MIDDLE;
    }
    if mk & MK_RBUTTON.0 != 0 {
        out |= MB_RIGHT;
    }
    out
}

/// Whether a button-up should release the mouse capture (v0.4.15): the
/// left and right buttons share one capture, so keep it while any button
/// is still held. `mk` is the `WM_*BUTTONUP` wParam, which lists the
/// buttons still down after this release.
pub(super) fn should_release_capture(mk: u32) -> bool {
    buttons_from_mk(mk) == 0
}

/// Extract our `MOD_*` bitfield from an MK_ wParam. `WM_MOUSEMOVE` and
/// `WM_MOUSEWHEEL` both encode Shift and Control in the low word of the
/// wParam alongside the button flags, so this + `buttons_from_mk` share
/// the same source value. Alt is NOT part of MK_; a caller that needs
/// it must consult `GetKeyState(VK_MENU)` or fall back to `modifiers()`.
pub(super) fn mods_from_mk(mk: u32) -> u32 {
    let mut m = 0;
    if mk & MK_SHIFT.0 != 0 {
        m |= MOD_SHIFT;
    }
    if mk & MK_CONTROL.0 != 0 {
        m |= MOD_CTRL;
    }
    m
}
