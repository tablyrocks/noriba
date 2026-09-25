#![cfg(target_os = "windows")]
#![windows_subsystem = "windows"]

use std::fs::File;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use noriba_config::Config;
use noriba_gallery::primitives::KeyMods;
use noriba_gui::app::{App, AppError, ClickRoute, WheelOutcome, mode_for_click_count};
use noriba_gui::dispatch;
use noriba_gui::input::{char_to_key_event, vk_to_key_event};
use noriba_gui::state::shell_choice::ShellChoice;
use noriba_gui::window::{
    self as window, MB_LEFT, MOD_ALT, MOD_CTRL, MOD_SHIFT, MouseButton, WidgetId, Window,
    WindowHandler, arm_sync_watchdog, cancel_sync_watchdog, run_event_loop, set_anim_tick_awake,
};
use noriba_gui::{cli, clipboard};
use noriba_input::CharDecoder;
use windows::Win32::UI::WindowsAndMessaging::{IDC_ARROW, IDC_SIZEWE, LoadCursorW, SetCursor};

/// VK_V - virtual-key for the "V" key. Reserved for the Ctrl+Shift+V paste
/// shortcut (Ctrl+V alone is left to the shell so PSReadLine / readline can
/// bind it as usual).
const VK_V: u32 = 0x56;
/// VK_C - virtual-key for the "C" key. Reserved for the Ctrl+Shift+C copy
/// shortcut. Bare Ctrl+C stays with the shell as SIGINT.
const VK_C: u32 = 0x43;
/// VK_PRIOR / VK_NEXT — Win32 virtual keys for PageUp / PageDown. Kept
/// alongside `VK_V` so the shortcut table lives in one place.
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;

fn is_paste_shortcut(vk: u32, mods: u32) -> bool {
    vk == VK_V && (mods & MOD_CTRL) != 0 && (mods & MOD_SHIFT) != 0
}

fn is_copy_shortcut(vk: u32, mods: u32) -> bool {
    vk == VK_C && (mods & MOD_CTRL) != 0 && (mods & MOD_SHIFT) != 0
}

fn is_scroll_page_up_shortcut(vk: u32, mods: u32) -> bool {
    vk == VK_PRIOR && (mods & MOD_SHIFT) != 0
}

fn is_scroll_page_down_shortcut(vk: u32, mods: u32) -> bool {
    vk == VK_NEXT && (mods & MOD_SHIFT) != 0
}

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

/// Index into `Runner::pressed_route`. `MouseButton` carries no explicit
/// discriminants (and Windows only wires WM_LBUTTONDOWN/UP today — see
/// `pressed_route`'s doc), so map explicitly rather than relying on
/// `as usize`.
fn button_idx(b: MouseButton) -> usize {
    match b {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
    }
}

/// Translate the window layer's `MouseButton` (bin-side, Win32-facing)
/// into `dispatch`'s copy (lib-side, free of `windows-rs`).
fn gui_to_dispatch_button(b: MouseButton) -> dispatch::MouseButton {
    match b {
        MouseButton::Left => dispatch::MouseButton::Left,
        MouseButton::Middle => dispatch::MouseButton::Middle,
        MouseButton::Right => dispatch::MouseButton::Right,
    }
}

/// Direction of a Ctrl+Shift+←/→ project-cycle step.
#[derive(Debug, Clone, Copy)]
enum CycleDirection {
    Prev,
    Next,
}

/// In-progress Ctrl+Shift+←/→ project cycle. Created on the first press
/// and dropped once committed (Ctrl release, Task 17) or superseded by a
/// modal-opening shortcut (spec §3.4).
struct ProjectCycle {
    /// MRU order captured at cycle start and frozen for its duration, so
    /// successive presses index into a stable list rather than the live
    /// (mutation-in-progress) `AppState.projects` order.
    snapshot: Vec<noriba_gui::state::ids::ProjectId>,
    /// Index into `snapshot` of the project the cycle is currently
    /// previewing. Advances by +/-1 with wraparound per press.
    current: usize,
}

