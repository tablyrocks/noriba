use std::path::PathBuf;

use noriba_config::settings::WindowGeometry;
use noriba_pty::WakeFn;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetUpdateRect, InvalidateRect};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::Input::Ime::{
    CANDIDATEFORM, CFS_EXCLUDE, CFS_POINT, COMPOSITIONFORM, CPS_CANCEL, ImmGetContext,
    ImmNotifyIME, ImmReleaseContext, ImmSetCandidateWindow, ImmSetCompositionWindow,
    NI_COMPOSITIONSTR,
};
use windows::Win32::UI::Shell::DragAcceptFiles;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyMenu,
    FLASHW_TIMERNOFG, FLASHW_TRAY, FLASHWINFO, FlashWindowEx, GetClientRect, GetForegroundWindow,
    GetSystemMetrics, GetWindowPlacement, HICON, ICON_BIG, ICON_SMALL, IDC_ARROW, IMAGE_ICON,
    IsIconic, LR_DEFAULTCOLOR, LoadCursorW, LoadImageW, MB_OK, PostMessageW, PostQuitMessage,
    RegisterClassW, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON, SW_SHOWNOACTIVATE,
    SW_SHOWNORMAL, SendMessageW, ShowWindow, WINDOW_EX_STYLE, WINDOWPLACEMENT, WM_SETICON,
    WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_OVERLAPPEDWINDOW,
};
use windows::core::{PCWSTR, w};

use crate::dispatch::WidgetHitReport;
use crate::platform::FrameCause;
use crate::state::window_state::PowerSource;
pub use crate::widget_id::WidgetId;

mod geometry;
mod ime_gate;
pub use geometry::{
    FIXED_WINDOW_STYLE, INITIAL_CLIENT_SIZE, PersistedWindow, adjust_client_to_outer,
    compute_primary_center_default, dip_to_px, is_geometry_on_screen, normalize_placement,
    persisted_window_from_geometry, resolve_restore, restore_placement, wheel_scroll_lines,
};

#[derive(Debug, thiserror::Error)]
pub enum WindowError {
    #[error("failed to register window class: {0}")]
    Class(String),
    #[error("failed to create window: {0}")]
    Create(String),
}

pub trait WindowHandler {
    fn on_paint(&mut self);
    /// `WM_KEYDOWN`. `repeat` is the message's repeat count (lParam bits
    /// 0-15): auto-repeats Windows coalesced while the queue was busy.
    fn on_key_down(&mut self, vk: u32, mods: u32, repeat: u16);
    /// `WM_CHAR`: one UTF-16 unit and its repeat count.
    fn on_char(&mut self, ch: u16, repeat: u16);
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
    /// #230: horizontal wheel (`WM_MOUSEHWHEEL`, a touchpad's sideways
    /// swipe or a tilt wheel) at client-area pixel `(x, y)`. `delta_raw` is
    /// the raw signed 16-bit delta, positive to the right. Default no-op.
    fn on_hwheel(&mut self, _delta_raw: i32, _x: i32, _y: i32) {}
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
    /// `WM_MOUSELEAVE`: the pointer left the client area (armed by moves,
    /// `leave_tracking` #3 / the viewer page v0.5.0; dropped while captured).
    fn on_mouse_leave(&mut self) {}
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
    /// `clauses` is the raw `GCS_COMPCLAUSE` table (empty when the IME
    /// reports none); the handler validates it.
    fn on_widget_ime_composition(
        &mut self,
        _text: String,
        _attrs: Vec<u8>,
        _clauses: Vec<u32>,
        _cursor_wchar: usize,
    ) {
    }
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
    fn on_sys_key_down(&mut self, _vk: u32, _mods: u32, _repeat: u16) {}
    /// v0.4.22: WM_SYSCHAR — the character of an Alt+key (one UTF-16 unit),
    /// which `TranslateMessage` derives from WM_SYSKEYDOWN. Runner sends it
    /// to the shell with the Meta (ESC) prefix. `repeat` is the lParam
    /// repeat count.
    fn on_sys_char(&mut self, _ch: u16, _repeat: u16) {}
    /// Task 14 (v0.3.6): WM_KEYUP — the Alt+Tab-style project cycle
    /// (Ctrl+Shift+←/→) uses this to commit the MRU reorder when Ctrl
    /// is released. Only VK_CONTROL / VK_LCONTROL / VK_RCONTROL matter
    /// to the current caller; other releases can be ignored.
    /// Default no-op keeps existing implementors unaffected.
    fn on_key_up(&mut self, _vk: u32) {}
    /// v0.4.24: a menu bar item was clicked (`WM_COMMAND` from a menu);
    /// `tag` is `MenuCommand::tag()`. Default no-op.
    fn on_menu_command(&mut self, _tag: isize) {}
    /// v0.4.24: whether the menu item `tag` can run now, asked on
    /// `WM_INITMENUPOPUP` before a drop-down opens. Default: greyed.
    fn on_menu_item_enabled(&mut self, _tag: isize) -> bool {
        false
    }
    /// v0.4.7: WM_ACTIVATE fired. `active=true` for WA_ACTIVE /
    /// WA_CLICKACTIVE, `false` for WA_INACTIVE. Runner routes to
    /// `App::set_window_focus`; on deactivation it first commits an
    /// in-progress project cycle (`InputRouter::on_focus_lost`, #352).
    fn on_activate(&mut self, _active: bool) {}
    /// v0.4.7: WM_SIZE with SIZE_MINIMIZED — window iconified.
    /// Runner routes to `App::set_window_minimized(true)`.
    fn on_minimize(&mut self) {}
    /// v0.4.7: WM_SIZE with SIZE_RESTORED or SIZE_MAXIMIZED after
    /// (or during) a normal state change. Handler MUST make it
    /// idempotent — SIZE_RESTORED also fires on ordinary resizes,
    /// not only on minimize-restore.
    fn on_restore(&mut self) {}
    /// v0.4.7: WM_POWERBROADCAST with PBT_APMPOWERSTATUSCHANGE.
    /// Handler queries `Window::query_power_source()` itself — the
    /// wnd_proc does not, keeping OS calls out of the message pump.
    fn on_power_change(&mut self) {}
    /// v0.4.19: the native modal window at stack `index` needs painting
    /// (`Window::draw_modal_surface`).
    fn on_modal_paint(&mut self, _index: usize) {}
    /// v0.4.19: the native modal window at stack `index` was asked to close
    /// (✕, Alt+F4, system menu Close).
    fn on_modal_close_request(&mut self, _index: usize) {}
    /// v0.4.19: native modal windows were created or destroyed (or one
    /// changed DPI) after the handler last ran; re-anchor IME windows and
    /// repaint.
    fn on_modal_surfaces_changed(&mut self) {}
    /// v0.5.0: the viewer WebView2 was created or cannot be shown.
    fn on_viewer_event(&mut self, _ev: ViewerEvent) {}
    /// #169: a browser WebView2 reported something about `tid`'s page.
    fn on_browser_event(
        &mut self,
        _tid: crate::state::ids::TerminalId,
        _generation: u64,
        _ev: crate::browser::event::BrowserEvent,
    ) {
    }
    /// v0.5.2: an OS notification was clicked.
    fn on_os_notification_clicked(&mut self, _key: crate::os_notify::NotifyKey) {}
    /// v0.5.10: a deadline from `Window::request_frame_at` was reached.
    fn on_deadline(&mut self) {}
    /// #144: the tray icon or its popup reported an input.
    fn on_status_item_input(&mut self, _input: crate::status_item::StatusItemInput) {}
    /// #144: the tray popup window needs painting (`App::render_status_popup`).
    fn on_status_popup_paint(&mut self) {}
    /// #158: the light / dark mode changed (`WM_SETTINGCHANGE` "ImmersiveColorSet").
    fn on_os_appearance_changed(&mut self) {}
}

