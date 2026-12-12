//! The Win32 `WindowHandler` (`Runner`) and `InputHost` (`WinInputHost`),
//! moved from `main_windows.rs` in v0.4.17 so tests can drive them through
//! the real `wnd_proc` (spec §3.2 C1). Behaviour unchanged.

use std::path::PathBuf;
use std::time::Duration;

use windows::Win32::UI::WindowsAndMessaging::{
    IDC_ARROW, IDC_HAND, IDC_SIZEWE, LoadCursorW, SetCursor,
};

use crate::app::{App, CursorShape, InputHost, InputRouter};
use crate::viewer::mouse::ViewerMouse;

use super::wnd_proc::is_ctrl_vk;

use super::{
    MOD_CTRL, MouseButton, ViewerEvent, Window, WindowHandler, arm_sync_watchdog,
    cancel_sync_watchdog, modifiers, wheel_scroll_lines,
};

/// Return the OS-configured double-click interval as a `Duration`.
/// Windows lets the user tune this in Mouse Settings; hard-coding 500ms
/// would be wrong for anyone who has cranked it up or down.
fn os_double_click_interval() -> Duration {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
    let ms = unsafe { GetDoubleClickTime() };
    // 0 shouldn't happen, but guard against it just in case.
    Duration::from_millis(ms.max(1) as u64)
}

/// The maximum pixel drift between two clicks for them to still count
/// as one double / triple click, taken from the system metrics so it
/// respects the user's DPI + accessibility settings.
fn os_double_click_slop() -> (i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXDOUBLECLK, SM_CYDOUBLECLK,
    };
    let x = unsafe { GetSystemMetrics(SM_CXDOUBLECLK) };
    let y = unsafe { GetSystemMetrics(SM_CYDOUBLECLK) };
    (x.max(1), y.max(1))
}

/// Override the cursor for the current message. Windows re-resolves the
/// cursor via `WM_SETCURSOR` (which `wnd_proc` leaves unhandled, so
/// `DefWindowProc` applies the window class's `IDC_ARROW`) before every
/// `WM_MOUSEMOVE`, so this must be called on every move rather than once
/// when entering/leaving the Splitter's hit region.
fn set_cursor(id: windows::core::PCWSTR) {
    unsafe {
        if let Ok(cursor) = LoadCursorW(None, id) {
            let _ = SetCursor(Some(cursor));
        }
    }
}

/// Win32 implementation of the OS services `InputRouter` needs.
struct WinInputHost {
    hwnd: windows::Win32::Foundation::HWND,
}

impl InputHost for WinInputHost {
    fn set_cursor(&mut self, shape: CursorShape) {
        match shape {
            CursorShape::Arrow => set_cursor(IDC_ARROW),
            CursorShape::ResizeLeftRight => set_cursor(IDC_SIZEWE),
            CursorShape::Hand => set_cursor(IDC_HAND),
            CursorShape::Page => match super::browser::page_cursor(self.hwnd)
                .or_else(|| super::viewer::page_cursor(self.hwnd))
            {
                Some(cursor) => unsafe {
                    let _ = SetCursor(Some(cursor));
                },
                None => set_cursor(IDC_ARROW),
            },
        }
    }
    fn double_click_interval(&self) -> Duration {
        os_double_click_interval()
    }
    fn double_click_slop(&self) -> (i32, i32) {
        os_double_click_slop()
    }
    fn live_modifiers(&self) -> u32 {
        modifiers()
    }
    fn arm_sync_watchdog(&mut self) {
        arm_sync_watchdog(self.hwnd);
    }
    fn cancel_sync_watchdog(&mut self) {
        cancel_sync_watchdog(self.hwnd);
    }
    fn forward_viewer_mouse(&mut self, ev: ViewerMouse) {
        super::viewer::send_mouse(self.hwnd, ev);
    }
    fn viewer_page_shown(&self) -> bool {
        super::viewer::is_shown(self.hwnd)
    }
    fn forward_browser_mouse(&mut self, ev: ViewerMouse) {
        super::browser::send_mouse(self.hwnd, ev);
    }
    fn browser_page_shown(&self) -> bool {
        super::browser::is_shown(self.hwnd)
    }
}
/// Bundles `App` with the shared `InputRouter` (spec §2.7) and its Win32
/// `InputHost`. Input handlers delegate to the router; only the
/// Windows-specific handlers (IMM32 composition, DPI, drag-and-drop,
/// power, wheel-settings refresh) talk to `App` directly.
#[doc(hidden)]
pub struct Runner {
    app: App,
    router: InputRouter,
    host: WinInputHost,
}