struct Runner {
    app: App,
    char_decoder: CharDecoder,
    hwnd: windows::Win32::Foundation::HWND,
    /// Set when a WM_KEYDOWN was handled as a terminal-level shortcut
    /// (currently Ctrl+Shift+V paste and Ctrl+Shift+C copy). Windows
    /// still turns the key into a WM_CHAR via `TranslateMessage`, so
    /// without this flag Ctrl+V's SYN (0x16) or Ctrl+C's ETX (0x03)
    /// would race into the PTY and either put the line editor into
    /// quoted-insert (V) or interrupt whatever is running (C).
    swallow_next_char: bool,
    /// Most recent left-click info, used to detect double / triple
    /// clicks against the OS's `GetDoubleClickTime` interval and
    /// `SM_CXDOUBLECLK` / `SM_CYDOUBLECLK` spatial slop.
    last_click_at: Option<Instant>,
    last_click_xy: (i32, i32),
    click_count: u32,
    /// True while the left button is held after a WM_LBUTTONDOWN, so
    /// `on_mouse_move` knows whether to extend the selection or ignore
    /// the plain hover.
    dragging: bool,
    /// Route decided at button-press time, so the release routes to the
    /// same destination even if the user toggled Shift mid-click (final
    /// review finding I2). Indexed by `button_idx` — since Windows only
    /// wires WM_LBUTTONDOWN today, index 0 (Left) is the only slot that
    /// gets written; the other two are there for forward-compat with the
    /// WM_MBUTTONDOWN / WM_RBUTTONDOWN wires that Feature 3's Minor M2
    /// flags as follow-up work.
    pressed_route: [Option<ClickRoute>; 3],
    /// Set while a Ctrl+Shift+←/→ project cycle is in progress; `None`
    /// otherwise. See `ProjectCycle` and `Runner::step_project_cycle`.
    cycling_project: Option<ProjectCycle>,
}

