//! Read text from the Windows clipboard. Only the read path is implemented
//! today (Ctrl+Shift+V paste); a matching writer will land alongside mouse
//! selection.

use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;

/// Read the current `CF_UNICODETEXT` payload from the system clipboard, if
/// any. Returns `None` when the clipboard cannot be opened, holds no unicode
/// text, or the payload cannot be locked. The read is bounded to one million
/// UTF-16 code units as a defensive stop against runaway or unterminated
/// buffers.
pub fn read_text(owner: HWND) -> Option<String> {
    unsafe {
        // `OpenClipboard` fails if another process is holding it; give up
        // rather than spinning.
        if OpenClipboard(owner).is_err() {
            return None;
        }
        let text = read_locked_text();
        let _ = CloseClipboard();
        text
    }
}

unsafe fn read_locked_text() -> Option<String> {
    let handle: HANDLE = GetClipboardData(u32::from(CF_UNICODETEXT.0)).ok()?;
    if handle.0.is_null() {
        return None;
    }
    let hglobal = HGLOBAL(handle.0 as *mut _);
    let raw = GlobalLock(hglobal) as *const u16;
    if raw.is_null() {
        return None;
    }
    // Find the NUL terminator (bounded to 1M code units for safety).
    let mut len = 0usize;
    const MAX: usize = 1_000_000;
    while len < MAX && *raw.add(len) != 0 {
        len += 1;
    }
    let slice = std::slice::from_raw_parts(raw, len);
    let text = String::from_utf16_lossy(slice);
    let _ = GlobalUnlock(hglobal);
    Some(text)
}