mod appearance;
mod deadline;
mod frame_flags;
mod open_path;
pub use open_path::platform_is_package;
mod os_notify;
mod package;
pub use package::package_family_name;
pub use single_instance::set_forwarded_toast_click;
mod status_icon;
mod status_item;
mod status_popup;
mod taskbar_theme;
pub use status_item::{
    remove_status_item_for_crash, shutdown_status_item, test_status_item_recolor_requests,
    test_status_item_shell_calls, tray_guid,
};
pub use status_popup::{RectPx, popup_origin};
pub use taskbar_theme::{
    app_uses_dark as os_apps_use_dark, app_uses_dark_for, set_os_apps_use_dark_for_test,
};
pub mod shell_probe; // #359
mod wsl_registry;
pub use os_notify::{
    init as init_os_notifications, shutdown as shutdown_os_notifications, test_push_os_notify_click,
};
mod timer;
pub use timer::{
    WAKE_WPARAM_DEFERRED_WAKE, WAKE_WPARAM_EXPLICIT, WM_NORIBA_ANIM_TICK, WM_NORIBA_BLINK,
    WM_NORIBA_DEADLINE, WM_NORIBA_OS_NOTIFY, WM_NORIBA_SYNC_TIMER_ID, WM_NORIBA_TRAY,
    WM_NORIBA_WAKE, anim_tick_is_awake, arm_sync_watchdog, cancel_sync_watchdog,
    set_anim_tick_awake, set_blink_tick_awake,
};

/// v0.4.7: pure DIP → physical RECT conversion used by
/// `Window::invalidate_body_rect`. Exposed so unit tests can drive it
/// without spinning up a real window.
///
/// `.floor()` on origin, `.ceil()` on extent, `.max(0.0)` on all four
/// coordinates. Guarantees the physical rect fully encloses the DIP
/// rect (no 1-px seam) and never emits negative RECT values.
pub fn dip_rect_to_physical(
    rect_dip: noriba_gallery::primitives::Rect,
    dpi: f32,
) -> (i32, i32, i32, i32) {
    let left = (rect_dip.x * dpi).floor().max(0.0) as i32;
    let top = (rect_dip.y * dpi).floor().max(0.0) as i32;
    let right = ((rect_dip.x + rect_dip.width) * dpi).ceil().max(0.0) as i32;
    let bottom = ((rect_dip.y + rect_dip.height) * dpi).ceil().max(0.0) as i32;
    (left, top, right, bottom)
}

/// v0.4.7: WM_ACTIVATE wparam LOWORD → focused flag. WA_INACTIVE (0) is
/// the only "not focused" value; both WA_ACTIVE (1) and WA_CLICKACTIVE (2)
/// mean the window has focus. Defensive: any other value treated as
/// focused so a spurious wparam never leaves blink parked.
pub fn wm_activate_lowparam_is_active(low: u32) -> bool {
    low != 0 // WA_INACTIVE
}

#[derive(Debug, Clone, Copy)]
pub struct Window {
    hwnd: HWND,
}