impl WindowHandler for Runner {
    fn on_paint(&mut self) {
        self.render();
    }
    fn on_key_down(&mut self, vk: u32, mods: u32) {
        self.route_key(vk, mods, false);
    }
    fn on_sys_key_down(&mut self, vk: u32, mods: u32) {
        self.route_key(vk, mods, true);
    }
    fn on_key_up(&mut self, vk: u32) {
        const VK_CONTROL: u32 = 0x11;
        const VK_LCONTROL: u32 = 0xA2;
        const VK_RCONTROL: u32 = 0xA3;
        if matches!(vk, VK_CONTROL | VK_LCONTROL | VK_RCONTROL)
            && self.cycling_project.take().is_some()
        {
            self.app.commit_cycle_mru();
            self.invalidate();
        }
    }
    fn on_char(&mut self, ch: u16) {
        if self.swallow_next_char {
            self.swallow_next_char = false;
            // Also drop any partially-buffered surrogate half so the next
            // real character starts from a clean state.
            self.char_decoder = CharDecoder::new();
            return;
        }
        // WM_CHAR delivers UTF-16 code units. Astral scalars (emoji,
        // higher-plane CJK) arrive as a surrogate pair across two messages;
        // the decoder buffers the high half until the low half lands.
        let Some(scalar) = self.char_decoder.feed(ch) else {
            return;
        };
        if self
            .app
            .dispatch_key_maybe_modal(0, KeyMods::default(), Some(scalar))
        {
            self.invalidate();
            return;
        }
        if let Some(ev) = char_to_key_event(scalar, 0) {
            self.app.handle_key(ev);
            self.invalidate();
        }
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
        Some(self.app.cursor_pixel_pos())
    }
    fn on_ime_start(&mut self) {
        self.app.begin_composition();
        // Invalidate so the (empty) overlay is drawn immediately —
        // matches the visual cadence of typing before the first key
        // extends the preedit.
        self.invalidate();
    }
    fn on_ime_composition(&mut self, text: String, attrs: Vec<u8>, cursor_wchar: usize) {
        self.app.update_composition(text, attrs, cursor_wchar);
        self.invalidate();
    }
    fn on_widget_ime_composition(&mut self, text: String, attrs: Vec<u8>, cursor_wchar: usize) {
        // `App::on_widget_ime_composition` resolves the destination from
        // `AppState::focused_widget` (main terminal vs. a modal's
        // `TextField`) — see spec §3.5.
        self.app
            .on_widget_ime_composition(text, attrs, cursor_wchar);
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
        self.app.toggle_blink();
        // v0.4.7: partial invalidate (MainTerminal body_rect) instead of
        // the old full-client-area InvalidateRect. Falls back to full
        // invalidate on Empty state / pre-first-frame.
        self.app.invalidate_for_blink();
    }
    fn on_anim_tick(&mut self) {
        // Advance any active animations, then invalidate so the next
        // WM_PAINT re-renders their new state.
        self.app.animations_mut().tick(Instant::now());
        // Put the tick thread back to sleep once every hover fade,
        // gradient-bar transition, and modal open/close animation has
        // finished — otherwise it would keep posting WM_NORIBA_ANIM_TICK
        // (and this handler would keep invalidating) forever after the
        // very first hover or modal open.
        let hover_animating = self.app.animations_mut().is_active();
        let modal_animating = self.app.is_modal_animating();
        set_anim_tick_awake(hover_animating || modal_animating);
        self.invalidate();
    }
    fn on_wheel(&mut self, delta_raw: i32, x: i32, y: i32, mods: u32) {
        match self.app.handle_wheel(delta_raw, x, y, mods) {
            WheelOutcome::NoOp => {
                // Accumulator not yet at a full notch; nothing changed
                // on-screen (typical Precision Touchpad path where a
                // gesture is spread over several small deltas).
            }
            WheelOutcome::LocalScrolled => {
                // Visible viewport changed; repaint via the normal path.
                self.invalidate();
            }
            WheelOutcome::PtyForwarded => {
                // Child will drive the next repaint via WM_NORIBA_WAKE,
                // so no invalidate here (avoids a redundant paint
                // sandwich).
            }
        }
    }
    fn on_settings_wheel_changed(&mut self) {
        // The user changed "Roll the mouse wheel to scroll" in Settings;
        // refresh App's cached lines-per-notch so the next wheel event
        // honors the new value (no restart required).
        self.app.set_scroll_lines(window::wheel_scroll_lines());
    }
    fn on_mouse_down(&mut self, button: MouseButton, x: i32, y: i32, mods: u32) {
        // Consecutive clicks within the OS's double-click interval AND
        // within its spatial slop count up (1 → single, 2 → word, 3+ →
        // line). A miss on either resets to 1. Recomputed up front (P3
        // Task 14) so the hit-test/dispatch block below always sees the
        // count for *this* click rather than the stale pre-click value.
        if button == MouseButton::Left {
            let now = Instant::now();
            let within_time = self
                .last_click_at
                .map(|t| now.duration_since(t) <= os_double_click_interval())
                .unwrap_or(false);
            let (slop_x, slop_y) = os_double_click_slop();
            let within_slop = (x - self.last_click_xy.0).abs() <= slop_x
                && (y - self.last_click_xy.1).abs() <= slop_y;
            self.click_count = if within_time && within_slop {
                self.click_count + 1
            } else {
                1
            };
            self.last_click_at = Some(now);
            self.last_click_xy = (x, y);
        }

        let (dip_x, dip_y) = self.physical_to_dip(x, y);
        if let Some(widget) = self.app.hit_test_at(dip_x, dip_y) {
            let ctx = dispatch::ClickCtx {
                button: gui_to_dispatch_button(button),
                click_count: self.click_count,
                mods,
            };
            let body_rect = self.app.main_terminal_body_rect();
            if let Some(action) =
                dispatch::widget_id_to_action(widget, dip_x, dip_y, body_rect, &ctx)
            {
                let is_main_terminal_body =
                    matches!(action, dispatch::WidgetAction::MainTerminalBody { .. });
                let route = self.app.dispatch(action);
                self.invalidate();
                if is_main_terminal_body {
                    // `App::dispatch` already routed the click (PTY bytes
                    // sent, or `begin_selection` called) — mirror its
                    // route decision into the Runner-owned drag/release
                    // bookkeeping that `on_mouse_move` / `on_mouse_up`
                    // read. `route` is `None` when there was no active
                    // terminal to click into.
                    self.pressed_route[button_idx(button)] = route;
                    if button == MouseButton::Left {
                        self.dragging = route == Some(ClickRoute::Selection);
                    }
                }
                return;
            }
        }
        // Structural widget hit (no `WidgetAction` of its own, e.g. bare
        // Sidebar background) or a hit-test miss (before the first frame
        // has rendered) falls back to the pre-widget-tree click routing.
        let route = self.app.handle_mouse_click(button, x, y, mods);
        self.pressed_route[button_idx(button)] = Some(route);
        if route == ClickRoute::Pty {
            // Bytes sent to PTY; child will drive repaint. No selection
            // state change and no local invalidate.
            return;
        }
        if button != MouseButton::Left {
            return;
        }
        self.dragging = true;
        self.app
            .begin_selection(x, y, mode_for_click_count(self.click_count));
        self.invalidate();
    }
    fn on_mouse_move(&mut self, x: i32, y: i32, buttons: u32, mods: u32) {
        if self.app.is_splitter_dragging() {
            set_cursor(IDC_SIZEWE);
            let (dip_x, _dip_y) = self.physical_to_dip(x, y);
            self.app.drag_splitter_to(dip_x);
            self.invalidate();
            return;
        }
        if self.app.is_font_scrollbar_dragging() {
            let (_dip_x, dip_y) = self.physical_to_dip(x, y);
            self.app.drag_font_scrollbar_to(dip_y);
            self.invalidate();
            return;
        }
        if self.app.is_scheme_scrollbar_dragging() {
            let (_dip_x, dip_y) = self.physical_to_dip(x, y);
            self.app.drag_scheme_scrollbar_to(dip_y);
            self.invalidate();
            return;
        }
        let (dip_x, dip_y) = self.physical_to_dip(x, y);
        let hit = self.app.hit_test_at(dip_x, dip_y);
        if hit == Some(WidgetId::Splitter) {
            set_cursor(IDC_SIZEWE);
        } else {
            set_cursor(IDC_ARROW);
        }
        let prev_hover = self.app.hover_widget();
        if hit != prev_hover {
            self.app.on_hover_change(prev_hover, hit);
            self.invalidate();
        }
        let route = self.app.handle_mouse_drag(x, y, buttons, mods);
        if route == ClickRoute::Pty {
            return;
        }
        // Only extend while the button we started the drag with is still
        // held. Bare hover moves don't do anything (no hover state yet;
        // Feature 7's URL hover will grow this).
        if !self.dragging || (buttons & MB_LEFT) == 0 {
            return;
        }
        self.app.update_selection(x, y);
        self.invalidate();
    }
    fn on_mouse_up(&mut self, button: MouseButton, x: i32, y: i32) {
        if self.app.is_splitter_dragging() {
            self.app.end_splitter_drag();
            self.invalidate();
            return;
        }
        if self.app.is_font_scrollbar_dragging() {
            self.app.end_font_scrollbar_drag();
            self.invalidate();
            return;
        }
        if self.app.is_scheme_scrollbar_dragging() {
            self.app.end_scheme_scrollbar_drag();
            self.invalidate();
            return;
        }
        // WM_LBUTTONUP does not carry modifier state in wParam, so we
        // still reconstruct live keyboard state for the SGR byte's own
        // modifier bits below — but the *route* itself is never
        // re-derived from it. It's pinned to whatever `on_mouse_down`
        // decided for this button, so a press/release pair can't split
        // across Selection/Pty when Shift gets toggled mid-click (final
        // review finding I2). A release with no matching press (should
        // not happen given Windows only wires one button today) falls
        // back to Selection, the pre-Feature-3 default.
        let mods = window::modifiers();
        let forced_route = self.pressed_route[button_idx(button)]
            .take()
            .unwrap_or(ClickRoute::Selection);
        let route = self
            .app
            .handle_mouse_release(button, x, y, mods, forced_route);
        if route == ClickRoute::Pty {
            return;
        }
        if button != MouseButton::Left {
            return;
        }
        self.dragging = false;
        // The selection itself stays put — it only clears on shell
        // output, resize, or a fresh mouse-down elsewhere.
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
        self.app.set_window_focus(active);
    }
    fn on_minimize(&mut self) {
        self.app.set_window_minimized(true);
    }
    fn on_restore(&mut self) {
        self.app.set_window_minimized(false);
    }
    fn on_power_change(&mut self) {
        use crate::window::Window;
        self.app.set_power_source(Window::query_power_source());
    }
}

