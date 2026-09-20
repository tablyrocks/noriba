use std::cell::RefCell;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Condvar, Mutex};
use std::thread;
use std::time::Duration;

use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, InvalidateRect, ScreenToClient, ValidateRect};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemServices::{
    MK_CONTROL, MK_LBUTTON, MK_MBUTTON, MK_RBUTTON, MK_SHIFT,
};
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::Ime::{
    CFS_POINT, COMPOSITIONFORM, GCS_COMPATTR, GCS_COMPSTR, GCS_CURSORPOS, GCS_RESULTSTR,
    IME_COMPOSITION_STRING, IMECHARPOSITION, IMR_DOCUMENTFEED, IMR_QUERYCHARPOSITION,
    ImmGetCompositionStringW, ImmGetContext, ImmReleaseContext, ImmSetCompositionWindow,
    RECONVERTSTRING,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::Shell::{
    DragAcceptFiles, DragFinish, DragQueryFileW, DragQueryPoint, HDROP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DispatchMessageW,
    FLASHW_TIMERNOFG, FLASHW_TRAY, FLASHWINFO, FlashWindowEx, GWLP_USERDATA, GetForegroundWindow,
    GetMessageW, GetSystemMetrics, GetWindowLongPtrW, HICON, HWND_TOP, ICON_BIG, ICON_SMALL,
    IDC_ARROW, IMAGE_ICON, IsIconic, KillTimer, LR_DEFAULTCOLOR, LoadCursorW, LoadImageW, MB_OK,
    MSG, PostQuitMessage, RegisterClassW, SC_KEYMENU, SM_CXICON, SM_CXSMICON, SM_CYICON,
    SM_CYSMICON, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_APP, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_DROPFILES, WM_IME_COMPOSITION,
    WM_IME_ENDCOMPOSITION, WM_IME_REQUEST, WM_IME_STARTCOMPOSITION, WM_KEYDOWN, WM_KEYUP,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_MOVE, WM_PAINT, WM_SETICON,
    WM_SETTINGCHANGE, WM_SIZE, WM_SYSCOMMAND, WM_SYSKEYDOWN, WM_TIMER, WNDCLASSW, WS_CAPTION,
    WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_THICKFRAME,
};
use windows::core::{PCWSTR, w};

use crate::dispatch::WidgetHitReport;
pub use crate::widget_id::WidgetId;

/// Default window size at first open — 1280 DIPs wide × 800 tall. Task 5
/// (FIRST LIGHT) fixed value; user is free to resize afterwards.
pub const INITIAL_CLIENT_SIZE: (u32, u32) = (1280, 800);

/// Persisted window geometry restored at startup by [`Window::create`].
///
/// Constructed by the caller from whatever persistence layer holds the last
/// saved state; `window.rs` does not depend on `noriba-config` types directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PersistedWindow {
    pub normal_x: i32,
    pub normal_y: i32,
    pub normal_width: i32,
    pub normal_height: i32,
    pub maximized: bool,
}

/// Convert a device-independent pixel value to physical pixels using the given DPI scale.
pub fn dip_to_px(dip: f32, dpi_scale: f32) -> i32 {
    (dip * dpi_scale).round() as i32
}

#[derive(Debug, thiserror::Error)]
pub enum WindowError {
    #[error("failed to register window class: {0}")]
    Class(String),
    #[error("failed to create window: {0}")]
    Create(String),
}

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

