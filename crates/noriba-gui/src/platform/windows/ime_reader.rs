//! IMM32 composition reads behind a trait so tests can fake them (v0.4.17
//! spec §3.2 C5). The product always uses `Imm32Reader`; a test installs a
//! fake for its own thread with `override_ime_reader_for_test`.

use std::cell::RefCell;
use std::marker::PhantomData;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::Ime::{
    GCS_COMPATTR, GCS_COMPCLAUSE, GCS_COMPSTR, GCS_CURSORPOS, GCS_RESULTSTR,
    ImmGetCompositionStringW, ImmGetContext, ImmReleaseContext,
};

/// Which composition string to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImeStringKind {
    /// `GCS_COMPSTR`: the in-progress preedit.
    Composition,
    /// `GCS_RESULTSTR`: the committed text.
    Result,
}

pub trait ImeReader {
    /// UTF-16 units; `None` when empty or the IME context is unavailable.
    fn composition_string(&self, hwnd: HWND, kind: ImeStringKind) -> Option<Vec<u16>>;
    /// `GCS_COMPATTR` bytes; empty when unavailable.
    fn composition_attrs(&self, hwnd: HWND) -> Vec<u8>;
    /// `GCS_COMPCLAUSE` offsets; empty when unavailable.
    fn composition_clauses(&self, hwnd: HWND) -> Vec<u32>;
    /// Low word of `GCS_CURSORPOS`; 0 when unavailable.
    fn cursor_wchar(&self, hwnd: HWND) -> usize;
}

/// The real IMM32 reader.
pub(super) struct Imm32Reader;

impl ImeReader for Imm32Reader {
    fn composition_string(&self, hwnd: HWND, kind: ImeStringKind) -> Option<Vec<u16>> {
        let kind = match kind {
            ImeStringKind::Composition => GCS_COMPSTR,
            ImeStringKind::Result => GCS_RESULTSTR,
        };
        unsafe {
            let himc = ImmGetContext(hwnd);
            if himc.is_invalid() {
                return None;
            }
            let bytes = ImmGetCompositionStringW(himc, kind, None, 0);
            if bytes <= 0 {
                let _ = ImmReleaseContext(hwnd, himc);
                return None;
            }
            let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
            let copied = ImmGetCompositionStringW(
                himc,
                kind,
                Some(buf.as_mut_ptr() as *mut _),
                bytes as u32,
            );
            let _ = ImmReleaseContext(hwnd, himc);
            if copied <= 0 {
                return None;
            }
            let wchars = (copied as usize / 2).min(buf.len());
            buf.truncate(wchars);
            Some(buf)
        }
    }

    fn composition_attrs(&self, hwnd: HWND) -> Vec<u8> {
        unsafe {
            let himc = ImmGetContext(hwnd);
            if himc.is_invalid() {
                return Vec::new();
            }
            let bytes = ImmGetCompositionStringW(himc, GCS_COMPATTR, None, 0);
            if bytes <= 0 {
                let _ = ImmReleaseContext(hwnd, himc);
                return Vec::new();
            }
            let mut buf = vec![0u8; bytes as usize];
            let copied = ImmGetCompositionStringW(
                himc,
                GCS_COMPATTR,
                Some(buf.as_mut_ptr() as *mut _),
                bytes as u32,
            );
            let _ = ImmReleaseContext(hwnd, himc);
            if copied <= 0 {
                return Vec::new();
            }
            buf.truncate((copied as usize).min(buf.len()));
            buf
        }
    }

    fn composition_clauses(&self, hwnd: HWND) -> Vec<u32> {
        unsafe {
            let himc = ImmGetContext(hwnd);
            if himc.is_invalid() {
                return Vec::new();
            }
            let bytes = ImmGetCompositionStringW(himc, GCS_COMPCLAUSE, None, 0);
            if bytes <= 0 {
                let _ = ImmReleaseContext(hwnd, himc);
                return Vec::new();
            }
            let mut buf = vec![0u8; bytes as usize];
            let copied = ImmGetCompositionStringW(
                himc,
                GCS_COMPCLAUSE,
                Some(buf.as_mut_ptr() as *mut _),
                bytes as u32,
            );
            let _ = ImmReleaseContext(hwnd, himc);
            if copied <= 0 {
                return Vec::new();
            }
            buf.truncate((copied as usize).min(buf.len()));
            crate::composition::clause_bytes_to_offsets(&buf)
        }
    }

    fn cursor_wchar(&self, hwnd: HWND) -> usize {
        unsafe {
            let himc = ImmGetContext(hwnd);
            if himc.is_invalid() {
                return 0;
            }
            let raw = ImmGetCompositionStringW(himc, GCS_CURSORPOS, None, 0);
            let _ = ImmReleaseContext(hwnd, himc);
            if raw < 0 { 0 } else { (raw & 0xFFFF) as usize }
        }
    }
}

thread_local! {
    static OVERRIDE: RefCell<Option<Box<dyn ImeReader>>> = const { RefCell::new(None) };
}

/// Run `f` with this thread's reader (the test override, else IMM32).
pub(super) fn with_reader<R>(f: impl FnOnce(&dyn ImeReader) -> R) -> R {
    OVERRIDE.with(|slot| match slot.borrow().as_deref() {
        Some(reader) => f(reader),
        None => f(&Imm32Reader),
    })
}

/// Removes the override installed by `override_ime_reader_for_test` on drop.
#[doc(hidden)]
pub struct ImeReaderGuard {
    _thread_bound: PhantomData<*const ()>,
}

/// Test-only: make this thread's `wnd_proc` read IME strings from `reader`.
#[doc(hidden)]
pub fn override_ime_reader_for_test(reader: Box<dyn ImeReader>) -> ImeReaderGuard {
    OVERRIDE.with(|slot| *slot.borrow_mut() = Some(reader));
    ImeReaderGuard {
        _thread_bound: PhantomData,
    }
}

impl Drop for ImeReaderGuard {
    fn drop(&mut self) {
        OVERRIDE.with(|slot| *slot.borrow_mut() = None);
    }
}