impl Runner {
    /// Convert Win32's physical client-area pixels (what `WM_LBUTTONDOWN` /
    /// `WM_MOUSEMOVE` deliver) into the DIPs that `App::hit_test_at` and
    /// the widget tree's rects are expressed in. Only DPI/zoom-scale-facing
    /// call sites (hit-test, splitter drag) need this — the selection path
    /// (`begin_selection` / `update_selection` / `handle_mouse_*`) converts
    /// physical pixels to cells internally via `pixel_to_cell_math` and
    /// must keep receiving physical pixels.
    fn physical_to_dip(&self, x: i32, y: i32) -> (f32, f32) {
        let s = self.app.present_scale();
        (x as f32 / s, y as f32 / s)
    }

    /// Shared helper for the handlers that don't render directly. Marks the
    /// client area dirty so Windows schedules a WM_PAINT.
    fn invalidate(&self) {
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    /// Drive `App::render` and react to its result. A successful draw
    /// cancels any pending sync-watchdog timer (there's nothing left to
    /// wait for); a `SyncPending` skip arms it so the window gets another
    /// chance to repaint within 50ms even if the child never sends the
    /// closing ESU. Every render call site in this handler goes through
    /// here so the watchdog stays armed/cancelled consistently regardless
    /// of what triggered the frame.
    fn render(&mut self) {
        match self.app.render() {
            Ok(()) => cancel_sync_watchdog(self.hwnd),
            Err(AppError::SyncPending) => arm_sync_watchdog(self.hwnd),
            Err(other) => {
                tracing::error!(error = %other, "render failed");
            }
        }
    }

    /// Shared key-routing path for both `WM_KEYDOWN` (`is_syskey = false`)
    /// and `WM_SYSKEYDOWN` (`is_syskey = true`, Task 17). Order matters:
    ///
    /// 1. Modal (spec §3.5) — gates all foreground input; skipped for
    ///    syskeys since Alt combos never target a modal text field.
    /// 2. App shortcuts (`shortcut::key_to_shortcut`) — Ctrl+Shift+←/→
    ///    project cycling is intercepted here to update `cycling_project`
    ///    rather than going through `App::dispatch_shortcut`; any other
    ///    shortcut that opens a modal first commits an in-progress cycle
    ///    (spec §3.4) so its MRU reorder is not lost.
    /// 3. PTY fallback (paste/copy/scroll/`handle_key`) — `WM_KEYDOWN`
    ///    only. Syskeys never reach the shell.
    fn route_key(&mut self, vk: u32, mods_bits: u32, is_syskey: bool) {
        // v0.4.8: record every keydown into the crash-diagnostics action
        // history before any modal/shortcut/PTY branching below — this is
        // the single choke point both WM_KEYDOWN and WM_SYSKEYDOWN pass
        // through.
        self.app.record_key_down(vk);
        let key_mods = KeyMods {
            shift: mods_bits & MOD_SHIFT != 0,
            ctrl: mods_bits & MOD_CTRL != 0,
            alt: mods_bits & MOD_ALT != 0,
        };

        if !is_syskey && self.app.dispatch_key_maybe_modal(vk, key_mods, None) {
            self.invalidate();
            return;
        }

        if let Some(action) = noriba_gui::shortcut::key_to_shortcut(vk, key_mods) {
            match action {
                noriba_gui::shortcut::ShortcutAction::CycleProjectPrev => {
                    self.step_project_cycle(CycleDirection::Prev);
                    self.invalidate();
                    return;
                }
                noriba_gui::shortcut::ShortcutAction::CycleProjectNext => {
                    self.step_project_cycle(CycleDirection::Next);
                    self.invalidate();
                    return;
                }
                other => {
                    let opens_modal = matches!(
                        other,
                        noriba_gui::shortcut::ShortcutAction::OpenShellPicker
                            | noriba_gui::shortcut::ShortcutAction::OpenNewProject
                            | noriba_gui::shortcut::ShortcutAction::RenameActiveProject
                            | noriba_gui::shortcut::ShortcutAction::DeleteActiveProject
                            | noriba_gui::shortcut::ShortcutAction::CloseActiveTerminal
                            | noriba_gui::shortcut::ShortcutAction::OpenTerminalSettings
                    );
                    if opens_modal && self.cycling_project.is_some() {
                        self.cycling_project = None;
                        self.app.commit_cycle_mru();
                    }
                    self.app.dispatch_shortcut(other);
                    self.invalidate();
                    return;
                }
            }
        }

        if is_syskey {
            return;
        }

        if is_paste_shortcut(vk, mods_bits) {
            self.swallow_next_char = true;
            if let Some(text) = clipboard::read_text(self.hwnd) {
                self.app.paste(&text);
                self.invalidate();
            }
            return;
        }
        if is_copy_shortcut(vk, mods_bits) {
            // Windows will still hand us WM_CHAR (0x03 SYN) for
            // Ctrl+Shift+C via TranslateMessage; drop it so the shell
            // does not get interrupted.
            self.swallow_next_char = true;
            if let Some(text) = self.app.selected_text()
                && !text.is_empty()
            {
                let _ = clipboard::write_text(self.hwnd, &text);
            }
            return;
        }
        // Scroll-history shortcuts stay local: they must never reach the
        // shell (PSReadLine would misinterpret Shift+PgUp as a history
        // search) and they specifically do NOT snap the viewport back to
        // live — that's the whole point of using them.
        if is_scroll_page_up_shortcut(vk, mods_bits) {
            self.app.scroll_page_up();
            self.invalidate();
            return;
        }
        if is_scroll_page_down_shortcut(vk, mods_bits) {
            self.app.scroll_page_down();
            self.invalidate();
            return;
        }
        if let Some(ev) = vk_to_key_event(vk, mods_bits) {
            self.app.handle_key(ev);
            self.invalidate();
        }
    }

    /// Advance the in-progress project cycle by one step, starting a new
    /// one anchored on the currently active project if none is in
    /// progress yet. No-ops when fewer than 2 projects exist (nothing to
    /// cycle to).
    fn step_project_cycle(&mut self, dir: CycleDirection) {
        let cycle = self.cycling_project.get_or_insert_with(|| {
            let snapshot = self.app.snapshot_project_ids();
            let active = self.app.state().active_project;
            let current = active
                .and_then(|pid| snapshot.iter().position(|p| *p == pid))
                .unwrap_or(0);
            ProjectCycle { snapshot, current }
        });
        let n = cycle.snapshot.len();
        if n < 2 {
            return;
        }
        cycle.current = match dir {
            CycleDirection::Next => (cycle.current + 1) % n,
            CycleDirection::Prev => (cycle.current + n - 1) % n,
        };
        let pid = cycle.snapshot[cycle.current];
        self.app.cycle_step(pid);
    }
}

fn main() -> anyhow::Result<()> {
    // If NORIBA_TRACE_LOG=<path> is set, write tracing output to that file
    // instead of stderr. Useful for GUI/subprocess capture where PowerShell
    // `2> file` redirection doesn't reach the cargo-spawned noriba subprocess.
    // Level filter can still be set via RUST_LOG (fmt subscriber default = INFO,
    // so WARN and above already pass through).
    if let Ok(path) = std::env::var("NORIBA_TRACE_LOG") {
        let file = File::create(&path).expect("failed to create NORIBA_TRACE_LOG file");
        tracing_subscriber::fmt()
            .with_writer(Mutex::new(file))
            .with_ansi(false)
            .init();
    } else {
        tracing_subscriber::fmt().init();
    }

    // v0.4.9: attach to the parent process's console (if any) so CLI modes
    // like `--help` / `--version` / `--crash-reports` remain visible when
    // noriba.exe is launched from PowerShell or CMD. Explorer double-click
    // has no parent console, so the call fails and we fall through to
    // GUI-only operation — that is the intended behavior and the whole
    // reason for switching to the `windows` subsystem in the first place.
    // Called after `tracing_subscriber::fmt().init()` so an unexpected
    // failure (e.g. ERROR_ACCESS_DENIED because the process is already
    // attached) is reachable via `RUST_LOG=debug` or `NORIBA_TRACE_LOG`;
    // ordering is safe because tracing-subscriber's stderr `MakeWriter`
    // resolves the OS stdio handle at each write, not at init time.
    unsafe {
        use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        if let Err(e) = AttachConsole(ATTACH_PARENT_PROCESS) {
            tracing::debug!(error = %e, "AttachConsole failed; running GUI-only");
        }
    }

    // v0.4.8: install the early-phase panic hook now that tracing is
    // initialized. This runs against `CrashConfig::early_default()` until
    // `crash::apply_settings` swaps in the real config once settings.toml
    // has loaded (two-phase install; see `crash::mod` docs). Any panic
    // from here on gets a crash report, the tracing dump, and a
    // user-facing MessageBoxW before the process exits.
    noriba_gui::crash::install_panic_hook_early();

    // Declare Per-Monitor DPI v2 awareness before *any* window is created.
    // Doing this at startup (rather than via the app manifest) is enough for
    // Win10 1703+ / Win11 and avoids shipping a separate .manifest file.
    // PMv2 makes the OS deliver WM_DPICHANGED per monitor and stops the
    // "system DPI upscaling" blur that PROCESS_SYSTEM_DPI_AWARE would leave
    // in place when the window is dragged to a display with a different
    // scale factor. If the call fails (e.g. the API is missing on an older
    // build) we log it and fall back to the OS default, which is at least
    // as good as before this change.
    unsafe {
        use windows::Win32::UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
        };
        if let Err(e) = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) {
            tracing::warn!(error = %e, "SetProcessDpiAwarenessContext failed; falling back to default");
        }
    }

    // Skip argv[0] (the program name) before handing the rest to cli::parse.
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let parsed = cli::parse(raw_args);

    if parsed.show_help {
        // v0.4.9: use write! / .ok() instead of print! — under
        // #![windows_subsystem = "windows"], stdio handles are NULL when
        // AttachConsole failed (Explorer launch with a --help shortcut,
        // Task Scheduler action, drag-drop of a file onto noriba.exe),
        // and Rust std's `_print` panics on write failure. write! returns
        // Result and lets us drop the error cleanly.
        let _ = write!(std::io::stdout(), "{}", cli::HELP_TEXT);
        return Ok(());
    }
    if parsed.show_version {
        let _ = writeln!(std::io::stdout(), "noriba {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    // v0.4.8: `--crash-reports` (optionally with `--detail <name>`) is a
    // stdout-only CLI mode that exits before any window is created — must
    // run before the `unknown_arg` check below, otherwise `--detail`'s
    // value would itself be flagged as an unknown argument.
    let reports_dir = noriba_gui::crash::default_reports_dir();
    if let Some(name) = parsed.crash_reports_detail.as_deref() {
        noriba_gui::crash::cli::print_detail(&reports_dir, name)?;
        return Ok(());
    }
    if parsed.crash_reports_list {
        noriba_gui::crash::cli::print_list(&reports_dir)?;
        return Ok(());
    }

    if let Some(bad) = parsed.unknown_arg.as_deref() {
        // v0.4.9: see the `show_help` branch for why we use writeln! + .ok().
        // Explorer drag-drop of a file onto noriba.exe reaches here (Explorer
        // passes the dropped file's path as argv), so this branch MUST NOT
        // panic when no console is attached.
        let _ = writeln!(
            std::io::stderr(),
            "noriba: unknown argument `{bad}`\n\n{}",
            cli::HELP_TEXT
        );
        std::process::exit(2);
    }

    // v0.4.8 final review (I1): `--panic-test` / `--seh-test` are fired
    // further below, after `App::new` has run, rather than here. Firing
    // this early would panic against `CrashConfig::early_default()`
    // (opt-in diagnostics off, no `state_hook` registered), so
    // `state_snapshot` would always be `null` regardless of what
    // settings.toml requests — QA-3 could never verify a populated
    // snapshot. Save the flags now, before `parsed` is moved into
    // `App::new`.
    let panic_test = parsed.panic_test;
    let seh_test = parsed.seh_test;

    // Load user config, then let the CLI flags override any values the user
    // wanted to change for this run only. A missing file is silent; a
    // corrupt or wrong-schema file logs a warning and falls back to
    // defaults inside `load_or_default`.
    let mut config = Config::load_or_default();
    config.apply_cli(&parsed.overrides);

    // Load the persisted workspace (v0.3.1 P4), if any. A missing or
    // broken file is silent/quarantined inside `load` and comes back as
    // `None`, which routes `App::new` into first-run mode.
    let workspace =
        noriba_config::workspace_io::load(&noriba_config::workspace_io::WorkspacePath::default());

    // A persisted workspace is authoritative over each terminal's shell
    // (it already recorded what was actually running), so --shell is
    // ignored whenever a workspace was restored — warn rather than
    // silently dropping the flag (spec §6.3).
    let cli_shell = parsed.overrides.shell_kind.map(|kind| match kind {
        noriba_config::ShellKind::PowerShell5 => ShellChoice::PowerShell5,
        noriba_config::ShellKind::PowerShell7 => ShellChoice::PowerShell7,
        noriba_config::ShellKind::Wsl => ShellChoice::Wsl {
            distribution: parsed.overrides.distribution.clone(),
        },
    });
    let cli_shell = if workspace.is_some() && cli_shell.is_some() {
        tracing::warn!(
            "workspace restored from %APPDATA%\\noriba\\workspace.toml; --shell ignored"
        );
        None
    } else {
        cli_shell
    };

    // Load the persisted window geometry (v0.3.4), if any. A missing or
    // broken file is silent/quarantined inside `load` and comes back as
    // `None`, in which case the window opens at the OS/style default
    // (`Window::create`'s `restore = None` path). A saved geometry that
    // no longer intersects any monitor (e.g. a display was unplugged, or
    // the file was hand-edited) is replaced by a centered default on the
    // primary monitor rather than opening off-screen and unreachable.
    let settings =
        noriba_config::settings_io::load(&noriba_config::settings_io::default_settings_path())
            .unwrap_or_default();

    // v0.4.8: second phase of the two-phase crash-diagnostics install —
    // swap the panic hook / SEH filter's runtime config from
    // `CrashConfig::early_default()` to the real settings.toml values now
    // that they've loaded.
    let crash_cfg = noriba_gui::crash::CrashConfig::from_settings(&settings.crash_diagnostics);
    noriba_gui::crash::apply_settings(crash_cfg.clone());

    // Install the SEH top-level filter after the panic hook's runtime
    // config has been applied, since it shares the same CrashConfig.
    noriba_gui::crash::install_seh_handler();

    // Detect crash reports left behind by a previous launch that never
    // reached a clean exit, before this launch's marker overwrites theirs.
    let previous_crashes = noriba_gui::crash::detect_previous_crash(
        &crash_cfg.reports_dir,
        &noriba_gui::crash::default_launch_marker_path(),
    );

    let restore = settings
        .window
        .clone()
        .map(persisted_window_from_geometry)
        .map(|pw| {
            if is_geometry_on_screen(&pw) {
                pw
            } else {
                tracing::info!(
                    "saved window geometry is off-screen, falling back to primary monitor center"
                );
                compute_primary_center_default()
            }
        });

    // P3's widget-tree layout is viewport-driven, not grid-driven: the
    // window opens at a fixed friendly default and the taffy layout pass
    // fills it, rather than the fixed-grid model's "size the window to
    // cols × cell" dance.
    let window = Window::create(
        &format!("noriba v{}", env!("CARGO_PKG_VERSION")),
        window::INITIAL_CLIENT_SIZE.0,
        window::INITIAL_CLIENT_SIZE.1,
        restore,
    )?;
    let hwnd = window.hwnd();
    // Ask the OS what DPI this window was born on so the first frame
    // renders at the correct physical size. Without this, a laptop
    // that lives at 150% would open the first shell at 100% scale and
    // only correct itself the moment the user dragged the window
    // between monitors. `GetDpiForWindow` requires the process to be
    // PMv2-aware (declared above), and returns 96 as a safe fallback
    // if the query fails.
    let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd) };
    let dpi_scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
    let app = App::new(
        hwnd,
        &config,
        dpi_scale,
        workspace,
        cli_shell,
        settings,
        parsed,
        previous_crashes,
    )?;

    // Manual QA finding P1: a synthetic panic to verify the panic hook's
    // `MessageBoxW` + exit(1) behavior. Fires after `App::new` (above) so
    // `crash::apply_settings`'s real `CrashConfig` and the `state_hook`
    // registered by `App::new` are both in place — otherwise
    // `state_snapshot` would always be `null` and QA-3 could never
    // verify a populated snapshot (v0.4.8 final review, I1).
    if panic_test {
        panic!("Manual QA panic test triggered by --panic-test flag");
    }

    // Manual QA: verify the SEH filter with a synthetic access violation.
    // Must fire after `install_seh_handler` (already run above, before
    // `App::new`) and after `App::new` itself, for the same state_hook /
    // CrashConfig reasons as `--panic-test` above (v0.4.8 final review, I1).
    if seh_test {
        // Use `write_volatile` — a plain `*null = 42` write is UB and gets
        // eliminated by LLVM's optimizer in release builds (the store is
        // never emitted, so no access violation ever fires and QA-2's
        // "process crashes → SEH filter catches" gate is silently defeated).
        // `write_volatile` is a compiler intrinsic that MUST emit the store,
        // so the AV reliably fires and the SEH filter catches it as expected.
        unsafe {
            std::ptr::write_volatile(std::ptr::null_mut::<u32>(), 42u32);
        }
    }

    let mut runner = Runner {
        app,
        char_decoder: CharDecoder::new(),
        hwnd,
        swallow_next_char: false,
        last_click_at: None,
        last_click_xy: (i32::MIN / 2, i32::MIN / 2),
        click_count: 0,
        dragging: false,
        pressed_route: [None, None, None],
        cycling_project: None,
    };
    // Seed the wheel scroll-lines cache from the OS setting so the very
    // first wheel event honors the user's preference (Task 5 refreshes
    // this on WM_SETTINGCHANGE).
    runner.app.set_scroll_lines(window::wheel_scroll_lines());
    run_event_loop(hwnd, &mut runner);
    Ok(())
}

