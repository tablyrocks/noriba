use std::path::PathBuf;
use std::sync::{Condvar, Mutex};
use std::thread;
use std::time::Duration;

use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemServices::{
    MK_CONTROL, MK_LBUTTON, MK_MBUTTON, MK_RBUTTON, MK_SHIFT,
};
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Shell::DragAcceptFiles;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, FLASHW_TIMERNOFG, FLASHW_TRAY,
    FLASHWINFO, FlashWindowEx, GetForegroundWindow, GetSystemMetrics, HICON, ICON_BIG, ICON_SMALL,
    IDC_ARROW, IMAGE_ICON, IsIconic, KillTimer, LR_DEFAULTCOLOR, LoadCursorW, LoadImageW, MB_OK,
    RegisterClassW, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON, SW_SHOWNORMAL, SendMessageW,
    SetTimer, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_SETICON, WNDCLASSW,
    WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_THICKFRAME,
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
                lpfnWndProc: Some(wnd_proc::wnd_proc),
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

mod wnd_proc;
pub use wnd_proc::run_event_loop;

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
