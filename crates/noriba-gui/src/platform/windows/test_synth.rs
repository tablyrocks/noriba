//! v0.4.17 test seams for synthesizing OS messages through the real
//! `wnd_proc` (spec §3.2 C3 / C9, §3.3). Test-only: nothing in the product
//! calls into this module. Kept in the lib (not a shared `tests/` module) so
//! helpers a test binary does not use raise no `dead_code` warnings.

use std::mem::size_of;
use std::path::PathBuf;
use std::ptr::NonNull;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GMEM_ZEROINIT, GlobalAlloc, GlobalLock, GlobalUnlock,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MAPVK_VK_TO_VSC, MapVirtualKeyW, SetKeyboardState, VK_CONTROL, VK_LCONTROL, VK_LMENU,
    VK_LSHIFT, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::Shell::DROPFILES;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, PostMessageW,
    SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SendMessageW, ShowWindow, TranslateMessage, WM_CHAR,
    WM_DROPFILES, WM_KEYDOWN, WM_KEYUP, WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WM_SYSCHAR, WM_SYSKEYDOWN,
};

use super::ime_reader::{ImeReader, ImeStringKind};
use super::input::{MOD_ALT, MOD_CTRL, MOD_SHIFT, MouseButton};
use super::wnd_proc::{handler_installed, register_handler, unregister_handler};
use super::{Window, WindowHandler};

/// Owns a test window and the handler registered for it on this thread.
/// Messages go through `send` / `pump` (`&mut self`) and state through
/// `handler` / `handler_mut`, so a handler borrow can never overlap the
/// `&mut H` that `wnd_proc` creates while a message is dispatched.
/// The longest one `pump` / `pump_all` call dispatches messages for. Far
/// more than a queue that does run dry needs (a few milliseconds).
const PUMP_BUDGET: std::time::Duration = std::time::Duration::from_millis(250);

pub struct HandlerHarness<H: WindowHandler> {
    window: Window,
    handler: NonNull<H>,
}

/// Register `handler` for `window` on this thread without a message loop or
/// tick threads. Panics if this thread already has a handler.
pub fn install_handler_for_test<H: WindowHandler>(window: Window, handler: H) -> HandlerHarness<H> {
    assert!(
        !handler_installed(),
        "one HandlerHarness per thread: the handler slot is thread-local"
    );
    let handler = NonNull::from(Box::leak(Box::new(handler)));
    register_handler::<H>(window.hwnd(), handler.as_ptr());
    HandlerHarness { window, handler }
}

impl<H: WindowHandler> HandlerHarness<H> {
    pub fn hwnd(&self) -> HWND {
        self.window.hwnd()
    }

    pub fn window(&self) -> Window {
        self.window
    }

    pub fn handler(&self) -> &H {
        // SAFETY: the box is alive until Drop, and `&self` excludes `send`.
        unsafe { self.handler.as_ref() }
    }

    pub fn handler_mut(&mut self) -> &mut H {
        // SAFETY: as `handler`; `&mut self` excludes any other borrow.
        unsafe { self.handler.as_mut() }
    }

    /// Synchronous same-thread `SendMessageW`; returns the `LRESULT`.
    pub fn send(&mut self, msg: u32, wparam: usize, lparam: isize) -> isize {
        self.send_to(self.hwnd(), msg, wparam, lparam)
    }

    /// `send` while every handler call is suspended (`with_handler_suspended`).
    pub fn send_with_handler_suspended(&mut self, msg: u32, wparam: usize, lparam: isize) -> isize {
        super::wnd_proc::with_handler_suspended(|| self.send(msg, wparam, lparam))
    }