/// Convert the persist-facing `WindowGeometry` (settings.toml schema)
/// into `window`'s `PersistedWindow` (the `Window::create` restore
/// contract) — kept as a standalone conversion so `window.rs` does not
/// need to depend on `noriba-config` types directly.
#[cfg(target_os = "windows")]
fn persisted_window_from_geometry(
    g: noriba_config::settings::WindowGeometry,
) -> window::PersistedWindow {
    window::PersistedWindow {
        normal_x: g.normal_x,
        normal_y: g.normal_y,
        normal_width: g.normal_width,
        normal_height: g.normal_height,
        maximized: matches!(
            g.show_state,
            noriba_config::settings::WindowShowState::Maximized
        ),
    }
}

/// Whether `pw`'s normal-position rect intersects any monitor. A saved
/// geometry that fails this (display unplugged, hand-edited settings
/// file with an absurd offset) must not be handed to `SetWindowPlacement`
/// as-is — the window would open somewhere the user can never reach or
/// see.
#[cfg(target_os = "windows")]
fn is_geometry_on_screen(pw: &window::PersistedWindow) -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect};
    // An empty/degenerate rect is treated by `MonitorFromRect` as
    // intersecting the upper-left monitor, so reject it before ever
    // calling into Win32 — a hand-edited settings.toml with
    // normal_width/height <= 0 must fall back to the primary-center default.
    if pw.normal_width <= 0 || pw.normal_height <= 0 {
        return false;
    }
    let rect = RECT {
        left: pw.normal_x,
        top: pw.normal_y,
        right: pw.normal_x + pw.normal_width,
        bottom: pw.normal_y + pw.normal_height,
    };
    // `is_invalid` returns true when the monitor handle is null (no intersection).
    let hmon = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) };
    !hmon.is_invalid()
}

