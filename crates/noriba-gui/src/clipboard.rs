//! Read from and write to the Windows clipboard.
//!
//! Both directions go through `CF_UNICODETEXT` so we round-trip UTF-16 (the
//! Windows-native flavour) with no cost. The write path is the copy side
//! of Feature 6's mouse selection; the read path is the Ctrl+Shift+V
//! paste that landed earlier.

use std::ptr;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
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
        if OpenClipboard(Some(owner)).is_err() {
            return None;
        }
        let text = read_locked_text();
        let _ = CloseClipboard();
        text
    }
}

unsafe fn read_locked_text() -> Option<String> {
    unsafe {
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
}

/// Write `text` to the system clipboard as `CF_UNICODETEXT`, replacing
/// whatever was there. Returns `false` when the clipboard cannot be
/// opened (another process holds it), when the global allocation for the
/// UTF-16 payload fails, or when `SetClipboardData` refuses the handle.
///
/// On success the handle's ownership transfers to Windows — we
/// deliberately do NOT free it ourselves. On failure we free the
/// allocation before returning so we don't leak memory into the
/// clipboard.
pub fn write_text(owner: HWND, text: &str) -> bool {
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return false;
        }
        let ok = write_locked_text(text);
        let _ = CloseClipboard();
        ok
    }
}

unsafe fn write_locked_text(text: &str) -> bool {
    unsafe {
        // Payload = UTF-16 + a NUL terminator (Windows requires it and the
        // reader path relies on it to know where the string ends).
        let mut utf16: Vec<u16> = text.encode_utf16().collect();
        utf16.push(0);
        let bytes = utf16.len().saturating_mul(std::mem::size_of::<u16>());
        if bytes == 0 {
            // Should be unreachable since we always push the terminator,
            // but bail rather than call GlobalAlloc(0) if the arithmetic
            // ever overflows.
            return false;
        }

        // EmptyClipboard must run *after* OpenClipboard succeeds; skipping
        // it leaves the caller's payload merged into whatever mix of
        // formats was there before, which is what we're trying to replace.
        let _ = EmptyClipboard();

        let hmem: HGLOBAL = match GlobalAlloc(GMEM_MOVEABLE, bytes) {
            Ok(h) if !h.0.is_null() => h,
            _ => return false,
        };
        let dest = GlobalLock(hmem) as *mut u16;
        if dest.is_null() {
            // Free the allocation we couldn't populate — otherwise it
            // stays reachable via the returned HGLOBAL forever.
            let _ = GlobalFree(Some(hmem));
            return false;
        }
        ptr::copy_nonoverlapping(utf16.as_ptr(), dest, utf16.len());
        let _ = GlobalUnlock(hmem);

        let handle = HANDLE(hmem.0 as *mut _);
        match SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(handle)) {
            Ok(_) => {
                // Ownership transferred to the clipboard — do NOT free.
                true
            }
            Err(_) => {
                let _ = GlobalFree(Some(hmem));
                false
            }
        }
    }
}