impl Window {
    /// Create the terminal window sized so its *client area* is
    /// `client_w × client_h` pixels. The outer window rect is derived
    /// via `AdjustWindowRectExForDpi` so the title bar / borders don't
    /// eat into the grid. `dark_chrome` requests the dark title bar before
    /// the window is first shown.
    pub fn create(
        title: &str,
        client_w: u32,
        client_h: u32,
        restore: Option<PersistedWindow>,
        dark_chrome: bool,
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

            // v0.4.24: the menu bar. Without it (creation failed) the window
            // still works; only the menu is missing.
            let menu = match menu::build_main_menu() {
                Ok(m) => Some(m),
                Err(e) => {
                    tracing::warn!(?e, "menu bar not created");
                    None
                }
            };

            // The DPI at creation time isn't known before hwnd exists, so
            // start with 96 (100%) — the very first WM_DPICHANGED that
            // fires when the window is placed on a non-100% monitor will
            // trigger `App::rescale`, which re-runs the sizing math and
            // calls SetWindowPos to correct.
            let (outer_w, outer_h) = adjust_client_to_outer(client_w, client_h, 96, menu.is_some());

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
                menu,
                Some(hinstance),
                None,
            )
            .map_err(|e| {
                if let Some(m) = menu {
                    let _ = DestroyMenu(m);
                }
                WindowError::Create(e.to_string())
            })?;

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
            let show_cmd = match restore {
                Some(pw) => Self { hwnd }.apply_restore_placement(&pw),
                None => SW_SHOWNORMAL,
            };
            // Enable OS file drops for the whole client area. Per-widget
            // rejection happens later in App::on_drop_files (Task 8).
            DragAcceptFiles(hwnd, true);
            // v0.5.3: a dark theme gets its dark title bar before the first
            // show, so no light bar flashes.
            if dark_chrome {
                appearance::apply_dark_mode(hwnd, true);
            }
            let _ = ShowWindow(hwnd, show_cmd);
            Ok(Self { hwnd })
        }
    }

    /// Apply a restored placement (`restore_placement`) and return the
    /// `ShowWindow` command to show the window with; falls back to
    /// `SW_SHOWNORMAL` when `SetWindowPlacement` fails (v0.3.4). Public for
    /// the WIN-010 round-trip test.
    #[doc(hidden)]
    pub fn apply_restore_placement(
        &self,
        pw: &PersistedWindow,
    ) -> windows::Win32::UI::WindowsAndMessaging::SHOW_WINDOW_CMD {
        use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWMAXIMIZED, SetWindowPlacement};
        let wp = restore_placement(pw);
        if let Err(e) = unsafe { SetWindowPlacement(self.hwnd, &wp) } {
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

    /// Check whether this window (or one of its native modal windows,
    /// v0.4.19) is currently in the foreground and not minimized.
    #[cfg(target_os = "windows")]
    pub fn is_window_active(&self) -> bool {
        unsafe {
            !self.hwnd.0.is_null()
                && modal::is_own_window(self.hwnd, GetForegroundWindow())
                && !IsIconic(self.hwnd).as_bool()
        }
    }

    /// Mark the whole client area dirty so the OS schedules a repaint.
    #[cfg(target_os = "windows")]
    pub fn invalidate(&self) {
        test_invalidations::record(self.hwnd, false);
        frame_flags::of(self.hwnd).note_explicit();
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    /// Post `WM_QUIT` to the calling thread's message queue with exit
    /// code 0. `PostQuitMessage` is thread-global rather than
    /// window-scoped, but is exposed as an instance method so call
    /// sites read the same as every other `Window::*` action.
    #[cfg(target_os = "windows")]
    pub fn post_quit(&self) {
        test_quits::record(self.hwnd);
        unsafe {
            PostQuitMessage(0);
        }
    }

    /// The window's current client-area size in physical pixels.
    /// Falls back to `(1, 1)` if the OS query fails, matching the
    /// degenerate-but-safe placeholder a fresh window starts with
    /// before its first `WM_SIZE`.
    #[cfg(target_os = "windows")]
    pub fn client_size(&self) -> (u32, u32) {
        let mut rect = RECT::default();
        unsafe {
            if GetClientRect(self.hwnd, &mut rect).is_ok() {
                let w = (rect.right - rect.left).max(1) as u32;
                let h = (rect.bottom - rect.top).max(1) as u32;
                (w, h)
            } else {
                (1, 1)
            }
        }
    }

    /// Build a [`WakeFn`] that posts `WM_NORIBA_WAKE` to this window —
    /// the cross-thread "a background PTY reader/waiter thread has new
    /// output or an exit to report" signal. The returned closure is
    /// `Send + Sync + 'static` so it can be handed to a `Session`/PTY
    /// spawned on this thread and then invoked from the reader/waiter
    /// threads it starts.
    #[cfg(target_os = "windows")]
    pub fn make_wake_fn(&self) -> WakeFn {
        let hwnd_raw = self.hwnd.0 as isize;
        let flags = frame_flags::of(self.hwnd);
        std::sync::Arc::new(move || unsafe {
            flags.note_wake();
            let _ = PostMessageW(
                Some(HWND(hwnd_raw as *mut _)),
                WM_NORIBA_WAKE,
                WPARAM(0),
                LPARAM(0),
            );
        })
    }

    /// #148: read and clear why the frame being rendered was asked for.
    pub fn take_frame_cause(&self) -> FrameCause {
        frame_flags::of(self.hwnd).take()
    }

    /// #148: call at every exit of a render. An `invalidate` made inside
    /// `render` is wiped by the post-paint `ValidateRect`, so its explicit
    /// mark must not leak into the next frame; a `request_frame_after_render`
    /// re-marks it when its `WM_NORIBA_WAKE` (`wparam == 1`) is dispatched.
    pub fn end_render(&self) {
        frame_flags::of(self.hwnd).clear_explicit();
    }

    /// Test seam: record a wake as the `WakeFn` would, without posting.
    #[doc(hidden)]
    pub fn test_note_wake(&self) {
        frame_flags::of(self.hwnd).note_wake();
    }

    /// Snapshot this window's current placement (`GetWindowPlacement`)
    /// as a persist-facing [`WindowGeometry`]. Returns `None` on
    /// failure (logged at `debug`) so callers can fall back to whatever
    /// geometry they already have rather than clobbering it.
    #[cfg(target_os = "windows")]
    pub fn geometry(&self) -> Option<WindowGeometry> {
        let mut wp = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        let ok = unsafe { GetWindowPlacement(self.hwnd, &mut wp) }.is_ok();
        if ok {
            Some(normalize_placement(wp))
        } else {
            tracing::debug!("GetWindowPlacement failed, using existing window settings");
            None
        }
    }

    /// Cancel any in-flight IMM32 composition at the OS level
    /// (`NI_COMPOSITIONSTR` / `CPS_CANCEL`) — used whenever focus moves
    /// away from an IME target so a live composition can't be carried
    /// into a context that isn't expecting one.
    #[cfg(target_os = "windows")]
    pub fn cancel_ime_composition(&self) {
        let hwnd = self.ime_hwnd();
        unsafe {
            let himc = ImmGetContext(hwnd);
            if !himc.is_invalid() {
                let _ = ImmNotifyIME(himc, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
                let _ = ImmReleaseContext(hwnd, himc);
            }
        }
    }

    /// Allow or forbid the IMM32 IME on the window the user types into
    /// (`ime_hwnd`): off while a masked field has the focus (#354).
    #[cfg(target_os = "windows")]
    pub fn set_ime_allowed(&self, allowed: bool) {
        ime_gate::set_ime_allowed(self.ime_hwnd(), allowed);
    }

    /// The window whose IME context receives the user's typing: the top
    /// native modal window while one is up (v0.4.19), else this window.
    fn ime_hwnd(&self) -> HWND {
        modal::top_hwnd(self.hwnd).unwrap_or(self.hwnd)
    }

    /// Reposition the IMM32 composition/candidate windows of the window
    /// the user types into (`ime_hwnd`): `anchor` is the physical
    /// client-area point (of that window) the composition string starts
    /// at, `exclude` is the `(left, top, right, bottom)` physical rect
    /// the candidate popup should avoid overlapping (the caret cell).
    #[cfg(target_os = "windows")]
    pub fn position_ime_window(&self, anchor: (i32, i32), exclude: (i32, i32, i32, i32)) {
        let point = POINT {
            x: anchor.0,
            y: anchor.1,
        };
        let excl = RECT {
            left: exclude.0,
            top: exclude.1,
            right: exclude.2,
            bottom: exclude.3,
        };
        let hwnd = self.ime_hwnd();
        unsafe {
            let himc = ImmGetContext(hwnd);
            if himc.is_invalid() {
                return;
            }
            let cf = COMPOSITIONFORM {
                dwStyle: CFS_POINT,
                ptCurrentPos: point,
                rcArea: RECT::default(),
            };
            let _ = ImmSetCompositionWindow(himc, &cf);
            let candf = CANDIDATEFORM {
                dwIndex: 0,
                dwStyle: CFS_EXCLUDE,
                ptCurrentPos: point,
                rcArea: excl,
            };
            let _ = ImmSetCandidateWindow(himc, &candf);
            let _ = ImmReleaseContext(hwnd, himc);
        }
    }

    /// v0.4.7: query the OS for AC vs battery power. Called at App::new
    /// (baseline probe) and on every WM_POWERBROADCAST(PBT_APMPOWERSTATUSCHANGE).
    /// Failure returns `PowerSource::Unknown`, which the ambient cadence
    /// (`WindowState::motion_frame_interval_ms`) treats as "AC-equivalent"
    /// (no throttle) — safe default per
    /// spec §5.1 Review Focus #4.
    #[cfg(target_os = "windows")]
    pub fn query_power_source() -> PowerSource {
        let mut status = SYSTEM_POWER_STATUS::default();
        unsafe {
            if GetSystemPowerStatus(&mut status).is_err() {
                tracing::debug!("GetSystemPowerStatus failed; defaulting to PowerSource::Unknown");
                return PowerSource::Unknown;
            }
            match status.ACLineStatus {
                0 => PowerSource::Battery,
                1 => PowerSource::Ac,
                _ => PowerSource::Unknown, // 255 = Unknown per MS docs
            }
        }
    }

    /// v0.4.7: mark a specific rect (in DIPs) dirty instead of the whole
    /// client area. `dpi` is the current present scale — the DIP rect is
    /// converted to a physical `RECT` via `dip_rect_to_physical`.
    #[cfg(target_os = "windows")]
    pub fn invalidate_body_rect(&self, rect_dip: noriba_gallery::primitives::Rect, dpi: f32) {
        let (left, top, right, bottom) = dip_rect_to_physical(rect_dip, dpi);
        let win_rect = RECT {
            left,
            top,
            right,
            bottom,
        };
        test_invalidations::record(self.hwnd, true);
        frame_flags::of(self.hwnd).note_explicit();
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), Some(&win_rect), false);
        }
    }

    /// v0.4.7: query the current update region as a DIP rect, or `None`
    /// if the region is empty. Used by `App::render` to decide whether
    /// to bracket `walk_and_draw` with a `PushAxisAlignedClip`.
    #[cfg(target_os = "windows")]
    pub fn get_update_rect(&self, dpi: f32) -> Option<noriba_gallery::primitives::Rect> {
        let mut rect = RECT::default();
        // `false` = do not erase background; matches the wnd_proc's
        // existing InvalidateRect(..., false) call.
        let non_empty = unsafe { GetUpdateRect(self.hwnd, Some(&mut rect), false).as_bool() };
        if !non_empty {
            return None;
        }
        // Also treat a degenerate rect as "no partial update"
        if rect.right <= rect.left || rect.bottom <= rect.top {
            return None;
        }
        let dpi = dpi.max(0.01);
        Some(noriba_gallery::primitives::Rect::new(
            rect.left as f32 / dpi,
            rect.top as f32 / dpi,
            (rect.right - rect.left) as f32 / dpi,
            (rect.bottom - rect.top) as f32 / dpi,
        ))
    }

    /// v0.5.0-mac.5b: Windows keeps full-area blink repaints (v0.4.7 §9.1:
    /// `FLIP_SEQUENTIAL` without `Present1` dirty rects cannot preserve the
    /// rest of the back buffer).
    #[cfg(target_os = "windows")]
    pub fn supports_partial_redraw(&self) -> bool {
        false
    }

    /// Read the system clipboard's `CF_UNICODETEXT` payload, if any.
    pub fn read_clipboard_text(&self) -> Option<String> {
        if let Some(text) = test_clipboard::read(self.hwnd) {
            return text;
        }
        crate::clipboard::read_text(self.hwnd)
    }

    /// Write `text` to the system clipboard as `CF_UNICODETEXT`.
    /// Returns whether the write succeeded.
    pub fn write_clipboard_text(&self, text: &str) -> bool {
        if test_clipboard::write(self.hwnd, text) {
            return true;
        }
        crate::clipboard::write_text(self.hwnd, text)
    }

    /// Open `url` (an `http(s)` link from the viewer page) in the default
    /// browser via `ShellExecuteW`'s "open" verb. Best effort: a failure is
    /// only logged. Test windows record the URL instead.
    pub fn open_url(&self, url: &str) {
        use windows::Win32::UI::Shell::ShellExecuteW;

        let Some(url) = crate::viewer::url::validate_web_url(url) else {
            tracing::warn!(
                url = %crate::viewer::url::redacted_for_log(url),
                "refused to open a URL that is not plain http(s)"
            );
            return;
        };
        let url = url.as_str();
        if test_urls::record(self.hwnd, url) {
            return;
        }
        let url_wide: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        let result = unsafe {
            ShellExecuteW(
                Some(self.hwnd),
                w!("open"),
                PCWSTR(url_wide.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if result.0 as isize <= 32 {
            tracing::warn!(
                url = %crate::viewer::url::redacted_for_log(url),
                "ShellExecuteW failed to open the URL"
            );
        }
    }

    /// Open `path` (the crash reports directory) in Explorer via
    /// `ShellExecuteW`'s "open" verb (the startup-crash notification click).
    /// Failure is logged and otherwise ignored — the user can retry from `--crash-reports` if the
    /// folder never opens.
    pub fn open_reports_folder(&self, path: &std::path::Path) {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::core::PCWSTR;

        if test_folders::record(self.hwnd, path) {
            return;
        }

        let path_wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let verb_wide: Vec<u16> = "open\0".encode_utf16().collect();

        let result = unsafe {
            ShellExecuteW(
                Some(self.hwnd),
                PCWSTR(verb_wide.as_ptr()),
                PCWSTR(path_wide.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        // ShellExecuteW returns a pseudo-HINSTANCE; per Win32 docs, a
        // value <= 32 indicates failure (one of the SE_ERR_* codes).
        if (result.0 as isize) <= 32 {
            tracing::warn!(
                ?path,
                code = result.0 as isize,
                "ShellExecuteW failed to open crash reports folder"
            );
        }
    }

    /// Create a hidden, message-only-ish test window backed by a
    /// trivial `DefWindowProcW` — no app message routing, just enough
    /// of a real `HWND` for headless integration tests that need to
    /// construct a `GraphicsDevice`/`RenderSurface` or exercise
    /// clipboard/IME plumbing without a live event loop.
    #[cfg(target_os = "windows")]
    #[doc(hidden)]
    pub fn create_test() -> Result<Self, WindowError> {
        unsafe extern "system" fn test_wnd_proc(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> windows::Win32::Foundation::LRESULT {
            if msg == windows::Win32::UI::WindowsAndMessaging::WM_NCDESTROY {
                viewer_slots::remove(hwnd);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }

        let hinstance: HINSTANCE = unsafe { GetModuleHandleW(None) }
            .map_err(|e| WindowError::Class(e.to_string()))?
            .into();
        let class_name = w!("NoribaTestWindowClass");
        let wnd_class = WNDCLASSW {
            lpfnWndProc: Some(test_wnd_proc),
            hInstance: hinstance,
            lpszClassName: class_name,
            ..Default::default()
        };
        unsafe {
            let _ = RegisterClassW(&wnd_class);
        }
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class_name,
                w!("NoribaTest"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                800,
                600,
                None,
                None,
                Some(hinstance),
                None,
            )
        }
        .map_err(|e| WindowError::Create(e.to_string()))?;
        test_clipboard::register(hwnd);
        test_invalidations::register(hwnd);
        test_quits::register(hwnd);
        test_folders::register(hwnd);
        test_urls::register(hwnd);
        open_path::register(hwnd);
        os_notify::register_test_window(hwnd);
        status_item::register_test_window(hwnd);
        appearance::register_test_window(hwnd);
        viewer_slots::reset(hwnd);
        test_activations::register(hwnd);
        Ok(Self { hwnd })
    }

    /// A hidden test window whose class uses the real `wnd_proc`, so tests can
    /// send OS messages through noriba's translation layer (v0.4.17). Install a
    /// handler with `test_synth::install_handler_for_test`. Registered with the
    /// same in-memory clipboard / invalidation / quit records as `create_test`.
    #[doc(hidden)]
    pub fn create_test_with_real_proc() -> Result<Self, WindowError> {
        Self::create_real_proc_test_window(false)
    }

    /// Like `create_test_with_real_proc`, but shown without activation as a
    /// no-activate tool window (no taskbar button), for checks that need a
    /// visible window: update regions, minimize / restore, placement.
    #[doc(hidden)]
    pub fn create_test_with_real_proc_shown() -> Result<Self, WindowError> {
        Self::create_real_proc_test_window(true)
    }

    fn create_real_proc_test_window(shown: bool) -> Result<Self, WindowError> {
        static REGISTER: std::sync::Once = std::sync::Once::new();
        let hinstance: HINSTANCE = unsafe { GetModuleHandleW(None) }
            .map_err(|e| WindowError::Class(e.to_string()))?
            .into();
        let class_name = w!("noribaTestRealProcClass");
        REGISTER.call_once(|| unsafe {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc::wnd_proc),
                hInstance: hinstance,
                lpszClassName: class_name,
                style: CS_HREDRAW | CS_VREDRAW,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                ..Default::default()
            };
            // A failure surfaces as CreateWindowExW's error below.
            let _ = RegisterClassW(&wc);
        });
        // Every real-proc test window is a no-activate tool window, so even a
        // minimized one never puts a button on the user's taskbar.
        let ex_style = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                class_name,
                w!("NoribaRealProcTest"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                800,
                600,
                None,
                None,
                Some(hinstance),
                None,
            )
        }
        .map_err(|e| WindowError::Create(e.to_string()))?;
        unsafe {
            DragAcceptFiles(hwnd, true);
            if shown {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
        }
        test_clipboard::register(hwnd);
        test_invalidations::register(hwnd);
        test_quits::register(hwnd);
        test_folders::register(hwnd);
        test_urls::register(hwnd);
        open_path::register(hwnd);
        os_notify::register_test_window(hwnd);
        status_item::register_test_window(hwnd);
        appearance::register_test_window(hwnd);
        viewer_slots::reset(hwnd);
        test_activations::register(hwnd);
        Ok(Self { hwnd })
    }
}

/// In-memory clipboards for the hidden windows made by `Window::create_test`
/// (mirrors macOS `Window::headless`): tests must never read or overwrite the
/// real Windows clipboard. A real window is never registered, so its
/// clipboard calls always reach the OS.
mod test_clipboard {
    use std::collections::HashMap;
    use std::sync::{Mutex, PoisonError};

    use windows::Win32::Foundation::HWND;

    static CLIPBOARDS: Mutex<Option<HashMap<isize, Option<String>>>> = Mutex::new(None);

    fn key(hwnd: HWND) -> isize {
        hwnd.0 as isize
    }

    pub(super) fn register(hwnd: HWND) {
        CLIPBOARDS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(HashMap::new)
            .insert(key(hwnd), None);
    }

    /// `None` = not a test window; `Some(text)` = the in-memory content.
    pub(super) fn read(hwnd: HWND) -> Option<Option<String>> {
        CLIPBOARDS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(|m| m.get(&key(hwnd)).cloned())
    }

    /// Returns whether `hwnd` is a test window (and so was written in memory).
    pub(super) fn write(hwnd: HWND, text: &str) -> bool {
        let mut guard = CLIPBOARDS.lock().unwrap_or_else(PoisonError::into_inner);
        match guard.as_mut().and_then(|m| m.get_mut(&key(hwnd))) {
            Some(slot) => {
                *slot = Some(text.to_owned());
                true
            }
            None => false,
        }
    }
}

/// Test-only record of how a test window was invalidated (whole client vs a
/// sub-rect), so tests can observe what a hidden window's update region
/// cannot show. Only windows made by `Window::create_test` are registered;
/// real windows pay one relaxed atomic load per invalidate.
mod test_invalidations {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, PoisonError};

    use windows::Win32::Foundation::HWND;

    static ANY: AtomicBool = AtomicBool::new(false);
    /// hwnd -> (full invalidates, body-rect invalidates)
    static COUNTS: Mutex<Option<HashMap<isize, (u32, u32)>>> = Mutex::new(None);

    pub(super) fn register(hwnd: HWND) {
        COUNTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(HashMap::new)
            .insert(hwnd.0 as isize, (0, 0));
        ANY.store(true, Ordering::Relaxed);
    }

    pub(super) fn record(hwnd: HWND, body_rect: bool) {
        if !ANY.load(Ordering::Relaxed) {
            return;
        }
        let mut guard = COUNTS.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(c) = guard.as_mut().and_then(|m| m.get_mut(&(hwnd.0 as isize))) {
            if body_rect {
                c.1 += 1;
            } else {
                c.0 += 1;
            }
        }
    }

    pub(super) fn counts(hwnd: HWND) -> (u32, u32) {
        COUNTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(|m| m.get(&(hwnd.0 as isize)).copied())
            .unwrap_or((0, 0))
    }
}

/// Test-only count of `post_quit` calls per test window, so tests can see
/// a quit request without a message loop (`PostQuitMessage` only sets a
/// per-thread flag). Only `Window::create_test` windows are registered.
mod test_quits {
    use std::collections::HashMap;
    use std::sync::{Mutex, PoisonError};

    use windows::Win32::Foundation::HWND;

    static COUNTS: Mutex<Option<HashMap<isize, u32>>> = Mutex::new(None);

    pub(super) fn register(hwnd: HWND) {
        COUNTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(HashMap::new)
            .insert(hwnd.0 as isize, 0);
    }

    pub(super) fn record(hwnd: HWND) {
        let mut guard = COUNTS.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(c) = guard.as_mut().and_then(|m| m.get_mut(&(hwnd.0 as isize))) {
            *c += 1;
        }
    }

    pub(super) fn count(hwnd: HWND) -> u32 {
        COUNTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(|m| m.get(&(hwnd.0 as isize)).copied())
            .unwrap_or(0)
    }
}

/// v0.4.21: single-instance activation requests that reached a window made
/// by `Window::create_test*`, which records them instead of taking the
/// foreground.
mod test_activations {
    use std::collections::HashMap;
    use std::sync::{Mutex, PoisonError};

    use windows::Win32::Foundation::HWND;

    static COUNTS: Mutex<Option<HashMap<isize, u32>>> = Mutex::new(None);

    pub(super) fn register(hwnd: HWND) {
        COUNTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(HashMap::new)
            .insert(hwnd.0 as isize, 0);
    }

    /// Records a request and returns true when `hwnd` is a test window.
    pub(super) fn record(hwnd: HWND) -> bool {
        let mut guard = COUNTS.lock().unwrap_or_else(PoisonError::into_inner);
        match guard.as_mut().and_then(|m| m.get_mut(&(hwnd.0 as isize))) {
            Some(c) => {
                *c += 1;
                true
            }
            None => false,
        }
    }

    pub(super) fn count(hwnd: HWND) -> u32 {
        COUNTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(|m| m.get(&(hwnd.0 as isize)).copied())
            .unwrap_or(0)
    }
}

/// Test-only record of `open_reports_folder` calls on test windows, which
/// must never start a real Explorer. Only `Window::create_test*` windows are
/// registered; a real window always reaches `ShellExecuteW`.
mod test_folders {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, PoisonError};

    use windows::Win32::Foundation::HWND;

    static OPENED: Mutex<Option<HashMap<isize, Vec<PathBuf>>>> = Mutex::new(None);

    pub(super) fn register(hwnd: HWND) {
        OPENED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(HashMap::new)
            .insert(hwnd.0 as isize, Vec::new());
    }

    pub(super) fn is_registered(hwnd: HWND) -> bool {
        OPENED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_some_and(|m| m.contains_key(&(hwnd.0 as isize)))
    }

    /// Records `path` and returns true when `hwnd` is a test window.
    pub(super) fn record(hwnd: HWND, path: &Path) -> bool {
        let mut guard = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
        match guard.as_mut().and_then(|m| m.get_mut(&(hwnd.0 as isize))) {
            Some(list) => {
                list.push(path.to_path_buf());
                true
            }
            None => false,
        }
    }

    pub(super) fn opened(hwnd: HWND) -> Vec<PathBuf> {
        OPENED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(|m| m.get(&(hwnd.0 as isize)).cloned())
            .unwrap_or_default()
    }
}

/// Test-only record of `open_url` calls on test windows, which must never
/// start a real browser (same registration rule as `test_folders`).
mod test_urls {
    use std::collections::HashMap;
    use std::sync::{Mutex, PoisonError};

    use windows::Win32::Foundation::HWND;

    static OPENED: Mutex<Option<HashMap<isize, Vec<String>>>> = Mutex::new(None);

    pub(super) fn register(hwnd: HWND) {
        OPENED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(HashMap::new)
            .insert(hwnd.0 as isize, Vec::new());
    }

    /// Records `url` and returns true when `hwnd` is a test window.
    pub(super) fn record(hwnd: HWND, url: &str) -> bool {
        let mut guard = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
        match guard.as_mut().and_then(|m| m.get_mut(&(hwnd.0 as isize))) {
            Some(list) => {
                list.push(url.to_owned());
                true
            }
            None => false,
        }
    }

    pub(super) fn opened(hwnd: HWND) -> Vec<String> {
        OPENED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(|m| m.get(&(hwnd.0 as isize)).cloned())
            .unwrap_or_default()
    }
}

/// v0.4.19 native modal windows (`modal.rs`). `App` declares the modal
/// stack it wants and draws into the windows; everything native lives in
/// `modal`.
impl Window {
    /// Ask for one native modal window per entry of `specs` (bottom to top),
    /// owned by this window. Applied once the current message dispatch
    /// returns (immediately when none is running). `fonts` is shared with
    /// each modal's render target so text shapes like the main window's.
    pub fn set_modal_surfaces(
        &self,
        specs: Vec<modal::ModalSurfaceSpec>,
        fonts: Option<std::rc::Rc<noriba_render::d2d::DWriteFontLoader>>,
    ) {
        modal::set_surfaces(self.hwnd, specs, fonts);
    }

    /// Whether the top modal is shown in a native window (asked for and
    /// not fallen back to inline after a creation failure).
    pub fn modal_surface_is_native(&self) -> bool {
        modal::is_native(self.hwnd)
    }

    /// How many native modal windows currently exist.
    pub fn modal_surface_count(&self) -> usize {
        modal::surface_count(self.hwnd)
    }

    /// HWND of the native modal window at stack `index`.
    pub fn modal_surface_hwnd(&self, index: usize) -> Option<HWND> {
        modal::surface_hwnd(self.hwnd, index)
    }

    /// Test-only: the client size (DIPs) the native modal window at `index`
    /// was created or last resized with.
    #[doc(hidden)]
    pub fn test_modal_surface_size_dip(&self, index: usize) -> Option<(f32, f32)> {
        modal::surface_size_dip(self.hwnd, index)
    }

    /// DPI scale of the top native modal window (its own monitor's).
    pub fn modal_surface_scale(&self) -> Option<f32> {
        modal::top_scale(self.hwnd)
    }

    /// Mark every native modal window dirty.
    pub fn invalidate_modal_surfaces(&self) {
        modal::invalidate_all(self.hwnd);
    }

    /// Draw one frame into the native modal window at `index`; `f` gets
    /// the canvas and the client size in DIPs. `Ok(false)` when that
    /// window does not exist (yet).
    pub fn draw_modal_surface(
        &self,
        index: usize,
        f: impl FnOnce(&mut dyn noriba_render::Canvas, (f32, f32)),
    ) -> Result<bool, noriba_render::RenderError> {
        modal::draw(self.hwnd, index, f)
    }

    /// Test-only: make the next native modal window creation on this
    /// thread fail, to exercise the inline fallback.
    #[doc(hidden)]
    pub fn test_fail_next_modal_surface() {
        modal::test_seams::fail_next_creation();
    }
}

/// Whether `hwnd` was made by `Window::create_test*` (v0.4.19: native modal
/// windows owned by a test window never activate or show a taskbar button).
pub(crate) fn is_test_window(hwnd: HWND) -> bool {
    test_folders::is_registered(hwnd)
}

impl Window {
    /// Test-only: whether a `WM_MOUSELEAVE` is armed for this window (#3,
    /// `leave_tracking`; test windows record the arm without the Win32 call).
    #[doc(hidden)]
    pub fn test_mouse_leave_armed(&self) -> bool {
        leave_tracking::is_armed(self.hwnd)
    }

    /// Test-only: how many times `post_quit` was called on a window made by
    /// `create_test` (zero for any other window).
    #[doc(hidden)]
    pub fn test_quit_requests(&self) -> u32 {
        test_quits::count(self.hwnd)
    }

    /// Test-only: how many single-instance activation requests (v0.4.21)
    /// reached a window made by `create_test*` (zero for any other window).
    #[doc(hidden)]
    pub fn test_activation_requests(&self) -> u32 {
        test_activations::count(self.hwnd)
    }

    /// Test-only: post the single-instance activation request to this
    /// window exactly as a second noriba process does.
    #[doc(hidden)]
    pub fn test_request_activation(&self) {
        single_instance::request_activation(self.hwnd, std::process::id());
    }

    /// Test-only (v0.4.24): give a `create_test*` window the production
    /// menu bar. Real windows get it in `create`.
    #[doc(hidden)]
    pub fn test_install_menu(&self) {
        menu::install(self.hwnd).expect("install the menu bar");
    }

    /// Test-only: the folders `open_reports_folder` was asked to open on a
    /// window made by `create_test*` (empty for any other window).
    #[doc(hidden)]
    pub fn test_opened_folders(&self) -> Vec<std::path::PathBuf> {
        test_folders::opened(self.hwnd)
    }

    /// Enable the viewer WebView for this window (v0.5.0): created lazily on
    /// the first visible declaration, with its user data in `cfg.data_dir`.
    pub fn configure_viewer(&self, cfg: viewer::ViewerHostConfig) {
        viewer::configure(self.hwnd, cfg);
    }

    /// Declare the viewer page for this frame (`None`: no viewer). The slot
    /// keeps it for tests; the viewer host drives the WebView from it.
    pub fn set_viewer_surface(&self, spec: Option<crate::viewer::surface::ViewerSurfaceSpec>) {
        viewer_slots::of(self.hwnd).set(spec.clone());
        viewer::declare(self.hwnd, spec);
    }

    /// The page is ready: forget the last pushed document so the next
    /// declaration resends it.
    pub fn reset_viewer_pushed(&self) {
        viewer_slots::of(self.hwnd).reset_pushed();
        viewer::page_reset(self.hwnd);
    }

    /// Test-only: where the viewer WebView is (`"idle"` / `"creating"` /
    /// `"ready"` / `"failed"`).
    #[doc(hidden)]
    pub fn test_viewer_phase(&self) -> &'static str {
        viewer::test_seams::phase(self.hwnd)
    }

    /// Test-only (the exit test's control): keep the viewer WebView alive
    /// past this window's destruction until the thread ends.
    #[doc(hidden)]
    pub fn test_viewer_leak_past_destroy(&self) {
        viewer::test_seams::leak_past_destroy(self.hwnd)
    }

    /// Test-only: make the next viewer WebView creation fail as `f` says
    /// (the text the body shows is the real one). Distinct from
    /// `test_viewer_failure`, which reads why a creation failed.
    #[doc(hidden)]
    pub fn test_fail_next_viewer(&self, f: ViewerFailure) {
        viewer::test_seams::inject_failure(self.hwnd, f)
    }

    /// Test-only: report a dead page process as the WebView2 callback would.
    #[doc(hidden)]
    pub fn test_viewer_process_failed(&self) {
        viewer::test_seams::process_failed(self.hwnd)
    }

    /// Test-only: report a dead browser process as the callback would.
    #[doc(hidden)]
    pub fn test_viewer_browser_failed(&self) {
        viewer::test_seams::browser_failed(self.hwnd)
    }

    /// Test-only: viewer callback results queued and not yet applied.
    #[doc(hidden)]
    pub fn test_viewer_internal_pending(&self) -> usize {
        viewer::test_seams::internal_pending(self.hwnd)
    }

    /// Test-only: why creating the viewer WebView failed.
    #[doc(hidden)]
    pub fn test_viewer_failure(&self) -> Option<String> {
        viewer::test_seams::failure(self.hwnd)
    }

    /// Test-only: `(runtime version, browser process id)` of the ready
    /// viewer WebView.
    #[doc(hidden)]
    pub fn test_viewer_runtime(&self) -> Option<(String, u32)> {
        viewer::test_seams::runtime(self.hwnd)
    }

    /// Test-only: the client-pixel rect the WebView's bounds last received.
    #[doc(hidden)]
    pub fn test_viewer_bounds_px(&self) -> Option<(i32, i32, i32, i32)> {
        viewer::test_seams::bounds_px(self.hwnd)
    }

    /// Test-only: what the WebView's `SetIsVisible` last received.
    #[doc(hidden)]
    pub fn test_viewer_visible(&self) -> Option<bool> {
        viewer::test_seams::visible(self.hwnd)
    }

    /// Test-only: run `js` in the viewer page (`None` before the WebView
    /// exists); the result arrives through `test_viewer_eval_result`.
    #[doc(hidden)]
    pub fn test_viewer_eval_start(&self, js: &str) -> Option<u64> {
        viewer::test_seams::eval_start(self.hwnd, js)
    }

    /// Test-only: the JSON result of a `test_viewer_eval_start` script.
    #[doc(hidden)]
    pub fn test_viewer_eval_result(&self, id: u64) -> Option<String> {
        viewer::test_seams::eval_result(self.hwnd, id)
    }

    /// Test-only: queue a viewer event for the handler, on the same queue
    /// the WebView2 callbacks use (delivered by `WM_NORIBA_VIEWER`).
    #[doc(hidden)]
    pub fn test_push_viewer_event(&self, ev: ViewerEvent) {
        viewer::test_seams::push_event(self.hwnd, ev)
    }

    /// Test-only: move real focus into the ready viewer page without a
    /// declaration (as a click would), so only its `GotFocus` reports it.
    #[doc(hidden)]
    pub fn test_viewer_move_focus_unannounced(&self) {
        viewer::test_seams::move_focus_unannounced(self.hwnd)
    }

    /// Test-only: apply what is queued for the viewer host now, without
    /// handing events to the handler.
    #[doc(hidden)]
    pub fn test_viewer_flush(&self) {
        viewer::test_seams::flush(self.hwnd)
    }

    /// Test-only: run `f` while the viewer host is taken out (as during a
    /// COM call made from inside the host that pumps messages).
    #[doc(hidden)]
    pub fn test_viewer_with_host_out(&self, f: impl FnOnce()) {
        viewer::test_seams::with_host_out(self.hwnd, f)
    }

    /// Test-only: the WebView2 environment exists and the controller's
    /// creation result has not been applied yet.
    #[doc(hidden)]
    pub fn test_viewer_awaiting_controller(&self) -> bool {
        viewer::test_seams::awaiting_controller(self.hwnd)
    }

    /// Test-only: keep the viewer controller's creation result queued and
    /// unapplied until `test_viewer_release_controller` (a fast browser
    /// process can complete inside the COM call that asked for it, so the
    /// same flush would apply it).
    #[doc(hidden)]
    pub fn test_viewer_hold_controller(&self) {
        viewer::test_seams::hold_controller(self.hwnd)
    }

    /// Test-only: stop holding the viewer controller and apply what is
    /// queued.
    #[doc(hidden)]
    pub fn test_viewer_release_controller(&self) {
        viewer::test_seams::release_controller(self.hwnd)
    }

    /// Test-only: the process ids of the ready viewer WebView's renderers.
    #[doc(hidden)]
    pub fn test_viewer_renderer_pids(&self) -> Vec<u32> {
        viewer::test_seams::renderer_pids(self.hwnd)
    }

    /// Test-only: make the next viewer WebView attach fail right after its
    /// visual was added to the window's tree.
    #[doc(hidden)]
    pub fn test_fail_next_viewer_attach(&self) {
        viewer::test_seams::inject_attach_failure(self.hwnd)
    }

    /// Test-only: whether the viewer page reported it is ready.
    #[doc(hidden)]
    pub fn test_viewer_page_ready(&self) -> bool {
        viewer::test_seams::page_ready(self.hwnd)
    }

    /// Test-only: the last declared viewer surface.
    #[doc(hidden)]
    pub fn test_viewer_surface(&self) -> Option<crate::viewer::surface::ViewerSurfaceSpec> {
        viewer_slots::of(self.hwnd).last()
    }

    /// Test-only: whether `hwnd` currently holds a viewer slot (per window,
    /// so tests creating windows in parallel cannot disturb the answer).
    #[doc(hidden)]
    pub fn test_viewer_slot_exists(hwnd: HWND) -> bool {
        viewer_slots::exists(hwnd)
    }

    /// Test-only: which (terminal, doc version) was last pushed.
    #[doc(hidden)]
    pub fn test_viewer_pushed(&self) -> Option<(crate::state::ids::TerminalId, u64)> {
        viewer_slots::of(self.hwnd).pushed()
    }

    /// Test-only: the URLs `open_url` was asked to open on a window made by
    /// `create_test*` (empty for any other window).
    #[doc(hidden)]
    pub fn test_opened_urls(&self) -> Vec<String> {
        test_urls::opened(self.hwnd)
    }

    /// Test-only: `(full invalidates, body-rect invalidates)` recorded for a
    /// window made by `create_test` (zero for any other window).
    #[doc(hidden)]
    pub fn test_invalidation_counts(&self) -> (u32, u32) {
        test_invalidations::counts(self.hwnd)
    }
}

mod ime_reader;
mod leave_tracking;
mod menu;
pub use ime_reader::{ImeReader, ImeReaderGuard, ImeStringKind, override_ime_reader_for_test};
pub use menu::menu_item_label;
mod dispatcher;
mod wnd_proc;
pub use wnd_proc::run_event_loop;
#[doc(hidden)]
pub mod test_synth;

#[doc(hidden)]
pub mod modal;
pub use modal::ModalSurfaceSpec;

mod runner;
pub use runner::Runner;

mod input;
pub use input::{
    MB_LEFT, MB_MIDDLE, MB_RIGHT, MOD_ALT, MOD_CMD, MOD_CTRL, MOD_SHIFT, MouseButton, modifiers,
};

pub mod single_instance;

mod browser;
pub mod viewer;
mod viewer_slots;

mod webview_common;
/// Test-only: the normal exit goes through `shutdown_webviews`, which closes
/// the browser first and balances COM once; calling this alone skips that.
#[doc(hidden)]
pub use browser::shutdown_all as shutdown_browsers;
pub use browser::{
    BrowserHostConfig, REQUIRED_INTERFACES as BROWSER_REQUIRED_INTERFACES,
    UPDATE_RUNTIME as BROWSER_UPDATE_RUNTIME,
};
pub use viewer::{ViewerEvent, ViewerFailure, ViewerHostConfig};

/// Before `main` returns (spike 2): close every browser WebView, then every
/// viewer WebView, then balance `CoInitializeEx` once. The single exit
/// point for WebView2: a host shut down on its own would leave the other
/// one without COM.
pub fn shutdown_webviews() {
    browser::shutdown_all();
    viewer::shutdown_all();
    webview_common::release_com();
}

#[cfg(test)]
mod tests;