pub trait WindowHandler {
    fn on_paint(&mut self);
    fn on_key_down(&mut self, vk: u32, mods: u32);
    fn on_char(&mut self, ch: u16);
    fn on_resize(&mut self, w: u32, h: u32);
    /// `WM_CLOSE` was received. The handler decides whether to actually
    /// quit (flush + `PostQuitMessage`) or push a confirmation modal —
    /// wnd_proc no longer quits unilaterally (see the `WM_CLOSE` arm).
    fn on_close_request(&mut self);
    /// Return the position where the IME composition window should
    /// anchor, in **physical** client-area pixels — IMM32's
    /// `CFS_POINT` is not DPI-aware and expects physical, as does the
    /// `ClientToScreen` the wnd_proc applies on top. `None` lets the OS
    /// pick a (usually poor) default. Called when a composition begins.
    fn on_ime_query_pos(&mut self) -> Option<(i32, i32)> {
        None
    }
    /// Fires periodically (see `BLINK_INTERVAL_MS`) so handlers can toggle
    /// their cursor blink phase and invalidate the window. Default impl is a
    /// no-op so handlers that don't care about blinking (headless tests,
    /// early smoke bring-ups) don't have to implement it.
    fn on_blink_tick(&mut self) {}
    /// Called from the wnd_proc's WM_NORIBA_ANIM_TICK arm. The
    /// implementer should advance its `AnimationState`, then request a
    /// repaint (typically via `InvalidateRect`). Called at most every
    /// 16ms while any animation is active. Default impl is a no-op so
    /// handlers that don't care about animation (headless tests, early
    /// smoke bring-ups) don't have to implement it.
    fn on_anim_tick(&mut self) {}
    /// The window moved (`WM_MOVE`). `x`/`y` are the client-area's top-left
    /// corner in screen coordinates. Default no-op keeps handlers that
    /// don't persist window position (headless tests, early smoke
    /// bring-ups) tidy.
    fn on_window_move(&mut self, _x: i32, _y: i32) {}
    /// Mouse-wheel spin at client-area pixel `(x, y)` with `mods`.
    /// `delta_raw` is the raw signed 16-bit `WM_MOUSEWHEEL` delta —
    /// positive when the wheel is rolled *away* from the user. The
    /// accumulator on the App side (`wheel::accumulate_wheel`) is
    /// responsible for turning small (`< WHEEL_DELTA`) deltas from
    /// Precision Touchpads into whole notches over time. `mods` uses
    /// the same `MOD_*` bitfield as `on_key_down`.
    fn on_wheel(&mut self, _delta_raw: i32, _x: i32, _y: i32, _mods: u32) {}
    /// A mouse button went down at client-area pixel `(x, y)`. `mods` is
    /// the same `MOD_CTRL` / `MOD_ALT` / `MOD_SHIFT` bitfield that
    /// `on_key_down` receives. Default no-op keeps handlers that ignore
    /// the mouse (headless tests, early smoke bring-ups) tidy.
    fn on_mouse_down(&mut self, _button: MouseButton, _x: i32, _y: i32, _mods: u32) {}
    /// The cursor moved to client-area pixel `(x, y)`. `buttons` is a
    /// `MB_LEFT | MB_RIGHT | MB_MIDDLE` bitmask; `mods` is the same
    /// `MOD_*` bitfield as `on_key_down`.
    fn on_mouse_move(&mut self, _x: i32, _y: i32, _buttons: u32, _mods: u32) {}
    /// A mouse button was released at client-area pixel `(x, y)`.
    fn on_mouse_up(&mut self, _button: MouseButton, _x: i32, _y: i32) {}
    /// A file drop landed on the window. `paths` is every path the
    /// user dragged (usually 1, sometimes many). `(x, y)` is the drop
    /// point in **client-area pixels** — same coord space as
    /// `on_mouse_down`. Handlers decide whether the location is
    /// meaningful (main terminal body? sidebar?) and act accordingly.
    /// Default no-op so headless tests / gallery bin can ignore.
    fn on_drop_files(&mut self, _paths: Vec<PathBuf>, _x: i32, _y: i32) {}
    /// A widget-tree hit-test resolved a click to a specific widget.
    /// Default no-op: `Runner` currently performs the hit-test →
    /// `widget_id_to_action` → `App::dispatch` chain itself inside
    /// `on_mouse_down` (P3 Task 7) rather than through this path, so
    /// nothing constructs `DispatchOp::WidgetClick` yet. Declared now so
    /// a later task can route through the dispatcher without another
    /// trait-wide signature change.
    fn on_widget_click(&mut self, _hit: WidgetHitReport) {}
    /// A Per-Monitor-DPI-aware window has been dragged onto a monitor with
    /// a different scale factor (or the user changed the current
    /// monitor's DPI in Settings). `scale` is the new scale relative to
    /// 96 DPI (1.0 = 100%, 1.5 = 150%, 2.0 = 200%). `suggested_rect` is
    /// the `(left, top, right, bottom)` window rect the OS wants us to
    /// snap to — the message loop has already applied it via
    /// `SetWindowPos`, so most handlers only need `scale` to rebuild
    /// their text metrics; the rect is surfaced for handlers that want
    /// to override that positioning. Default no-op keeps DPI-oblivious
    /// handlers tidy.
    fn on_dpi_changed(&mut self, _scale: f32, _suggested_rect: (i32, i32, i32, i32)) {}
    /// Fires when Windows broadcasts `WM_SETTINGCHANGE` for
    /// `SPI_SETWHEELSCROLLLINES` (`0x0069`) — the user changed "Roll
    /// the mouse wheel to scroll" in Settings. Handlers should re-read
    /// `wheel_scroll_lines()` and refresh any cache. Default no-op
    /// keeps handlers that don't cache the setting tidy.
    fn on_settings_wheel_changed(&mut self) {}
    /// Fires once when the IME begins a new composition. Handlers use
    /// this to reset their composition state to `Some(...)` in
    /// preparation for the first `on_ime_composition` update. Default
    /// no-op so tests / headless bring-ups can ignore.
    fn on_ime_start(&mut self) {}
    /// Fires on every `WM_IME_COMPOSITION` message that carries
    /// `GCS_COMPSTR`. `text` is the current preedit string, `attrs` is
    /// the per-wchar `GCS_COMPATTR` bytes, `cursor_wchar` is the caret
    /// position within the composition (wchar units, low word of
    /// `GCS_CURSORPOS`). The handler replaces its composition state
    /// wholesale — the IME sends the full string every time.
    fn on_ime_composition(&mut self, _text: String, _attrs: Vec<u8>, _cursor_wchar: usize) {}
    /// Widget-scoped IME composition update. Called instead of
    /// `on_ime_composition` (superseded, kept only for the legacy
    /// `DispatchOp::ImeComposition` variant). The widget id is NOT
    /// carried on the wire — the wnd_proc has no notion of focus, so the
    /// handler resolves which widget is focused itself (spec §3.5,
    /// `AppState::focused_widget`) and routes the update there.
    fn on_widget_ime_composition(&mut self, _text: String, _attrs: Vec<u8>, _cursor_wchar: usize) {}
    /// Fires when `WM_IME_COMPOSITION` carries `GCS_RESULTSTR` — the
    /// user has committed. Handlers forward `text` to the shell (like
    /// WM_CHAR would) and clear their composition state.
    fn on_ime_result(&mut self, _text: String) {}
    /// Fires on `WM_IME_ENDCOMPOSITION`. Handlers clear composition
    /// state defensively (usually already `None` after `on_ime_result`
    /// but the IME can also cancel without committing, in which case
    /// this is the only chance to clean up).
    fn on_ime_end(&mut self) {}
    /// The IME asked for the pixel position of the character at
    /// `char_pos` inside the current composition (`IMR_QUERYCHARPOSITION`).
    /// Return `(x, y, cell_w, cell_h)` in **physical** client-area
    /// pixels (the IME reads them straight into a `RECT` it passes to
    /// `ClientToScreen`, neither of which is DPI-aware) — the
    /// composition string starts at the cursor cell, so
    /// `x = cursor_x + cell_w * char_pos`. Return `None` when no
    /// composition is active or the position is out of range; the
    /// `wnd_proc` will fall through to `DefWindowProc`.
    fn on_ime_query_char_pos(&mut self, _char_pos: u32) -> Option<(i32, i32, i32, i32)> {
        None
    }
    /// The IME asked for surrounding document context
    /// (`IMR_DOCUMENTFEED`, typically ATOK's 推測変換). Return the
    /// current-line context as UTF-8 or `None` to decline.
    fn on_ime_document_feed(&mut self) -> Option<String> {
        None
    }
    /// Task 14 (v0.3.6): WM_SYSKEYDOWN — Windows sends this instead of
    /// WM_KEYDOWN when Alt is held. Runner dispatches Alt-modified
    /// shortcuts through here so bare Alt+X reaches the shortcut table.
    /// Default no-op keeps existing implementors unaffected.
    fn on_sys_key_down(&mut self, _vk: u32, _mods: u32) {}
    /// Task 14 (v0.3.6): WM_KEYUP — the Alt+Tab-style project cycle
    /// (Ctrl+Shift+←/→) uses this to commit the MRU reorder when Ctrl
    /// is released. Only VK_CONTROL / VK_LCONTROL / VK_RCONTROL matter
    /// to the current caller; other releases can be ignored.
    /// Default no-op keeps existing implementors unaffected.
    fn on_key_up(&mut self, _vk: u32) {}
}

/// How often (ms) the blink tick fires. 400ms matches the DEC / xterm
/// convention and feels less busy than the Windows console's ~250ms default.
const BLINK_INTERVAL_MS: u32 = 400;

/// Custom Windows message posted from background threads (e.g. the PTY reader
/// thread) to nudge the main event loop into repainting. `PostMessage` is one
/// of the few Win32 APIs that is safe to call from any thread.
pub const WM_NORIBA_WAKE: u32 = WM_APP + 1;

/// Cursor blink tick, posted from a dedicated background thread. `SetTimer`
/// silently fails to deliver either WM_TIMER or its TIMERPROC callback in
/// this app on Windows 11 for reasons that are not reproducible in isolation
/// (both the message and the callback fire in a fresh Win32 sample). Routing
/// the tick through `PostMessage` — the same path the WakeFn already uses
/// successfully — sidesteps the problem completely.
pub const WM_NORIBA_BLINK: u32 = WM_APP + 2;

/// Animation tick, posted from a dedicated background thread while
/// `AnimationState::is_active()` returns true. Same PostMessage
/// pattern as WM_NORIBA_BLINK for the same reason (SetTimer has
/// been observed to silently drop callbacks on Win11). See
/// `crates/noriba-gui/src/animation.rs` for the state machine.
pub const WM_NORIBA_ANIM_TICK: u32 = WM_APP + 3;