/// The off-screen-fallback default: `INITIAL_CLIENT_SIZE`, centered on
/// the primary monitor's work area (excludes the taskbar). Falls back to
/// a zero-origin rect of the same size if `GetMonitorInfoW` itself fails
/// — better than propagating an error this deep into startup.
#[cfg(target_os = "windows")]
fn compute_primary_center_default() -> window::PersistedWindow {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
    };
    let hmon = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // If GetMonitorInfoW fails, fall back to a safe zero-origin default rect.
    let ok = unsafe { GetMonitorInfoW(hmon, &mut mi) }.as_bool();
    let (cx, cy) = if ok {
        (
            (mi.rcWork.left + mi.rcWork.right) / 2,
            (mi.rcWork.top + mi.rcWork.bottom) / 2,
        )
    } else {
        (
            window::INITIAL_CLIENT_SIZE.0 as i32 / 2,
            window::INITIAL_CLIENT_SIZE.1 as i32 / 2,
        )
    };
    let w = window::INITIAL_CLIENT_SIZE.0 as i32;
    let h = window::INITIAL_CLIENT_SIZE.1 as i32;
    window::PersistedWindow {
        normal_x: cx - w / 2,
        normal_y: cy - h / 2,
        normal_width: w,
        normal_height: h,
        maximized: false,
    }
}