    /// `send` to another window of this thread, e.g. a native modal window
    /// (v0.4.19), whose input reaches the same handler.
    pub fn send_to(&mut self, hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
        unsafe { SendMessageW(hwnd, msg, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
    }

    /// Dispatch every message queued for this window. Filtered by hwnd, so a
    /// thread `WM_QUIT` left by an earlier `DestroyWindow` (`WM_DESTROY` ->
    /// `PostQuitMessage`) is never taken.
    ///
    /// Bounded by `PUMP_BUDGET`, like `pump_all`.
    pub fn pump(&mut self) {
        let mut msg = MSG::default();
        let end = std::time::Instant::now() + PUMP_BUDGET;
        unsafe {
            while PeekMessageW(&mut msg, Some(self.hwnd()), 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
                if std::time::Instant::now() >= end {
                    break;
                }
            }
        }
    }

    /// Unregister the handler and hand it back WITHOUT destroying the
    /// window, the way `main` ends: the event loop returns on `WM_QUIT`
    /// with the main window still alive and drops the `Runner`.
    pub fn into_handler(self) -> H {
        let hwnd = self.hwnd();
        unregister_handler(hwnd);
        let handler = self.handler;
        std::mem::forget(self);
        // SAFETY: allocated by Box::leak in install_handler_for_test, no
        // longer reachable from wnd_proc after unregister_handler, and
        // `self` was forgotten so `Drop` cannot free it again.
        *unsafe { Box::from_raw(handler.as_ptr()) }
    }

    /// Dispatch every message of this thread, including those for windows
    /// WebView2 creates on it, but never `WM_QUIT` (left by an earlier
    /// `DestroyWindow`; taking it would end nothing and lose it).
    ///
    /// Bounded by `PUMP_BUDGET`: a source that posts faster than its
    /// messages are handled (a tick whose frame waits for the display in
    /// `Present`) never runs dry, and a caller that waits with a deadline
    /// would never get to check it (#389: a test binary ran for hours).
    /// A caller that needs more calls again, as every waiting loop does.
    pub fn pump_all(&mut self) {
        use windows::Win32::UI::WindowsAndMessaging::WM_QUIT;
        let mut msg = MSG::default();
        let end = std::time::Instant::now() + PUMP_BUDGET;
        unsafe {
            'ranges: for (lo, hi) in [(0, WM_QUIT - 1), (WM_QUIT + 1, u32::MAX)] {
                while PeekMessageW(&mut msg, None, lo, hi, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                    if std::time::Instant::now() >= end {
                        break 'ranges;
                    }
                }
            }
        }
    }

    /// `WM_KEYDOWN` (repeat count 1). Modifiers come from `KeyState`.
    pub fn key_down(&mut self, vk: u32) {
        self.send(WM_KEYDOWN, vk as usize, 1);
    }

    /// `WM_KEYDOWN` carrying `repeat` in lParam bits 0-15, as Windows
    /// coalesces auto-repeats the message queue could not deliver in time.
    pub fn key_down_repeat(&mut self, vk: u32, repeat: u16) {
        self.send(WM_KEYDOWN, vk as usize, repeat as isize);
    }

    /// Post a `WM_KEYDOWN` (with its scan code) and pump, so
    /// `TranslateMessage` derives the `WM_CHAR` from the real keyboard
    /// layout as for a physical key press. Set modifiers with `KeyState`
    /// first.
    pub fn post_key_down(&mut self, vk: u32) {
        let scan = unsafe { MapVirtualKeyW(vk, MAPVK_VK_TO_VSC) } as isize;
        let lparam = 1isize | (scan << 16);
        unsafe {
            PostMessageW(
                Some(self.hwnd()),
                WM_KEYDOWN,
                WPARAM(vk as usize),
                LPARAM(lparam),
            )
            .expect("PostMessageW");
        }
        self.pump();
    }

    /// `WM_SYSKEYDOWN`; `alt` sets the lParam context bit (bit 29).
    pub fn sys_key_down(&mut self, vk: u32, alt: bool) {
        let lparam = 1isize | if alt { 1 << 29 } else { 0 };
        self.send(WM_SYSKEYDOWN, vk as usize, lparam);
    }

    /// Post an Alt-held `WM_SYSKEYDOWN` (with its scan code) and pump, so
    /// `TranslateMessage` derives the `WM_SYSCHAR` from the real keyboard
    /// layout. Set Alt down with `KeyState` first. Navigation keys get the
    /// extended-key bit, as the dedicated arrow / Home / ... keys do.
    pub fn post_sys_key_down(&mut self, vk: u32) {
        let extended = matches!(vk, 0x21..=0x28 | 0x2D | 0x2E);
        self.post_sys_key_down_with(self.hwnd(), vk, extended);
    }

    /// `post_sys_key_down` for another window of this thread (a native
    /// modal window).
    pub fn post_sys_key_down_to(&mut self, hwnd: HWND, vk: u32) {
        let extended = matches!(vk, 0x21..=0x28 | 0x2D | 0x2E);
        self.post_sys_key_down_with(hwnd, vk, extended);
    }

    /// `post_sys_key_down_to` with an explicit extended-key bit (lParam bit
    /// 24); `false` for a navigation VK is the numpad key with NumLock off.
    pub fn post_sys_key_down_with(&mut self, hwnd: HWND, vk: u32, extended: bool) {
        let scan = unsafe { MapVirtualKeyW(vk, MAPVK_VK_TO_VSC) } as isize;
        let lparam = 1isize | (scan << 16) | (isize::from(extended) << 24) | (1 << 29);
        unsafe {
            PostMessageW(
                Some(hwnd),
                WM_SYSKEYDOWN,
                WPARAM(vk as usize),
                LPARAM(lparam),
            )
            .expect("PostMessageW");
        }
        let mut msg = MSG::default();
        unsafe {
            while PeekMessageW(&mut msg, Some(hwnd), 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    /// `WM_SYSCHAR`, as `TranslateMessage` delivers for an Alt+key.
    pub fn sys_char(&mut self, unit: u16) {
        self.sys_char_to(self.hwnd(), unit);
    }

    /// `sys_char` for another window of this thread (a native modal window).
    pub fn sys_char_to(&mut self, hwnd: HWND, unit: u16) {
        self.send_to(hwnd, WM_SYSCHAR, unit as usize, 1 | (1 << 29));
    }

    pub fn key_up(&mut self, vk: u32) {
        self.send(WM_KEYUP, vk as usize, (1 << 30) | (1 << 31) | 1);
    }

    pub fn char(&mut self, unit: u16) {
        self.send(WM_CHAR, unit as usize, 1);
    }

    /// `WM_CHAR` carrying `repeat` in lParam bits 0-15 (`TranslateMessage`
    /// copies the keydown's repeat count).
    pub fn char_repeat(&mut self, unit: u16, repeat: u16) {
        self.send(WM_CHAR, unit as usize, repeat as isize);
    }

    /// One `WM_CHAR` per UTF-16 unit, as `TranslateMessage` would deliver.
    pub fn text(&mut self, s: &str) {
        for unit in s.encode_utf16() {
            self.char(unit);
        }
    }
}

impl<H: WindowHandler> Drop for HandlerHarness<H> {
    fn drop(&mut self) {
        let hwnd = self.hwnd();
        unregister_handler(hwnd);
        // SAFETY: allocated by Box::leak in install_handler_for_test, and no
        // longer reachable from wnd_proc after unregister_handler.
        drop(unsafe { Box::from_raw(self.handler.as_ptr()) });
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

/// Sets this thread's keyboard state so `GetKeyState` (read by
/// `modifiers()`) reports `mods`; resets every key on drop.
pub struct KeyState(());

impl KeyState {
    pub fn set(mods: u32) -> Self {
        let mut keys = [0u8; 256];
        let down = |keys: &mut [u8; 256], vks: &[u16]| {
            for vk in vks {
                keys[*vk as usize] = 0x80;
            }
        };
        if mods & MOD_CTRL != 0 {
            down(&mut keys, &[VK_CONTROL.0, VK_LCONTROL.0]);
        }
        if mods & MOD_SHIFT != 0 {
            down(&mut keys, &[VK_SHIFT.0, VK_LSHIFT.0]);
        }
        if mods & MOD_ALT != 0 {
            down(&mut keys, &[VK_MENU.0, VK_LMENU.0]);
        }
        unsafe {
            let _ = SetKeyboardState(&keys);
        }
        KeyState(())
    }
}

impl Drop for KeyState {
    fn drop(&mut self) {
        unsafe {
            let _ = SetKeyboardState(&[0u8; 256]);
        }
    }
}

/// `MAKELPARAM(x, y)` with each coordinate as a signed 16-bit word.
pub fn make_lparam(x: i32, y: i32) -> isize {
    (((y as i16 as u16 as u32) << 16) | (x as i16 as u16 as u32)) as i32 as isize
}

impl<H: WindowHandler> HandlerHarness<H> {
    /// Minimize without activating (the OS sends `WM_SIZE(SIZE_MINIMIZED)`
    /// synchronously). Makes the window visible, minimized.
    pub fn minimize_no_activate(&mut self) {
        unsafe {
            let _ = ShowWindow(self.hwnd(), SW_SHOWMINNOACTIVE);
        }
    }

    /// Restore to a normal shown window without activating it.
    pub fn restore_no_activate(&mut self) {
        unsafe {
            let _ = ShowWindow(self.hwnd(), SW_SHOWNOACTIVATE);
        }
    }

    /// A mouse button / move message at client `(x, y)`; `mk` = `MK_*` bits.
    pub fn mouse(&mut self, msg: u32, x: i32, y: i32, mk: u32) {
        self.mouse_to(self.hwnd(), msg, x, y, mk);
    }

    /// `mouse` at client `(x, y)` of `hwnd`.
    pub fn mouse_to(&mut self, hwnd: HWND, msg: u32, x: i32, y: i32, mk: u32) {
        self.send_to(hwnd, msg, mk as usize, make_lparam(x, y));
    }

    /// `WM_MOUSEWHEEL` at client `(x, y)`: lParam carries screen coordinates.
    pub fn wheel(&mut self, delta: i16, client_x: i32, client_y: i32, mk: u32) {
        self.wheel_to(self.hwnd(), delta, client_x, client_y, mk);
    }

    /// `wheel` at client `(x, y)` of `hwnd`.
    pub fn wheel_to(&mut self, hwnd: HWND, delta: i16, client_x: i32, client_y: i32, mk: u32) {
        let mut pt = POINT {
            x: client_x,
            y: client_y,
        };
        unsafe {
            let _ = ClientToScreen(hwnd, &mut pt);
        }
        let wparam = ((delta as u16 as usize) << 16) | (mk as usize & 0xFFFF);
        self.send_to(hwnd, WM_MOUSEWHEEL, wparam, make_lparam(pt.x, pt.y));
    }

    /// #230: `WM_MOUSEHWHEEL` at client `(x, y)`: lParam carries screen
    /// coordinates, like `WM_MOUSEWHEEL`.
    pub fn hwheel(&mut self, delta: i16, client_x: i32, client_y: i32) {
        self.hwheel_to(self.hwnd(), delta, client_x, client_y);
    }

    /// `hwheel` at client `(x, y)` of `hwnd`.
    pub fn hwheel_to(&mut self, hwnd: HWND, delta: i16, client_x: i32, client_y: i32) {
        let mut pt = POINT {
            x: client_x,
            y: client_y,
        };
        unsafe {
            let _ = ClientToScreen(hwnd, &mut pt);
        }
        let wparam = (delta as u16 as usize) << 16;
        self.send_to(hwnd, WM_MOUSEHWHEEL, wparam, make_lparam(pt.x, pt.y));
    }

    /// Build an HDROP (`DROPFILES` + NUL-separated UTF-16 paths) and send
    /// `WM_DROPFILES`. Ownership passes to `wnd_proc`, whose `DragFinish`
    /// frees it, so the handle is never returned.
    pub fn drop_files(&mut self, paths: &[&str], pt: (i32, i32)) {
        let mut wide: Vec<u16> = Vec::new();
        for p in paths {
            wide.extend(p.encode_utf16());
            wide.push(0);
        }
        wide.push(0);
        let header = size_of::<DROPFILES>();
        unsafe {
            let hglobal = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, header + wide.len() * 2)
                .expect("GlobalAlloc for DROPFILES");
            let base = GlobalLock(hglobal) as *mut u8;
            assert!(!base.is_null(), "GlobalLock");
            let df = base as *mut DROPFILES;
            (*df).pFiles = header as u32;
            (*df).pt = POINT { x: pt.0, y: pt.1 };
            (*df).fNC = false.into();
            (*df).fWide = true.into();
            std::ptr::copy_nonoverlapping(wide.as_ptr(), base.add(header) as *mut u16, wide.len());
            let _ = GlobalUnlock(hglobal);
            self.send(WM_DROPFILES, hglobal.0 as usize, 0);
        }
    }
}

/// One `WindowHandler` call, as recorded by `RecordingHandler`.
#[derive(Debug, Clone, PartialEq)]
pub enum RecordedOp {
    Paint,
    KeyDown {
        vk: u32,
        mods: u32,
        repeat: u16,
    },
    /// `(unit, repeat)`.
    Char(u16, u16),
    Resize {
        w: u32,
        h: u32,
    },
    CloseRequest,
    BlinkTick,
    AnimTick,
    Deadline,
    Wheel {
        delta_raw: i32,
        x: i32,
        y: i32,
        mods: u32,
    },
    HWheel {
        delta_raw: i32,
        x: i32,
        y: i32,
    },
    MouseDown {
        button: MouseButton,
        x: i32,
        y: i32,
        mods: u32,
    },
    MouseMove {
        x: i32,
        y: i32,
        buttons: u32,
        mods: u32,
    },
    MouseUp {
        button: MouseButton,
        x: i32,
        y: i32,
    },
    DropFiles {
        paths: Vec<PathBuf>,
        x: i32,
        y: i32,
    },
    DpiChanged {
        scale: f32,
        rect: (i32, i32, i32, i32),
    },
    SettingsWheelChanged,
    ImeStart,
    ImeComposition {
        text: String,
        attrs: Vec<u8>,
        clauses: Vec<u32>,
        cursor_wchar: usize,
    },
    ImeResult(String),
    ImeEnd,
    ImeQueryPos,
    ImeQueryCharPos(u32),
    ImeDocumentFeed,
    Move {
        x: i32,
        y: i32,
    },
    SysKeyDown {
        vk: u32,
        mods: u32,
        repeat: u16,
    },
    SysChar(u16, u16),
    KeyUp(u32),
    Activate(bool),
    Minimize,
    Restore,
    PowerChange,
    OsAppearanceChanged,
}

/// Records every call; query answers come from the public fields.
#[derive(Default)]
pub struct RecordingHandler {
    pub ops: Vec<RecordedOp>,
    pub ime_pos: Option<(i32, i32)>,
    pub char_pos: Option<(i32, i32, i32, i32)>,
    pub doc_feed: Option<String>,
}

impl RecordingHandler {
    pub fn take(&mut self) -> Vec<RecordedOp> {
        std::mem::take(&mut self.ops)
    }

    /// `take` without the `ImeQueryPos` that every IME message triggers.
    pub fn take_without_queries(&mut self) -> Vec<RecordedOp> {
        let mut ops = self.take();
        ops.retain(|op| *op != RecordedOp::ImeQueryPos);
        ops
    }
}

impl WindowHandler for RecordingHandler {
    fn on_paint(&mut self) {
        self.ops.push(RecordedOp::Paint);
    }
    fn on_key_down(&mut self, vk: u32, mods: u32, repeat: u16) {
        self.ops.push(RecordedOp::KeyDown { vk, mods, repeat });
    }
    fn on_char(&mut self, ch: u16, repeat: u16) {
        self.ops.push(RecordedOp::Char(ch, repeat));
    }
    fn on_resize(&mut self, w: u32, h: u32) {
        self.ops.push(RecordedOp::Resize { w, h });
    }
    fn on_close_request(&mut self) {
        self.ops.push(RecordedOp::CloseRequest);
    }
    fn on_ime_query_pos(&mut self) -> Option<(i32, i32)> {
        self.ops.push(RecordedOp::ImeQueryPos);
        self.ime_pos
    }
    fn on_blink_tick(&mut self) {
        self.ops.push(RecordedOp::BlinkTick);
    }
    fn on_anim_tick(&mut self) {
        self.ops.push(RecordedOp::AnimTick);
    }
    fn on_deadline(&mut self) {
        self.ops.push(RecordedOp::Deadline);
    }
    fn on_os_appearance_changed(&mut self) {
        self.ops.push(RecordedOp::OsAppearanceChanged);
    }
    fn on_window_move(&mut self, x: i32, y: i32) {
        self.ops.push(RecordedOp::Move { x, y });
    }
    fn on_wheel(&mut self, delta_raw: i32, x: i32, y: i32, mods: u32) {
        self.ops.push(RecordedOp::Wheel {
            delta_raw,
            x,
            y,
            mods,
        });
    }
    fn on_hwheel(&mut self, delta_raw: i32, x: i32, y: i32) {
        self.ops.push(RecordedOp::HWheel { delta_raw, x, y });
    }
    fn on_mouse_down(&mut self, button: MouseButton, x: i32, y: i32, mods: u32) {
        self.ops.push(RecordedOp::MouseDown { button, x, y, mods });
    }
    fn on_mouse_move(&mut self, x: i32, y: i32, buttons: u32, mods: u32) {
        self.ops.push(RecordedOp::MouseMove {
            x,
            y,
            buttons,
            mods,
        });
    }
    fn on_mouse_up(&mut self, button: MouseButton, x: i32, y: i32) {
        self.ops.push(RecordedOp::MouseUp { button, x, y });
    }
    fn on_drop_files(&mut self, paths: Vec<PathBuf>, x: i32, y: i32) {
        self.ops.push(RecordedOp::DropFiles { paths, x, y });
    }
    fn on_dpi_changed(&mut self, scale: f32, rect: (i32, i32, i32, i32)) {
        self.ops.push(RecordedOp::DpiChanged { scale, rect });
    }
    fn on_settings_wheel_changed(&mut self) {
        self.ops.push(RecordedOp::SettingsWheelChanged);
    }
    fn on_ime_start(&mut self) {
        self.ops.push(RecordedOp::ImeStart);
    }
    fn on_widget_ime_composition(
        &mut self,
        text: String,
        attrs: Vec<u8>,
        clauses: Vec<u32>,
        cursor_wchar: usize,
    ) {
        self.ops.push(RecordedOp::ImeComposition {
            text,
            attrs,
            clauses,
            cursor_wchar,
        });
    }
    fn on_ime_result(&mut self, text: String) {
        self.ops.push(RecordedOp::ImeResult(text));
    }
    fn on_ime_end(&mut self) {
        self.ops.push(RecordedOp::ImeEnd);
    }
    fn on_ime_query_char_pos(&mut self, char_pos: u32) -> Option<(i32, i32, i32, i32)> {
        self.ops.push(RecordedOp::ImeQueryCharPos(char_pos));
        self.char_pos
    }
    fn on_ime_document_feed(&mut self) -> Option<String> {
        self.ops.push(RecordedOp::ImeDocumentFeed);
        self.doc_feed.clone()
    }
    fn on_sys_key_down(&mut self, vk: u32, mods: u32, repeat: u16) {
        self.ops.push(RecordedOp::SysKeyDown { vk, mods, repeat });
    }
    fn on_sys_char(&mut self, ch: u16, repeat: u16) {
        self.ops.push(RecordedOp::SysChar(ch, repeat));
    }
    fn on_key_up(&mut self, vk: u32) {
        self.ops.push(RecordedOp::KeyUp(vk));
    }
    fn on_activate(&mut self, active: bool) {
        self.ops.push(RecordedOp::Activate(active));
    }
    fn on_minimize(&mut self) {
        self.ops.push(RecordedOp::Minimize);
    }
    fn on_restore(&mut self) {
        self.ops.push(RecordedOp::Restore);
    }
    fn on_power_change(&mut self) {
        self.ops.push(RecordedOp::PowerChange);
    }
}

/// An `ImeReader` that answers from its fields (an empty string reads as
/// `None`, like IMM32 reporting zero bytes).
#[derive(Debug, Default, Clone)]
pub struct FakeImeReader {
    pub comp: Option<String>,
    pub result: Option<String>,
    pub attrs: Vec<u8>,
    pub clauses: Vec<u32>,
    pub cursor: usize,
}

impl ImeReader for FakeImeReader {
    fn composition_string(&self, _hwnd: HWND, kind: ImeStringKind) -> Option<Vec<u16>> {
        let s = match kind {
            ImeStringKind::Composition => self.comp.as_deref(),
            ImeStringKind::Result => self.result.as_deref(),
        }?;
        (!s.is_empty()).then(|| s.encode_utf16().collect())
    }
    fn composition_attrs(&self, _hwnd: HWND) -> Vec<u8> {
        self.attrs.clone()
    }
    fn composition_clauses(&self, _hwnd: HWND) -> Vec<u32> {
        self.clauses.clone()
    }
    fn cursor_wchar(&self, _hwnd: HWND) -> usize {
        self.cursor
    }
}

#[cfg(test)]
mod pump_tests {
    use super::*;
    use crate::platform::windows::timer::WM_NORIBA_ANIM_TICK;
    use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

    /// Posts the next tick from inside every tick: a queue that never runs dry.
    struct NeverDry {
        hwnd: HWND,
        ticks: u32,
    }

    impl WindowHandler for NeverDry {
        fn on_paint(&mut self) {}
        fn on_key_down(&mut self, _vk: u32, _mods: u32, _repeat: u16) {}
        fn on_char(&mut self, _ch: u16, _repeat: u16) {}
        fn on_resize(&mut self, _w: u32, _h: u32) {}
        fn on_close_request(&mut self) {}
        fn on_anim_tick(&mut self) {
            self.ticks += 1;
            unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_NORIBA_ANIM_TICK, WPARAM(0), LPARAM(0));
            }
        }
    }

    #[test]
    fn pumping_a_queue_that_never_runs_dry_returns() {
        // #389: the caller's deadline must get its turn.
        let window = Window::create_test_with_real_proc().unwrap();
        let hwnd = window.hwnd();
        let mut h = install_handler_for_test(window, NeverDry { hwnd, ticks: 0 });
        let started = std::time::Instant::now();
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_NORIBA_ANIM_TICK, WPARAM(0), LPARAM(0));
        }
        h.pump_all();
        assert!(h.handler().ticks > 0, "the tick never reached the handler");
        let ticks = h.handler().ticks;
        h.pump();
        assert!(h.handler().ticks > ticks, "the second pump handled nothing");
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "the pumps took {:?}",
            started.elapsed()
        );
    }
}