/// Wake state for the animation tick thread. The thread spawned by
/// `run_event_loop` sleeps on the condvar until `awake` becomes true;
/// while awake it posts WM_NORIBA_ANIM_TICK every 16ms.
/// Runners set this via `set_anim_tick_awake` when their
/// `AnimationState::is_active()` transitions.
static ANIM_TICK_WAKE: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

/// Wake or park the animation tick thread. Called by a `WindowHandler`
/// (typically from `on_anim_tick` or wherever `AnimationState`
/// transitions) once P2+ starts driving real animations; unused in the
/// Phase 0 scaffold since `AnimationState::is_active()` always returns
/// `false`.
#[allow(dead_code)]
pub fn set_anim_tick_awake(awake: bool) {
    let (lock, cvar) = &ANIM_TICK_WAKE;
    let mut state = lock.lock().unwrap();
    *state = awake;
    if awake {
        cvar.notify_all();
    }
}

/// Body of the dedicated animation-tick thread spawned by
/// `run_event_loop`. Sleeps on `ANIM_TICK_WAKE` until woken, then posts
/// `WM_NORIBA_ANIM_TICK` every 16ms until put back to sleep.
fn anim_tick_thread_body(hwnd_isize: isize) {
    let (lock, cvar) = &ANIM_TICK_WAKE;
    loop {
        // Sleep until awake.
        {
            let state = lock.lock().unwrap();
            let _guard = cvar.wait_while(state, |awake| !*awake).unwrap();
        }
        // While awake: post WM_NORIBA_ANIM_TICK every 16ms.
        loop {
            thread::sleep(Duration::from_millis(16));
            let state = lock.lock().unwrap();
            if !*state {
                break; // back to outer sleep
            }
            drop(state);
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd_isize as *mut _)),
                    WM_NORIBA_ANIM_TICK,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
}

/// Timer id used for the `?2026` sync-output watchdog, passed to
/// `SetTimer` / `KillTimer` and compared against `wparam.0` in the
/// `WM_TIMER` arm of `wnd_proc`. NOTE: `SetTimer` has previously been
/// observed to silently fail to deliver `WM_TIMER` in this app on some
/// Windows 11 machines for reasons not reproducible in isolation (see
/// the `WM_NORIBA_BLINK` doc comment above, which routes around it via a
/// background-thread `PostMessage` instead). This watchdog uses
/// `SetTimer` anyway because a missed tick only delays the eventual
/// unblock (the next real PTY write still drives a repaint via
/// `WM_NORIBA_WAKE`) rather than losing state — confirm with a manual
/// smoke test that exercises a `?2026` block if you touch this path.
pub const WM_NORIBA_SYNC_TIMER_ID: usize = 1;

/// Arm the sync-watchdog timer so the next tick (50ms) re-invalidates the
/// window, giving `App::render` another chance to notice the 150ms
/// deadline has passed even if the child never sends the closing ESU.
pub fn arm_sync_watchdog(hwnd: HWND) {
    unsafe {
        let _ = SetTimer(Some(hwnd), WM_NORIBA_SYNC_TIMER_ID, 50, None);
    }
}

/// Cancel the sync-watchdog timer. Called once a paint actually succeeds
/// so the timer doesn't keep firing after the sync block has ended.
pub fn cancel_sync_watchdog(hwnd: HWND) {
    unsafe {
        let _ = KillTimer(Some(hwnd), WM_NORIBA_SYNC_TIMER_ID);
    }
}

/// Window style used by noriba's top-level window. Equivalent to
/// `WS_OVERLAPPEDWINDOW`: title bar, system menu, minimise/maximise
/// buttons, and a resize border so users can drag the edge. The P3
/// composition pipeline reflows sessions to fit their container on
/// every `WM_SIZE`, so window size is no longer derived from
/// `cols * cell * zoom`. Kept as a constant so both `CreateWindowExW`
/// and `AdjustWindowRectExForDpi` use identical style bits.
pub const FIXED_WINDOW_STYLE: WINDOW_STYLE = WINDOW_STYLE(
    WS_OVERLAPPED.0
        | WS_CAPTION.0
        | WS_SYSMENU.0
        | WS_MINIMIZEBOX.0
        | WS_MAXIMIZEBOX.0
        | WS_THICKFRAME.0,
);

/// Convert a desired *client area* size to the outer window rect Windows
/// wants for `CreateWindowExW` / `SetWindowPos`, accounting for the title
/// bar and (thin) borders our fixed-size style still carries. Kept as a
/// standalone function so `SetWindowPos` callers and `Window::create`
/// share the same arithmetic without duplicating the AdjustWindowRectEx
/// gymnastics.
///
/// The `bmenu` argument to AdjustWindowRectExForDpi is `false` because
/// noriba has no menu bar; passing `BOOL(0)` keeps the plumbing
/// windows-rs-version-agnostic (`false.into()` also works on 0.58.x).
pub fn adjust_client_to_outer(client_w: u32, client_h: u32, dpi: u32) -> (i32, i32) {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: client_w as i32,
        bottom: client_h as i32,
    };
    unsafe {
        let _ = AdjustWindowRectExForDpi(
            &mut rect,
            FIXED_WINDOW_STYLE,
            false,
            WINDOW_EX_STYLE(0),
            dpi,
        );
    }
    let outer_w = rect.right - rect.left;
    let outer_h = rect.bottom - rect.top;
    (outer_w.max(1), outer_h.max(1))
}

/// Read the user's "how many lines each wheel notch scrolls" setting
/// (`SPI_GETWHEELSCROLLLINES`, default 3). Returns 3 on failure so a
/// hostile shell environment can never leave scrolling silently dead.
/// When the OS reports `WHEEL_PAGESCROLL` (`u32::MAX`, meaning "scroll
/// a full page per notch"), clamp to `u32::MAX / 2` so downstream
/// `notches * lines` arithmetic cannot overflow — the caller then
/// treats the result as effectively "one screenful per notch".
pub fn wheel_scroll_lines() -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETWHEELSCROLLLINES, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    let mut lines: u32 = 3;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            Some(&mut lines as *mut u32 as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if ok.is_err() {
        return 3;
    }
    if lines == u32::MAX {
        return u32::MAX / 2;
    }
    lines.max(1)
}

#[derive(Debug, Clone, Copy)]
pub struct Window {
    hwnd: HWND,
}

