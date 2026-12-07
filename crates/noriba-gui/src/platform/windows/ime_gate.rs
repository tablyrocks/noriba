//! #354: turning the IMM32 IME off for a window while a masked field has the focus.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::Ime::{HIMC, IACE_DEFAULT, ImmAssociateContextEx};

/// Remove (`allowed == false`) or restore the input context of `hwnd`.
/// Without a context the window gets plain `WM_CHAR` keys even in Japanese
/// mode, as an `ES_PASSWORD` edit does; restoring brings the default one back.
pub(super) fn set_ime_allowed(hwnd: HWND, allowed: bool) {
    let flags = if allowed {
        IACE_DEFAULT
    } else {
        Default::default()
    };
    let ok = unsafe { ImmAssociateContextEx(hwnd, HIMC::default(), flags) };
    if !ok.as_bool() {
        tracing::debug!(allowed, "ImmAssociateContextEx failed");
    }
}