impl WindowHandler for Runner {
    fn on_paint(&mut self) {
        self.router.render_frame(&mut self.app, &mut self.host);
    }
    fn on_key_down(&mut self, vk: u32, mods: u32, repeat: u16) {
        // #3: a Ctrl press updates the link hover under a still pointer.
        if is_ctrl_vk(vk) {
            self.router
                .on_modifiers_changed(&mut self.app, &mut self.host, mods | MOD_CTRL);
        }
        self.router
            .route_key(&mut self.app, &mut self.host, vk, mods, false, repeat);
    }
    fn on_sys_key_down(&mut self, vk: u32, mods: u32, repeat: u16) {
        self.router
            .route_key(&mut self.app, &mut self.host, vk, mods, true, repeat);
    }
    fn on_sys_char(&mut self, ch: u16, repeat: u16) {
        self.router.on_sys_char(&mut self.app, ch, repeat);
    }
    fn on_key_up(&mut self, vk: u32) {
        self.router.on_key_up(&mut self.app, vk);
        if is_ctrl_vk(vk) {
            let mods = modifiers() & !MOD_CTRL;
            self.router
                .on_modifiers_changed(&mut self.app, &mut self.host, mods);
        }
    }
    fn on_menu_command(&mut self, tag: isize) {
        match crate::app::MenuCommand::from_tag(tag) {
            Some(cmd) => self.app.dispatch_menu(cmd),
            None => tracing::warn!(tag, "menu command with an unknown id"),
        }
        self.invalidate();
    }
    fn on_menu_item_enabled(&mut self, tag: isize) -> bool {
        crate::app::MenuCommand::from_tag(tag).is_some_and(|cmd| self.app.menu_item_enabled(cmd))
    }
    fn on_char(&mut self, ch: u16, repeat: u16) {
        self.router.on_char(&mut self.app, ch, repeat);
    }
    fn on_resize(&mut self, w: u32, h: u32) {
        self.app.resize(w, h);
        self.invalidate();
    }
    fn on_window_move(&mut self, _x: i32, _y: i32) {
        self.app.mark_settings_dirty();
    }
    fn on_close_request(&mut self) {
        self.app.on_close_request();
        self.invalidate();
    }
    fn on_ime_query_pos(&mut self) -> Option<(i32, i32)> {
        Some(self.app.ime_anchor_px())
    }
    fn on_ime_start(&mut self) {
        // A focused text field (a modal's or the v0.5.17 reply field) shows
        // the preedit itself: anchor the IME at its caret from the start.
        // Otherwise the terminal's inline preedit begins.
        if self.app.focused_text_field().is_some() {
            self.app.update_ime_windows_for_text_field();
        } else {
            self.app.begin_composition();
        }
        // Invalidate so the (empty) overlay is drawn immediately —
        // matches the visual cadence of typing before the first key
        // extends the preedit.
        self.invalidate();
    }
    fn on_ime_composition(&mut self, text: String, attrs: Vec<u8>, cursor_wchar: usize) {
        self.app.update_composition(text, attrs, cursor_wchar);
        self.invalidate();
    }
    fn on_widget_ime_composition(
        &mut self,
        text: String,
        attrs: Vec<u8>,
        clauses: Vec<u32>,
        cursor_wchar: usize,
    ) {
        // `App::on_widget_ime_composition_with_clauses` resolves the
        // destination from `AppState::focused_widget` (main terminal vs. a
        // modal's `TextField`) — see spec §3.5 — and validates `clauses`.
        self.app
            .on_widget_ime_composition_with_clauses(text, attrs, clauses, cursor_wchar);
        self.invalidate();
    }
    fn on_ime_result(&mut self, text: String) {
        self.app.on_widget_ime_result(text);
        // The committed bytes will drive a repaint via WM_NORIBA_WAKE
        // once the shell echoes them, but invalidate now too so the
        // overlay disappears without a shell-echo delay.
        self.invalidate();
    }
    fn on_ime_end(&mut self) {
        self.app.on_widget_ime_end();
        self.invalidate();
    }
    fn on_ime_query_char_pos(&mut self, char_pos: u32) -> Option<(i32, i32, i32, i32)> {
        self.app.composition_char_pixel_pos(char_pos)
    }
    fn on_ime_document_feed(&mut self) -> Option<String> {
        self.app.document_feed_context()
    }
    fn on_blink_tick(&mut self) {
        self.router.on_blink_tick(&mut self.app);
    }
    fn on_anim_tick(&mut self) {
        self.router.on_anim_tick(&mut self.app);
    }
    fn on_deadline(&mut self) {
        self.router.on_deadline(&mut self.app);
    }
    fn on_wheel(&mut self, delta_raw: i32, x: i32, y: i32, mods: u32) {
        self.router
            .on_wheel(&mut self.app, &mut self.host, delta_raw, x, y, mods);
    }
    fn on_hwheel(&mut self, delta_raw: i32, x: i32, y: i32) {
        self.router
            .on_hwheel(&mut self.app, &mut self.host, delta_raw, x, y);
    }
    fn on_settings_wheel_changed(&mut self) {
        // The user changed "Roll the mouse wheel to scroll" in Settings;
        // refresh App's cached lines-per-notch so the next wheel event
        // honors the new value (no restart required).
        self.app.set_scroll_lines(wheel_scroll_lines());
    }
    fn on_mouse_down(&mut self, button: MouseButton, x: i32, y: i32, mods: u32) {
        self.router
            .on_mouse_down(&mut self.app, &mut self.host, button, x, y, mods);
    }
    fn on_mouse_move(&mut self, x: i32, y: i32, buttons: u32, mods: u32) {
        self.router
            .on_mouse_move(&mut self.app, &mut self.host, x, y, buttons, mods);
    }
    fn on_mouse_up(&mut self, button: MouseButton, x: i32, y: i32) {
        self.router
            .on_mouse_up(&mut self.app, &mut self.host, button, x, y);
    }
    fn on_mouse_leave(&mut self) {
        self.router.on_mouse_leave(&mut self.app, &mut self.host);
    }
    fn on_dpi_changed(&mut self, scale: f32, _suggested_rect: (i32, i32, i32, i32)) {
        // The `WM_DPICHANGED` handler in `window.rs` has already applied
        // the OS-supplied suggested rect via `SetWindowPos`, preserving
        // the perceived (DIP) window size across the monitor change.
        // All we owe here is a DPI update to the render surface and
        // painter; the widget tree reflows on the next frame via
        // `resize_all_project_sessions_to_layout`.
        self.app.rescale(scale);
        self.app.refresh_ime_windows();
        self.invalidate();
    }
    fn on_drop_files(&mut self, paths: Vec<PathBuf>, x: i32, y: i32) {
        self.app.on_drop_files(paths, x, y);
        self.invalidate();
    }
    fn on_activate(&mut self, active: bool) {
        // #352: Alt-Tab away never delivers the Ctrl release.
        if !active {
            self.router.on_focus_lost(&mut self.app);
        }
        self.app.set_window_focus(active);
    }
    fn on_minimize(&mut self) {
        self.app.set_window_minimized(true);
    }
    fn on_restore(&mut self) {
        self.app.set_window_minimized(false);
    }
    fn on_power_change(&mut self) {
        self.app.set_power_source(Window::query_power_source());
    }
    fn on_modal_paint(&mut self, index: usize) {
        self.app.render_modal_surface(index);
    }
    fn on_modal_close_request(&mut self, index: usize) {
        self.app.on_modal_close_request(index);
    }
    fn on_modal_surfaces_changed(&mut self) {
        self.app.on_modal_surfaces_changed();
    }
    fn on_os_notification_clicked(&mut self, key: crate::os_notify::NotifyKey) {
        self.app.on_os_notification_key_clicked(key);
        self.invalidate();
    }
    fn on_os_appearance_changed(&mut self) {
        self.app.on_os_appearance_changed();
    }
    fn on_status_item_input(&mut self, input: crate::status_item::StatusItemInput) {
        self.app.on_status_item_input(input);
    }
    fn on_status_popup_paint(&mut self) {
        self.app.render_status_popup();
    }
    fn on_browser_event(
        &mut self,
        tid: crate::state::ids::TerminalId,
        generation: u64,
        ev: crate::browser::event::BrowserEvent,
    ) {
        self.app.on_browser_event(tid, generation, ev);
    }
    fn on_viewer_event(&mut self, ev: ViewerEvent) {
        match ev {
            ViewerEvent::Created => self.app.on_viewer_webview_created(),
            ViewerEvent::Unavailable(msg) => self.app.set_viewer_platform_error(Some(msg)),
            ViewerEvent::PageMessage(json) => self.app.on_viewer_message(&json),
            ViewerEvent::Focus(f) => self.app.on_viewer_platform_focus(f),
            ViewerEvent::KeyDown { vk, mods, sys } => {
                self.router
                    .route_key_from_page(&mut self.app, &mut self.host, vk, mods, sys);
            }
            ViewerEvent::KeyUp { vk } => self.router.on_key_up(&mut self.app, vk),
        }
    }
}

impl Runner {
    /// Wrap `app` for the event loop; the host targets `app`'s window.
    pub fn new(app: App) -> Self {
        let hwnd = app.window().hwnd();
        Self {
            app,
            router: InputRouter::new(),
            host: WinInputHost { hwnd },
        }
    }

    pub fn app(&self) -> &App {
        &self.app
    }

    pub fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }

    /// Shared helper for the handlers that don't render directly. Marks the
    /// client area dirty so Windows schedules a WM_PAINT.
    fn invalidate(&self) {
        self.app.window().invalidate();
    }
}