impl Window {
    /// Create the terminal window sized so its *client area* is
    /// `client_w × client_h` pixels. The outer window rect is derived
    /// via `AdjustWindowRectExForDpi` so the title bar / borders don't
    /// eat into the grid.
    pub fn create(
        title: &str,
        client_w: u32,
        client_h: u32,
        restore: Option<PersistedWindow>,
    ) -> Result<Self, WindowError> {
        unsafe {
            let hinstance: HINSTANCE = GetModuleHandleW(None)
                .map_err(|e| WindowError::Class(e.to_string()))?
                .into();
            #[allow(clippy::manual_dangling_ptr)]
            let icon_big = LoadImageW(
                Some(hinstance),
                PCWSTR(1 as *const u16),
                IMAGE_ICON,
                GetSystemMetrics(SM_CXICON),
                GetSystemMetrics(SM_CYICON),
                LR_DEFAULTCOLOR,
            )
            .ok()
            .map(|h| HICON(h.0));
            #[allow(clippy::manual_dangling_ptr)]
            let icon_small = LoadImageW(
                Some(hinstance),
                PCWSTR(1 as *const u16),
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_DEFAULTCOLOR,
            )
            .ok()
            .map(|h| HICON(h.0));
            let class_name = w!("noribaWindowClass");
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinstance,
                lpszClassName: class_name,
                hCursor: LoadCursorW(None, IDC_ARROW)
                    .map_err(|e| WindowError::Class(e.to_string()))?,
                hIcon: icon_big.unwrap_or_default(),
                ..Default::default()
            };
            let atom = RegisterClassW(&wc);
            if atom == 0 {
                return Err(WindowError::Class("RegisterClassW returned 0".into()));
            }
            let title_wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();

            // The DPI at creation time isn't known before hwnd exists, so
            // start with 96 (100%) — the very first WM_DPICHANGED that
            // fires when the window is placed on a non-100% monitor will
            // trigger `App::rescale`, which re-runs the sizing math and
            // calls SetWindowPos to correct.
            let (outer_w, outer_h) = adjust_client_to_outer(client_w, client_h, 96);

            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class_name,
                PCWSTR(title_wide.as_ptr()),
                FIXED_WINDOW_STYLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                outer_w,
                outer_h,
                None,
                None,
                Some(hinstance),
                None,
            )
            .map_err(|e| WindowError::Create(e.to_string()))?;

            if let Some(hicon) = icon_big {
                let _ = SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(ICON_BIG as usize)),
                    Some(LPARAM(hicon.0 as isize)),
                );
            }
            if let Some(hicon) = icon_small {
                let _ = SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(ICON_SMALL as usize)),
                    Some(LPARAM(hicon.0 as isize)),
                );
            }

            // The window is created without WS_VISIBLE (FIXED_WINDOW_STYLE
            // doesn't include it), so it isn't on screen yet. Apply the
            // restored placement before ShowWindow to avoid a
            // "default rect -> jump to saved rect" flicker.
            let show_cmd = if let Some(pw) = restore {
                use std::mem::size_of;
                use windows::Win32::UI::WindowsAndMessaging::{
                    SW_SHOWMAXIMIZED, SetWindowPlacement, WINDOWPLACEMENT, WINDOWPLACEMENT_FLAGS,
                };

                let wp = WINDOWPLACEMENT {
                    length: size_of::<WINDOWPLACEMENT>() as u32,
                    flags: WINDOWPLACEMENT_FLAGS(0),
                    showCmd: if pw.maximized {
                        SW_SHOWMAXIMIZED.0 as u32
                    } else {
                        SW_SHOWNORMAL.0 as u32
                    },
                    ptMinPosition: POINT { x: -1, y: -1 },
                    ptMaxPosition: POINT { x: -1, y: -1 },
                    rcNormalPosition: RECT {
                        left: pw.normal_x,
                        top: pw.normal_y,
                        right: pw.normal_x + pw.normal_width,
                        bottom: pw.normal_y + pw.normal_height,
                    },
                };
                if let Err(e) = SetWindowPlacement(hwnd, &wp) {
                    tracing::warn!(
                        ?e,
                        "SetWindowPlacement failed, falling back to SW_SHOWNORMAL"
                    );
                    SW_SHOWNORMAL
                } else if pw.maximized {
                    SW_SHOWMAXIMIZED
                } else {
                    SW_SHOWNORMAL
                }
            } else {
                SW_SHOWNORMAL
            };
            // Enable OS file drops for the whole client area. Per-widget
            // rejection happens later in App::on_drop_files (Task 8).
            DragAcceptFiles(hwnd, true);
            let _ = ShowWindow(hwnd, show_cmd);
            Ok(Self { hwnd })
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// Construct a Window handle from an existing HWND.
    pub fn from_hwnd(hwnd: HWND) -> Self {
        Self { hwnd }
    }

    /// Construct a Window handle from a raw integer pointer representation.
    pub fn from_raw(hwnd_raw: isize) -> Self {
        Self {
            hwnd: HWND(hwnd_raw as *mut _),
        }
    }

    /// Play the system default beep sound.
    #[cfg(target_os = "windows")]
    pub fn play_bell_sound(&self) {
        unsafe {
            let _ = MessageBeep(MB_OK);
        }
    }

    /// Play the system default beep sound (dummy implementation for non-Windows).
    #[cfg(not(target_os = "windows"))]
    pub fn play_bell_sound(&self) {}

    /// Flash the window taskbar entry until it comes to the foreground.
    #[cfg(target_os = "windows")]
    pub fn flash_taskbar(&self) {
        unsafe {
            let info = FLASHWINFO {
                cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
                hwnd: self.hwnd,
                dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG,
                uCount: 0,
                dwTimeout: 0,
            };
            let _ = FlashWindowEx(&info);
        }
    }

    /// Flash the window taskbar entry (dummy implementation for non-Windows).
    #[cfg(not(target_os = "windows"))]
    pub fn flash_taskbar(&self) {}

    /// Check whether this window is currently in the foreground and not minimized.
    #[cfg(target_os = "windows")]
    pub fn is_window_active(&self) -> bool {
        unsafe {
            !self.hwnd.0.is_null()
                && GetForegroundWindow() == self.hwnd
                && !IsIconic(self.hwnd).as_bool()
        }
    }

    /// Check whether this window is active (dummy implementation for non-Windows).
    #[cfg(not(target_os = "windows"))]
    pub fn is_window_active(&self) -> bool {
        true
    }
}

thread_local! {
    static CURRENT_HANDLER: RefCell<Option<AtomicPtr<()>>> = const { RefCell::new(None) };
}

pub fn run_event_loop<H: WindowHandler>(hwnd: HWND, handler: &mut H) -> i32 {
    unsafe {
        let ptr: *mut H = handler;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
        CURRENT_HANDLER.with(|c| {
            *c.borrow_mut() = Some(AtomicPtr::new(ptr as *mut ()));
        });
        // Store a fat pointer-based dispatcher via a per-H shim.
        set_dispatcher::<H>();
        // Spawn a dedicated blink-tick thread that PostMessages
        // WM_NORIBA_BLINK every BLINK_INTERVAL_MS. This mirrors the WakeFn
        // pattern that the PTY reader already uses successfully; it dies
        // with the process because it detaches and its next PostMessage
        // simply fails silently once the window is gone.
        let hwnd_raw = hwnd.0 as isize;
        thread::spawn(move || {
            loop {
                thread::sleep(Duration::from_millis(BLINK_INTERVAL_MS as u64));
                let _ = PostMessageW(
                    Some(HWND(hwnd_raw as *mut _)),
                    WM_NORIBA_BLINK,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        });
        // Anim tick thread: mirrors the blink thread but wakes on demand
        // via `set_anim_tick_awake(true)`. Sleeps on a condvar otherwise
        // so it costs nothing while (as in Phase 0) no animation is
        // active.
        let hwnd_isize_for_anim = hwnd.0 as isize;
        thread::spawn(move || {
            anim_tick_thread_body(hwnd_isize_for_anim);
        });
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        msg.wParam.0 as i32
    }
}

// The dispatcher pattern: we cannot go through a `dyn WindowHandler` fat
// pointer easily from within `wnd_proc` because we only stored a thin `*mut ()`
// via SetWindowLongPtrW. We monomorphise a small function per H that recasts
// the raw pointer back to `*mut H` and calls the concrete method.
type DispatchFn = fn(*mut (), DispatchOp) -> Option<(i32, i32, i32, i32)>;

#[derive(Clone)]
#[allow(dead_code)]
enum DispatchOp {
    Paint,
    KeyDown(u32, u32),
    Char(u16),
    Resize(u32, u32),
    CloseRequest,
    ImeQueryPos,
    BlinkTick,
    AnimTick,
    Wheel {
        delta_raw: i32,
        x: i32,
        y: i32,
        mods: u32,
    },
    MouseDown(MouseButton, i32, i32, u32),
    MouseMove {
        x: i32,
        y: i32,
        buttons: u32,
        mods: u32,
    },
    MouseUp(MouseButton, i32, i32),
    DropFiles {
        paths: Vec<PathBuf>,
        x: i32,
        y: i32,
    },
    /// See `WindowHandler::on_widget_click` — not yet constructed
    /// anywhere; `Runner::on_mouse_down` drives the hit-test →
    /// dispatch chain directly instead (P3 Task 7).
    #[allow(dead_code)]
    WidgetClick(WidgetHitReport),
    DpiChanged(f32, (i32, i32, i32, i32)),
    SettingsWheelChanged,
    ImeStart,
    // TODO(P3): remove — superseded by `WidgetImeComposition`, kept per
    // plan-mandated deferred cleanup (no production call site constructs
    // this anymore, but the legacy `WindowHandler::on_ime_composition`
    // path stays declared until P3 removes it).
    #[allow(dead_code)]
    ImeComposition {
        text: String,
        attrs: Vec<u8>,
        cursor_wchar: usize,
    },
    /// IME composition update. Unlike the legacy `ImeComposition`
    /// variant, focus resolution is the handler's job: the wnd_proc has
    /// no notion of which widget is focused, so `widget_id` is
    /// deliberately NOT carried on the wire — the handler reads
    /// `AppState::focused_widget` itself (spec §3.5) and routes the
    /// update to the terminal or a modal's `TextField` accordingly.
    WidgetImeComposition {
        text: String,
        attrs: Vec<u8>,
        cursor_wchar: usize,
    },
    ImeResult {
        text: String,
    },
    ImeEnd,
    ImeQueryCharPos {
        char_pos: u32,
    },
    ImeDocumentFeed,
    Move(i32, i32),
    SysKeyDown {
        vk: u32,
        mods: u32,
    },
    KeyUp {
        vk: u32,
    },
}

thread_local! {
    static DISPATCHER: RefCell<Option<DispatchFn>> = const { RefCell::new(None) };
}

// Holds the result of `WindowHandler::on_ime_document_feed` between the
// dispatcher call and the `WM_IME_REQUEST` handler reading it back.
// `DispatchFn` can only return the fixed `(i32, i32, i32, i32)` tuple
// shape the other IME ops use, so the `String` travels via this
// thread_local instead — safe because both the write (dispatcher arm)
// and the read (wnd_proc) happen synchronously on the UI thread within
// the same `call_handler` call.
thread_local! {
    static IME_LAST_DOC_FEED: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn set_dispatcher<H: WindowHandler>() {
    fn dispatch<H: WindowHandler>(ptr: *mut (), op: DispatchOp) -> Option<(i32, i32, i32, i32)> {
        // SAFETY: `ptr` originated from `&mut H` provided to `run_event_loop`
        // and lives for the duration of that call.
        let h = unsafe { &mut *(ptr as *mut H) };
        match op {
            DispatchOp::Paint => {
                h.on_paint();
                None
            }
            DispatchOp::KeyDown(vk, mods) => {
                h.on_key_down(vk, mods);
                None
            }
            DispatchOp::Char(ch) => {
                h.on_char(ch);
                None
            }
            DispatchOp::Resize(w, ht) => {
                h.on_resize(w, ht);
                None
            }
            DispatchOp::CloseRequest => {
                h.on_close_request();
                None
            }
            DispatchOp::ImeQueryPos => h.on_ime_query_pos().map(|(x, y)| (x, y, 0, 0)),
            DispatchOp::BlinkTick => {
                h.on_blink_tick();
                None
            }
            DispatchOp::AnimTick => {
                h.on_anim_tick();
                None
            }
            DispatchOp::Wheel {
                delta_raw,
                x,
                y,
                mods,
            } => {
                h.on_wheel(delta_raw, x, y, mods);
                None
            }
            DispatchOp::MouseDown(button, x, y, mods) => {
                h.on_mouse_down(button, x, y, mods);
                None
            }
            DispatchOp::MouseMove {
                x,
                y,
                buttons,
                mods,
            } => {
                h.on_mouse_move(x, y, buttons, mods);
                None
            }
            DispatchOp::MouseUp(button, x, y) => {
                h.on_mouse_up(button, x, y);
                None
            }
            DispatchOp::DropFiles { paths, x, y } => {
                h.on_drop_files(paths, x, y);
                None
            }
            DispatchOp::WidgetClick(hit) => {
                h.on_widget_click(hit);
                None
            }
            DispatchOp::DpiChanged(scale, rect) => {
                h.on_dpi_changed(scale, rect);
                None
            }
            DispatchOp::SettingsWheelChanged => {
                h.on_settings_wheel_changed();
                None
            }
            DispatchOp::ImeStart => {
                h.on_ime_start();
                None
            }
            DispatchOp::ImeComposition {
                text,
                attrs,
                cursor_wchar,
            } => {
                h.on_ime_composition(text, attrs, cursor_wchar);
                None
            }
            DispatchOp::WidgetImeComposition {
                text,
                attrs,
                cursor_wchar,
            } => {
                h.on_widget_ime_composition(text, attrs, cursor_wchar);
                None
            }
            DispatchOp::ImeResult { text } => {
                h.on_ime_result(text);
                None
            }
            DispatchOp::ImeEnd => {
                h.on_ime_end();
                None
            }
            DispatchOp::ImeQueryCharPos { char_pos } => h.on_ime_query_char_pos(char_pos),
            DispatchOp::ImeDocumentFeed => {
                let ctx = h.on_ime_document_feed();
                IME_LAST_DOC_FEED.with(|slot| *slot.borrow_mut() = ctx);
                None
            }
            DispatchOp::Move(x, y) => {
                h.on_window_move(x, y);
                None
            }
            DispatchOp::SysKeyDown { vk, mods } => {
                h.on_sys_key_down(vk, mods);
                None
            }
            DispatchOp::KeyUp { vk } => {
                h.on_key_up(vk);
                None
            }
        }
    }
    DISPATCHER.with(|d| {
        *d.borrow_mut() = Some(dispatch::<H> as DispatchFn);
    });
}

fn call_handler(op: DispatchOp) -> Option<(i32, i32, i32, i32)> {
    CURRENT_HANDLER.with(|slot| {
        if let Some(ap) = slot.borrow().as_ref() {
            let raw = ap.load(Ordering::Acquire);
            if !raw.is_null() {
                return DISPATCHER.with(|d| match *d.borrow() {
                    Some(f) => f(raw, op),
                    _ => None,
                });
            }
        }
        None
    })
}

/// Fetch the `GCS_COMPSTR` or `GCS_RESULTSTR` buffer from the active IME
/// context as a UTF-16 vector. `None` when the composition is empty or
/// the IME context is unavailable. `kind` must be `GCS_COMPSTR` or
/// `GCS_RESULTSTR` (any other value returns None conservatively).
unsafe fn read_ime_composition_string(
    hwnd: HWND,
    kind: IME_COMPOSITION_STRING,
) -> Option<Vec<u16>> {
    unsafe {
        if kind != GCS_COMPSTR && kind != GCS_RESULTSTR {
            return None;
        }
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
        let copied =
            ImmGetCompositionStringW(himc, kind, Some(buf.as_mut_ptr() as *mut _), bytes as u32);
        let _ = ImmReleaseContext(hwnd, himc);
        if copied <= 0 {
            return None;
        }
        let wchars = (copied as usize / 2).min(buf.len());
        buf.truncate(wchars);
        Some(buf)
    }
}

/// Fetch `GCS_COMPATTR` (per-wchar attribute bytes). Returns an empty
/// Vec when the composition is empty or the IME context is unavailable.
unsafe fn read_ime_composition_attrs(hwnd: HWND) -> Vec<u8> {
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

/// Fetch the low word of `GCS_CURSORPOS` (the wchar-unit caret position
/// within the composition). Zero when the IME context is unavailable —
/// safe default since the caller will still render at cursor start.
unsafe fn read_ime_cursor_wchar(hwnd: HWND) -> usize {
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

/// Ask the handler for the current caret position and pin the IME
/// composition window there. Safe to call from any IME message; a no-op
/// when the handler declines to supply a position or the IME context is
/// unavailable.
unsafe fn set_ime_composition_pos(hwnd: HWND) {
    unsafe {
        let Some((x, y, _, _)) = call_handler(DispatchOp::ImeQueryPos) else {
            return;
        };
        let himc = ImmGetContext(hwnd);
        if himc.is_invalid() {
            return;
        }
        let form = COMPOSITIONFORM {
            dwStyle: CFS_POINT,
            ptCurrentPos: POINT { x, y },
            rcArea: RECT::default(),
        };
        let _ = ImmSetCompositionWindow(himc, &form);
        let _ = ImmReleaseContext(hwnd, himc);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let _ = GetWindowLongPtrW(hwnd, GWLP_USERDATA); // kept for symmetry / future use
        match msg {
            WM_PAINT => {
                call_handler(DispatchOp::Paint);
                // Validate the update region so Windows stops dispatching WM_PAINT.
                // Direct2D / SwapChain Present does not clear the GDI update region;
                // without ValidateRect, the message loop spins continuously at 100% core load.
                let _ = ValidateRect(Some(hwnd), None);
                LRESULT(0)
            }
            WM_KEYDOWN => {
                call_handler(DispatchOp::KeyDown(wparam.0 as u32, modifiers()));
                LRESULT(0)
            }
            WM_CHAR => {
                call_handler(DispatchOp::Char(wparam.0 as u16));
                LRESULT(0)
            }
            WM_SIZE => {
                let w = (lparam.0 as u32) & 0xffff;
                let h = ((lparam.0 as u32) >> 16) & 0xffff;
                call_handler(DispatchOp::Resize(w, h));
                LRESULT(0)
            }
            WM_MOVE => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                call_handler(DispatchOp::Move(x, y));
                LRESULT(0)
            }
            m if m == WM_NORIBA_WAKE => {
                // Fresh PTY output landed on a background thread. Mark the client
                // area dirty so Windows dispatches a WM_PAINT and our handler
                // pumps the pending bytes into the terminal grid.
                let _ = InvalidateRect(Some(hwnd), None, false);
                LRESULT(0)
            }
            m if m == WM_NORIBA_BLINK => {
                // Cursor blink tick, posted from the blink thread. Hand off to
                // the handler so it can flip its blink phase and invalidate the
                // client area; steady-cursor handlers are free to ignore it
                // (`on_blink_tick` defaults to a no-op).
                call_handler(DispatchOp::BlinkTick);
                LRESULT(0)
            }
            m if m == WM_NORIBA_ANIM_TICK => {
                // Same pattern as WM_NORIBA_BLINK — the background tick
                // thread posted this because an animation is active.
                // Bounce to the handler; it will invalidate to schedule
                // the next paint.
                call_handler(DispatchOp::AnimTick);
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                // Deliver the raw signed 16-bit wheel delta unchanged — the
                // accumulator on the App side (via `wheel::accumulate_wheel`)
                // decides when the sum crosses a WHEEL_DELTA threshold. This
                // is what lets Precision Touchpad's small-and-frequent deltas
                // (typically 15-60 units) contribute to scrolling instead of
                // being truncated to zero by a `raw / WHEEL_DELTA` pre-division.
                let delta_raw = ((wparam.0 >> 16) as u16) as i16 as i32;
                // The low word carries the MK_ flags including MK_SHIFT / MK_CONTROL.
                let mk = wparam.0 as u32 & 0xFFFF;
                let mods = mods_from_mk(mk);
                // WM_MOUSEWHEEL delivers *screen* coordinates in lparam; convert
                // to client so the caller can reuse pixel_to_cell_math directly.
                let mut pt = POINT {
                    x: (lparam.0 & 0xFFFF) as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                };
                let _ = ScreenToClient(hwnd, &mut pt);
                if delta_raw != 0 {
                    call_handler(DispatchOp::Wheel {
                        delta_raw,
                        x: pt.x,
                        y: pt.y,
                        mods,
                    });
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let (x, y) = client_xy(lparam);
                // Capture the mouse for the drag so WM_MOUSEMOVE keeps firing
                // even after the cursor exits the window (a selection that
                // extends past the client edge must not silently freeze).
                let _ = SetCapture(hwnd);
                call_handler(DispatchOp::MouseDown(MouseButton::Left, x, y, modifiers()));
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let (x, y) = client_xy(lparam);
                let mk = wparam.0 as u32;
                let buttons = buttons_from_mk(mk);
                let mods = mods_from_mk(mk);
                call_handler(DispatchOp::MouseMove {
                    x,
                    y,
                    buttons,
                    mods,
                });
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let (x, y) = client_xy(lparam);
                // Release the capture we took on WM_LBUTTONDOWN. If we never
                // captured (spurious up), Windows returns FALSE and we don't
                // care.
                let _ = ReleaseCapture();
                call_handler(DispatchOp::MouseUp(MouseButton::Left, x, y));
                LRESULT(0)
            }
            WM_DROPFILES => {
                let hdrop = HDROP(wparam.0 as *mut _);
                // 1st query: 0xFFFFFFFF (== u32::MAX) -> total file count.
                let count = DragQueryFileW(hdrop, 0xFFFFFFFF, None);
                let mut paths: Vec<PathBuf> = Vec::with_capacity(count as usize);
                for i in 0..count {
                    // 2nd query with None buffer -> required wchar count
                    // (NUL char excluded). +1 for the terminator.
                    let needed = DragQueryFileW(hdrop, i, None);
                    let mut buf = vec![0u16; needed as usize + 1];
                    let copied = DragQueryFileW(hdrop, i, Some(&mut buf));
                    if copied > 0 {
                        buf.truncate(copied as usize);
                        paths.push(PathBuf::from(OsString::from_wide(&buf)));
                    }
                }
                let mut pt = POINT::default();
                let _ = DragQueryPoint(hdrop, &mut pt); // client-area coords
                DragFinish(hdrop); // MUST come before call_handler for leak safety
                if !paths.is_empty() {
                    call_handler(DispatchOp::DropFiles {
                        paths,
                        x: pt.x,
                        y: pt.y,
                    });
                }
                LRESULT(0)
            }
            WM_TIMER => {
                if wparam.0 == WM_NORIBA_SYNC_TIMER_ID {
                    // Timer expired — kill it so it doesn't repeat, then request
                    // a repaint. If the terminal is still in sync, App::render
                    // will skip again and re-arm.
                    let _ = KillTimer(Some(hwnd), WM_NORIBA_SYNC_TIMER_ID);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            WM_DPICHANGED => {
                // The window has crossed onto a monitor with a different DPI
                // (or the current one's DPI was changed in Settings). WPARAM's
                // LOWORD carries the new X-axis DPI and HIWORD the Y-axis DPI;
                // Windows guarantees the two match for a single monitor.
                // LPARAM points at a RECT the OS wants the window to snap to
                // — apply it via SetWindowPos so the physical size on the new
                // monitor matches the old one, then hand the scale + rect to
                // the handler so it can rebuild any DPI-dependent state
                // (glyph metrics, cached device-independent-pixel sizes, ...).
                let dpi_x = (wparam.0 & 0xffff) as u32;
                let rect_ptr = lparam.0 as *const RECT;
                let (rect, scale) = if rect_ptr.is_null() {
                    (RECT::default(), 1.0)
                } else {
                    let r = *rect_ptr;
                    (r, dpi_x as f32 / 96.0)
                };
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOP),
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                call_handler(DispatchOp::DpiChanged(
                    scale,
                    (rect.left, rect.top, rect.right, rect.bottom),
                ));
                LRESULT(0)
            }
            WM_SETTINGCHANGE => {
                // wParam carries the SPI_* action id; SPI_SETWHEELSCROLLLINES
                // (0x0069) fires when the user changes "Roll the mouse wheel
                // to scroll" in Settings. Other actions (theme, keyboard
                // layout, ...) reach this handler too — filter narrowly so we
                // do not re-read the setting on every unrelated broadcast.
                const SPI_SETWHEELSCROLLLINES: u32 = 0x0069;
                if wparam.0 as u32 == SPI_SETWHEELSCROLLLINES {
                    call_handler(DispatchOp::SettingsWheelChanged);
                }
                LRESULT(0)
            }
            WM_IME_STARTCOMPOSITION => {
                // Suppress the default composition window so we can render
                // the preedit ourselves in-place at the terminal cursor.
                // The IME's internal state and candidate list still work —
                // proven by the spike Mode 2 test (spike doc §Q3/Q4).
                call_handler(DispatchOp::ImeStart);
                set_ime_composition_pos(hwnd);
                LRESULT(0)
            }
            WM_IME_COMPOSITION => {
                let flags = lparam.0 as u32;
                // Commit path: GCS_RESULTSTR arrives when the user confirms
                // (Enter or by clicking a candidate). Forward the string to
                // the shell and let the handler clear its state.
                if flags & GCS_RESULTSTR.0 != 0
                    && let Some(buf) = read_ime_composition_string(hwnd, GCS_RESULTSTR)
                {
                    let text = String::from_utf16_lossy(&buf);
                    call_handler(DispatchOp::ImeResult { text });
                }
                // Preview path: GCS_COMPSTR arrives on every keystroke while
                // the composition is active. Fetch the string + attrs +
                // cursor and hand them to the handler; renderer overlays on
                // top of the grid at the cursor cell.
                if flags & GCS_COMPSTR.0 != 0 {
                    let text = read_ime_composition_string(hwnd, GCS_COMPSTR)
                        .map(|buf| String::from_utf16_lossy(&buf))
                        .unwrap_or_default();
                    let attrs = read_ime_composition_attrs(hwnd);
                    let cursor_wchar = read_ime_cursor_wchar(hwnd);
                    // Focus resolution happens on the handler side (see
                    // `WindowHandler::on_widget_ime_composition`) via
                    // `AppState::focused_widget` — the wnd_proc itself has
                    // no notion of which widget is focused.
                    call_handler(DispatchOp::WidgetImeComposition {
                        text,
                        attrs,
                        cursor_wchar,
                    });
                }
                // Re-anchor the (now-hidden) composition window so any
                // IME-drawn UI (candidate list, ATOK suggestion popup) still
                // knows where the caret is.
                set_ime_composition_pos(hwnd);
                LRESULT(0)
            }
            WM_IME_ENDCOMPOSITION => {
                call_handler(DispatchOp::ImeEnd);
                LRESULT(0)
            }
            WM_IME_REQUEST => {
                let imr = wparam.0 as u32;
                // IMR_QUERYCHARPOSITION: the IME uses this to place its
                // candidate list under the preedit character the user is
                // composing. Returning the cursor + cell metrics keeps ATOK /
                // MS-IME / Google 日本語 popups anchored at the right column
                // instead of the OS default (0,0 in client area, which slid
                // the popup off to the top-left corner).
                if imr == IMR_QUERYCHARPOSITION && lparam.0 != 0 {
                    let icp = lparam.0 as *mut IMECHARPOSITION;
                    let char_pos = (*icp).dwCharPos;
                    if let Some((x, y, _cell_w, cell_h)) =
                        call_handler(DispatchOp::ImeQueryCharPos { char_pos })
                    {
                        // IMECHARPOSITION.pt is screen coordinates (per
                        // Chromium/Firefox/Windows Terminal IME handling), not
                        // client coordinates — without this conversion the
                        // candidate list popup lands near the top-left of the
                        // display instead of under the preedit character.
                        let mut pt = POINT { x, y };
                        let _ = ClientToScreen(hwnd, &mut pt);
                        (*icp).pt = pt;
                        (*icp).cLineHeight = cell_h as u32;
                        return LRESULT(1);
                    }
                }
                // ATOK's 推測変換 (predictive conversion) asks for the current
                // line's surrounding text via IMR_DOCUMENTFEED so it can offer
                // predictions before the user has typed anything. The IME
                // queries twice: first with lparam == 0 to learn the required
                // buffer size, then with a real RECONVERTSTRING buffer to fill.
                if imr == IMR_DOCUMENTFEED {
                    call_handler(DispatchOp::ImeDocumentFeed);
                    let ctx = IME_LAST_DOC_FEED.with(|slot| slot.borrow_mut().take());
                    let Some(text) = ctx else {
                        return DefWindowProcW(hwnd, msg, wparam, lparam);
                    };
                    // UTF-16 encode. RECONVERTSTRING is followed by the string
                    // data at offset dwStrOffset (from the struct start).
                    let utf16: Vec<u16> = text.encode_utf16().collect();
                    let struct_size = std::mem::size_of::<RECONVERTSTRING>() as u32;
                    let str_bytes = (utf16.len() * 2) as u32;
                    let total = struct_size + str_bytes;
                    if lparam.0 == 0 {
                        // Size query — return required byte count.
                        return LRESULT(total as isize);
                    }
                    let rc = lparam.0 as *mut RECONVERTSTRING;
                    (*rc).dwSize = total;
                    (*rc).dwVersion = 0;
                    (*rc).dwStrLen = utf16.len() as u32;
                    (*rc).dwStrOffset = struct_size;
                    (*rc).dwCompStrLen = 0;
                    (*rc).dwCompStrOffset = struct_size;
                    (*rc).dwTargetStrLen = 0;
                    (*rc).dwTargetStrOffset = struct_size;
                    // Copy the UTF-16 string bytes right after the struct.
                    let dst = (rc as *mut u8).add(struct_size as usize) as *mut u16;
                    std::ptr::copy_nonoverlapping(utf16.as_ptr(), dst, utf16.len());
                    return LRESULT(total as isize);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_CLOSE => {
                // The handler decides whether to quit (zero live terminals)
                // or push an `ExitApp` confirmation modal — no unilateral
                // `PostQuitMessage` here (Task 21).
                call_handler(DispatchOp::CloseRequest);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            WM_SYSKEYDOWN => {
                // Alt+X delivers here (Windows steers WM_KEYDOWN to WM_SYSKEYDOWN
                // whenever Alt is down). Route to `on_sys_key_down` so shortcut.rs
                // can pick up Alt-modified keys; return 0 to prevent DefWindowProc
                // from re-triggering the menu-focus dance and stealing keys.
                let vk = wparam.0 as u32;
                // MOD_ALT bit: WM_SYSKEYDOWN's context code (bit 29 of lparam) is
                // always 1 while Alt is held, so treat that as authoritative.
                let alt_held = (lparam.0 as u32 >> 29) & 1 != 0;
                let mods = modifiers() | if alt_held { MOD_ALT } else { 0 };
                call_handler(DispatchOp::SysKeyDown { vk, mods });
                // Alt+F4 must still terminate the app — let DefWindowProc handle VK_F4
                // (it emits WM_CLOSE, which our existing wnd_proc arm consumes).
                if vk == 0x73
                /* VK_F4 */
                {
                    return DefWindowProcW(hwnd, msg, wparam, lparam);
                }
                LRESULT(0)
            }
            WM_KEYUP => {
                let vk = wparam.0 as u32;
                call_handler(DispatchOp::KeyUp { vk });
                // Return 0 to consume. DefWindowProc's WM_KEYUP handling is only for
                // menu accelerators, which noriba doesn't use.
                LRESULT(0)
            }
            WM_SYSCOMMAND => {
                // Suppress the SC_KEYMENU beep on bare Alt press+release. noriba has
                // no menu bar to activate. Alt+Space (SC_KEYMENU with wparam 0x0020)
                // is also dropped — noriba's window has no system menu we want to
                // surface via Alt+Space.
                if (wparam.0 & 0xFFF0) == SC_KEYMENU as usize {
                    return LRESULT(0);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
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
fn client_xy(lparam: LPARAM) -> (i32, i32) {
    let raw = lparam.0 as u32;
    let x = (raw & 0xffff) as i16 as i32;
    let y = ((raw >> 16) & 0xffff) as i16 as i32;
    (x, y)
}

/// Translate the `MK_*` bits Windows carries on mouse-message `WPARAM`
/// into our compact `MB_*` bitmask so handlers don't have to reach into
/// `windows-rs` constants themselves.
fn buttons_from_mk(mk: u32) -> u32 {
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

/// Extract our `MOD_*` bitfield from an MK_ wParam. `WM_MOUSEMOVE` and
/// `WM_MOUSEWHEEL` both encode Shift and Control in the low word of the
/// wParam alongside the button flags, so this + `buttons_from_mk` share
/// the same source value. Alt is NOT part of MK_; a caller that needs
/// it must consult `GetKeyState(VK_MENU)` or fall back to `modifiers()`.
fn mods_from_mk(mk: u32) -> u32 {
    let mut m = 0;
    if mk & MK_SHIFT.0 != 0 {
        m |= MOD_SHIFT;
    }
    if mk & MK_CONTROL.0 != 0 {
        m |= MOD_CTRL;
    }
    m
}

#[cfg(test)]
mod handler_ext_tests {
    use super::*;

    struct RecordingHandler {
        sys: Vec<(u32, u32)>,
        up: Vec<u32>,
    }
    impl WindowHandler for RecordingHandler {
        fn on_paint(&mut self) {}
        fn on_key_down(&mut self, _vk: u32, _mods: u32) {}
        fn on_char(&mut self, _ch: u16) {}
        fn on_resize(&mut self, _w: u32, _h: u32) {}
        fn on_close_request(&mut self) {}
        fn on_sys_key_down(&mut self, vk: u32, mods: u32) {
            self.sys.push((vk, mods));
        }
        fn on_key_up(&mut self, vk: u32) {
            self.up.push(vk);
        }
    }

    #[test]
    fn sys_key_down_and_key_up_default_no_op_handlers_compile() {
        struct MinimalHandler;
        impl WindowHandler for MinimalHandler {
            fn on_paint(&mut self) {}
            fn on_key_down(&mut self, _vk: u32, _mods: u32) {}
            fn on_char(&mut self, _ch: u16) {}
            fn on_resize(&mut self, _w: u32, _h: u32) {}
            fn on_close_request(&mut self) {}
        }
        let _h = MinimalHandler;
    }

    #[test]
    fn mod_alt_is_a_distinct_bit_from_shift_and_ctrl() {
        assert_ne!(MOD_ALT, MOD_SHIFT);
        assert_ne!(MOD_ALT, MOD_CTRL);
        assert_eq!(
            MOD_ALT & (MOD_SHIFT | MOD_CTRL),
            0,
            "MOD_ALT must not overlap"
        );
    }

    #[test]
    fn recording_handler_receives_delegated_events() {
        let mut h = RecordingHandler {
            sys: vec![],
            up: vec![],
        };
        h.on_sys_key_down(0x48, MOD_ALT); // Alt+H
        h.on_key_up(0x11); // VK_CONTROL
        assert_eq!(h.sys, vec![(0x48, MOD_ALT)]);
        assert_eq!(h.up, vec![0x11]);
    }

    #[test]
    fn window_bell_api_callable() {
        let dummy = Window {
            hwnd: HWND(std::ptr::null_mut()),
        };
        // A null HWND should never be the active foreground window.
        assert!(!dummy.is_window_active());
        // flash_taskbar handles null HWND gracefully without panicking.
        dummy.flash_taskbar();
    }
}
