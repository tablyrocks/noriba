//! Shared OS-neutral input router (v0.5.0-mac.3, spec §2.7 / D7).
//!
//! Moved out of the Windows bin's `Runner` (`main_windows.rs`) so the
//! Windows and macOS platform adapters drive `App` through the exact same
//! path: key routing order (`record_key_down` → modal → shortcut →
//! paste/copy/scroll → PTY), click counting, `pressed_route` pinning, the
//! drag state machines, and Ctrl+Shift+↑/↓ project cycling. The few OS
//! services the router needs but `App`/`Window` do not own (cursor shape,
//! double-click metrics, live modifier state, the sync watchdog timer)
//! come in through `InputHost`.
//!
//! Coordinates are physical pixels, as Win32 delivers them; the router
//! converts to DIPs itself where hit-testing / splitter / scrollbar drags
//! need it (`physical_to_dip`).

use std::time::{Duration, Instant};

use noriba_gallery::primitives::KeyMods;
use noriba_input::{CharDecoder, KeyEvent, Modifiers};
use noriba_messaging::mirror::InputKey;

use crate::dispatch;
use crate::input::vk_to_key_event;
use crate::shortcut::{
    ShortcutAction, ShortcutScheme, is_copy_chord, is_paste_chord, key_to_shortcut,
};
use crate::state::modal::ModalKeyAction;
use crate::viewer::mouse::{ViewerMouse, ViewerMouseKind};
use crate::widget_id::WidgetId;
use crate::window::{
    MB_LEFT, MB_MIDDLE, MB_RIGHT, MOD_ALT, MOD_CMD, MOD_CTRL, MOD_SHIFT, MouseButton,
    set_anim_tick_awake,
};

use super::super::{
    App, AppError, ClickRoute, ClipboardChord, mode_for_click_count, pty_pressed_buttons,
};
use super::links;
use super::mouse_clipboard::should_copy_on_release;
use super::project_cycle::{CycleDirection, ProjectCycle};

/// VK_PRIOR / VK_NEXT — Win32 virtual keys for PageUp / PageDown.
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
/// VK_F4 — Alt+F4 closes the window and never reaches the shell.
const VK_F4: u32 = 0x73;

/// `MOD_*` bits → the `KeyMods` the shortcut table and modals read.
pub(crate) fn key_mods_from_bits(mods_bits: u32) -> KeyMods {
    KeyMods {
        shift: mods_bits & MOD_SHIFT != 0,
        ctrl: mods_bits & MOD_CTRL != 0,
        alt: mods_bits & MOD_ALT != 0,
        cmd: mods_bits & MOD_CMD != 0,
    }
}

fn is_scroll_page_up_shortcut(vk: u32, mods: u32) -> bool {
    vk == VK_PRIOR && (mods & MOD_SHIFT) != 0
}

fn is_scroll_page_down_shortcut(vk: u32, mods: u32) -> bool {
    vk == VK_NEXT && (mods & MOD_SHIFT) != 0
}

/// Index into `InputRouter::pressed_route`. `MouseButton` carries no
/// explicit discriminants (and only the left and right buttons are wired —
/// see `pressed_route`'s doc), so map explicitly rather than relying on
/// `as usize`.
fn button_idx(b: MouseButton) -> usize {
    match b {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
    }
}

/// Translate the window layer's `MouseButton` into `dispatch`'s copy
/// (lib-side, free of `windows-rs`). On Windows these are distinct enums;
/// on macOS `window::MouseButton` *is* `dispatch::MouseButton`, so this is
/// the identity there.
fn gui_to_dispatch_button(b: MouseButton) -> dispatch::MouseButton {
    match b {
        MouseButton::Left => dispatch::MouseButton::Left,
        MouseButton::Middle => dispatch::MouseButton::Middle,
        MouseButton::Right => dispatch::MouseButton::Right,
    }
}

/// Mouse cursor shapes the router asks the platform to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    Arrow,
    /// Horizontal resize (Win32 `IDC_SIZEWE`), shown over / while
    /// dragging the Splitter.
    ResizeLeftRight,
    /// Whatever the viewer page last asked for (Windows visual hosting:
    /// the WebView2's `Cursor`); over the page body only.
    Page,
    /// #3: the pointing hand, over a link with Ctrl / Cmd held.
    Hand,
}

/// OS services the router needs but `App`/`Window` do not own.
pub trait InputHost {
    /// Show `shape` for the current pointer position. Windows re-resolves
    /// the cursor via `WM_SETCURSOR` before every `WM_MOUSEMOVE`, so the
    /// router calls this on every move rather than on enter/leave.
    fn set_cursor(&mut self, shape: CursorShape);
    /// Maximum delay between two clicks of a double / triple click.
    fn double_click_interval(&self) -> Duration;
    /// Maximum drift (physical px, x / y) between two clicks of a
    /// double / triple click.
    fn double_click_slop(&self) -> (i32, i32);
    /// Live `MOD_*` keyboard state, for events that do not carry their
    /// own modifiers (Win32 `WM_LBUTTONUP`).
    fn live_modifiers(&self) -> u32;
    /// Schedule a re-paint shortly so a `?2026` synchronized-output skip
    /// eventually hits its watchdog deadline even if ESU never arrives.
    fn arm_sync_watchdog(&mut self);
    /// Stop the timer `arm_sync_watchdog` started.
    fn cancel_sync_watchdog(&mut self);
    /// Windows visual hosting: the page gets the pointer only through here.
    fn forward_viewer_mouse(&mut self, _ev: ViewerMouse) {}
    /// Whether a page is on screen to receive forwarded pointer events.
    fn viewer_page_shown(&self) -> bool {
        false
    }
    /// #169: the same for the browser page (its press is also the user's
    /// action that lets the page take keyboard focus).
    fn forward_browser_mouse(&mut self, _ev: ViewerMouse) {}
    /// #169: whether a browser page is on screen to receive pointer events.
    fn browser_page_shown(&self) -> bool {
        false
    }
}

/// Whether `InputRouter::route_key` handled a keydown, or the caller
/// should still run its character-input path for it (spec §2.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyRouted {
    Consumed,
    /// Only returned when (a) a modal is open and ignored the key
    /// (`ModalKeyAction::Ignore`, e.g. a letter keydown whose character
    /// arrives separately), or (b) no modal is open and the key is
    /// neither a shortcut nor a special key `vk_to_key_event` maps.
    NotConsumed,
}

pub struct InputRouter {
    pub(super) char_decoder: CharDecoder,
    /// The C0 control unit expected as the `WM_CHAR` of a Windows
    /// Ctrl+Shift+letter keydown the router handled (a shortcut, or the
    /// copy / paste chord). `TranslateMessage` still turns the key into a
    /// `WM_CHAR` (Ctrl+Shift+B -> 0x02, C -> 0x03, V -> 0x16, ...), which
    /// would otherwise reach the PTY (backward-char, interrupt,
    /// quoted-insert, a tmux prefix). Only a matching unit is dropped, so
    /// a layout that produces no `WM_CHAR` never loses the next real key.
    /// Cleared by the next `on_char` and by the next routed keydown.
    pub(super) swallow_char: Option<u16>,
    /// Most recent left-click info, used to detect double / triple
    /// clicks against `InputHost::double_click_interval` /
    /// `double_click_slop`.
    last_click_at: Option<Instant>,
    last_click_xy: (i32, i32),
    click_count: u32,
    /// True while the left button is held after a press, so
    /// `on_mouse_move` knows whether to extend the selection or ignore
    /// the plain hover.
    dragging: bool,
    /// Route decided at button-press time, so the release routes to the
    /// same destination even if the user toggled Shift mid-click (final
    /// review finding I2). Indexed by `button_idx`. The left (0) and, since
    /// v0.4.15, the right (2) slots are written — the right one only for a
    /// press in the terminal body; the middle slot (1) stays `None` until
    /// the middle button is wired. `on_mouse_move` also reads it to report
    /// motion only for buttons whose press reached the PTY.
    pressed_route: [Option<ClickRoute>; 3],
    /// Set while a Ctrl+Shift+↑/↓ project cycle is in progress; `None`
    /// otherwise. See `ProjectCycle` and `InputRouter::step_project_cycle`.
    cycling_project: Option<ProjectCycle>,
    /// Which platform's shortcut table, clipboard chords and cycle-commit
    /// key apply (spec §1-2). `ShortcutScheme::current()` in production;
    /// tests pin either scheme on any host.
    scheme: ShortcutScheme,
    /// v0.5.0: buttons (by `button_idx`) whose press went to the viewer
    /// page, so their motion and release follow it wherever the pointer is.
    viewer_pressed: [bool; 3],
    /// v0.5.0: the last forwarded move was over the page and no `Leave`
    /// has followed it yet.
    viewer_hover: bool,
    /// #3: the left press opened a link; its release goes nowhere.
    link_pressed: bool,
}

impl Default for InputRouter {
    fn default() -> Self {
        Self::new()
    }
}

impl InputRouter {
    pub fn new() -> Self {
        Self::with_scheme(ShortcutScheme::current())
    }

    /// A router resolving keys with `scheme`'s table.
    pub fn with_scheme(scheme: ShortcutScheme) -> Self {
        Self {
            char_decoder: CharDecoder::new(),
            swallow_char: None,
            last_click_at: None,
            last_click_xy: (i32::MIN / 2, i32::MIN / 2),
            click_count: 0,
            dragging: false,
            pressed_route: [None, None, None],
            cycling_project: None,
            scheme,
            viewer_pressed: [false; 3],
            viewer_hover: false,
            link_pressed: false,
        }
    }

    pub fn scheme(&self) -> ShortcutScheme {
        self.scheme
    }

    /// Test-only: the click count the last left press resolved to.
    #[doc(hidden)]
    pub fn test_click_count(&self) -> u32 {
        self.click_count
    }

    /// Test-only: whether a `WM_CHAR` expectation is pending (the next
    /// `on_char` is dropped if it carries the expected control unit).
    #[doc(hidden)]
    pub fn test_char_expectation_pending(&self) -> bool {
        self.swallow_char.is_some()
    }

    /// Windows scheme only: expect the C0 `WM_CHAR` that `TranslateMessage`
    /// derives from a handled Ctrl+Shift+letter keydown (`vk - 0x40`).
    /// Only letters are armed. Arrows and `Ctrl+,` produce no C0 unit, but
    /// some digits do (Ctrl+Shift+6 gives 0x1E on US and JIS layouts) and
    /// still reach the shell: a known leak tracked in roadmap §5.3. The
    /// macOS scheme has no `TranslateMessage`.
    fn expect_control_char(&mut self, vk: u32) {
        if self.scheme == ShortcutScheme::Windows && (0x41..=0x5A).contains(&vk) {
            self.swallow_char = Some((vk - 0x40) as u16);
        }
    }

    /// Convert physical client-area pixels (what `WM_LBUTTONDOWN` /
    /// `WM_MOUSEMOVE` deliver) into the DIPs that `App::hit_test_at` and
    /// the widget tree's rects are expressed in. Only DPI/zoom-scale-facing
    /// call sites (hit-test, splitter drag) need this — the selection path
    /// (`begin_selection` / `update_selection` / `handle_mouse_*`) converts
    /// physical pixels to cells internally via `pixel_to_cell_math` and
    /// must keep receiving physical pixels.
    fn physical_to_dip(app: &App, x: i32, y: i32) -> (f32, f32) {
        // v0.4.19: a native modal window may sit on a monitor with its own
        // DPI; `input_scale` is that window's while one is up.
        let s = app.input_scale();
        (x as f32 / s, y as f32 / s)
    }

    /// A noriba left-button gesture (selection, splitter, scrollbar) is in
    /// flight.
    fn noriba_drag_active(&self, app: &App) -> bool {
        self.dragging
            || app.is_splitter_dragging()
            || app.is_viewer_splitter_dragging()
            || app.is_settings_scrollbar_dragging()
            || app.is_rail_dragging()
            || app.is_preview_dragging()
    }

    /// #3: a press or noriba drag is in flight, so no link hover.
    fn press_in_flight(&self, app: &App) -> bool {
        self.noriba_drag_active(app) || self.pressed_route.iter().any(Option::is_some)
    }

    /// `(x, y)` (physical px) is over the viewer body and a page is shown
    /// there to take forwarded pointer input (Windows visual hosting; the
    /// macOS host never reports one).
    pub(super) fn over_page(app: &App, host: &impl InputHost, x: i32, y: i32) -> bool {
        if !host.viewer_page_shown() && !host.browser_page_shown() {
            return false;
        }
        let (dx, dy) = Self::physical_to_dip(app, x, y);
        match app.hit_test_at(dx, dy) {
            Some(WidgetId::ViewerBody(_)) => host.viewer_page_shown(),
            Some(WidgetId::BrowserBody(_)) => host.browser_page_shown(),
            _ => false,
        }
    }

    /// Hand a pointer event to the page that is shown (the viewer's or the
    /// browser's: a terminal's front pane shows one of them at a time).
    pub(super) fn forward_page_mouse(
        host: &mut impl InputHost,
        kind: ViewerMouseKind,
        x: i32,
        y: i32,
    ) {
        let ev = ViewerMouse { kind, x, y };
        if host.browser_page_shown() {
            host.forward_browser_mouse(ev);
        } else {
            host.forward_viewer_mouse(ev);
        }
    }

    /// Drive `App::render` and react to its result. A successful draw
    /// cancels any pending sync-watchdog timer (there's nothing left to
    /// wait for); a `SyncPending` skip arms it so the window gets another
    /// chance to repaint within 50ms even if the child never sends the
    /// closing ESU. Every render call site goes through here so the
    /// watchdog stays armed/cancelled consistently regardless of what
    /// triggered the frame.
    pub fn render_frame(&mut self, app: &mut App, host: &mut impl InputHost) {
        match app.render() {
            Ok(()) => host.cancel_sync_watchdog(),
            Err(AppError::SyncPending) => host.arm_sync_watchdog(),
            // #397: a lost GPU device is retried by the App on its own deadline.
            Err(other @ AppError::Render(noriba_render::RenderError::DeviceLost(_))) => {
                tracing::warn!(error = %other, "render failed");
            }
            Err(other) => {
                tracing::error!(error = %other, "render failed");
            }
        }
        // #3: Phase A may have shown or dropped a link hover without a move.
        links::take_cursor_change(app, host);
    }

    /// #3: the modifier keys changed without a pointer move (Windows
    /// `WM_KEYDOWN` / `WM_KEYUP` of Ctrl, macOS `flagsChanged:`): show or drop
    /// the link hover under the still pointer.
    pub fn on_modifiers_changed(&mut self, app: &mut App, host: &mut impl InputHost, mods: u32) {
        let busy = self.press_in_flight(app);
        links::on_modifiers_changed(app, host, self.scheme, mods, busy);
    }

    /// Shared key-routing path for both `WM_KEYDOWN` (`is_syskey = false`)
    /// and `WM_SYSKEYDOWN` (`is_syskey = true`, Task 17). Order matters:
    ///
    /// 1. Modal (spec §3.5) — gates all foreground input; skipped for
    ///    syskeys since Alt combos never target a modal text field.
    /// 2. App shortcuts (`shortcut::key_to_shortcut`) — Ctrl+Shift+↑/↓
    ///    project cycling is intercepted here to update `cycling_project`
    ///    rather than going through `App::dispatch_shortcut`; any other
    ///    shortcut that opens a modal first commits an in-progress cycle
    ///    (spec §3.4) so its MRU reorder is not lost.
    /// 3. PTY fallback (paste/copy/scroll/`handle_key`) — WM_KEYDOWN only;
    ///    unbound Command chords never reach the shell. A syskey without a
    ///    character (Alt+Backspace, Alt+arrows, F10) is encoded with its
    ///    modifiers instead (v0.4.22); printable Alt keys go through
    ///    `on_sys_char`.
    ///
    /// `_host` is unused today; it is part of the spec §2.7 signature so
    /// every entry point takes the same `(app, host)` pair. `repeat` is the
    /// Win32 repeat count (macOS passes 1): only a key that goes to the
    /// shell is sent that many times; everything else acts once.
    pub fn route_key(
        &mut self,
        app: &mut App,
        _host: &mut impl InputHost,
        vk: u32,
        mods_bits: u32,
        is_syskey: bool,
        repeat: u16,
    ) -> KeyRouted {
        app.dismiss_tooltip();
        // v0.4.8: record every keydown into the crash-diagnostics action
        // history before any modal/shortcut/PTY branching below — this is
        // the single choke point both WM_KEYDOWN and WM_SYSKEYDOWN pass
        // through.
        app.record_key_down(vk);
        let key_mods = key_mods_from_bits(mods_bits);
        // `TranslateMessage` posts a keydown's WM_CHAR before the next
        // keydown can be retrieved, so an expectation still pending here
        // was never met (the layout produced no WM_CHAR) and must not
        // drop a matching character typed later.
        self.swallow_char = None;

        if !is_syskey
            && let Some(action) =
                app.dispatch_key_maybe_modal_outcome_with(vk, key_mods, None, self.scheme)
        {
            app.invalidate();
            return if matches!(action, ModalKeyAction::Ignore) {
                KeyRouted::NotConsumed
            } else {
                KeyRouted::Consumed
            };
        }
        if self.cancel_rail_drag_on_esc(app, vk) || self.cancel_preview_drag_on_esc(app, vk) {
            return KeyRouted::Consumed;
        }
        // v0.5.17: the reply field (its Ctrl chords' WM_CHAR is dropped too).
        if app.remote_input_key(vk, key_mods, self.scheme) {
            self.expect_control_char(vk);
            return KeyRouted::Consumed;
        }

        if let Some(action) = key_to_shortcut(vk, key_mods, self.scheme) {
            // Armed before acting, like the clipboard chords below.
            self.expect_control_char(vk);
            match action {
                ShortcutAction::CycleProjectPrev => {
                    self.step_project_cycle(app, CycleDirection::Prev);
                    app.invalidate();
                    return KeyRouted::Consumed;
                }
                ShortcutAction::CycleProjectNext => {
                    self.step_project_cycle(app, CycleDirection::Next);
                    app.invalidate();
                    return KeyRouted::Consumed;
                }
                other => {
                    let opens_modal = matches!(
                        other,
                        ShortcutAction::OpenShellPicker
                            | ShortcutAction::OpenNewProject
                            | ShortcutAction::RenameActiveProject
                            | ShortcutAction::DeleteActiveProject
                            | ShortcutAction::CloseActiveTerminal
                            | ShortcutAction::OpenTerminalSettings
                    );
                    if opens_modal && self.cycling_project.is_some() {
                        self.cycling_project = None;
                        app.commit_cycle_mru();
                    }
                    app.dispatch_shortcut(other);
                    app.invalidate();
                    return KeyRouted::Consumed;
                }
            }
        }

        if is_syskey {
            // Alt+F4 stays the window's close chord (`wnd_proc` hands it to
            // DefWindowProc); a modal never takes Alt input. Printable Alt
            // keys are sent from their WM_SYSCHAR (`on_sys_char`), so only
            // keys without a character are encoded here (Alt+Backspace,
            // Alt+arrows, F10, ...).
            if vk != VK_F4
                && app.modal_stack().is_empty()
                && let Some(ev) = vk_to_key_event(vk, mods_bits)
            {
                app.send_key_repeated(ev, repeat);
            }
            return KeyRouted::Consumed;
        }

        if is_paste_chord(vk, key_mods, self.scheme) {
            // Ctrl+Shift+V's WM_CHAR is SYN (0x16): quoted-insert.
            self.expect_control_char(vk);
            if app.handle_clipboard_chord(ClipboardChord::Paste) {
                app.invalidate();
            }
            return KeyRouted::Consumed;
        }
        if is_copy_chord(vk, key_mods, self.scheme) {
            // Ctrl+Shift+C's WM_CHAR is ETX (0x03): it would interrupt
            // the shell.
            self.expect_control_char(vk);
            app.handle_clipboard_chord(ClipboardChord::Copy);
            return KeyRouted::Consumed;
        }
        // Scroll-history shortcuts stay local: they must never reach the
        // shell (PSReadLine would misinterpret Shift+PgUp as a history
        // search) and they specifically do NOT snap the viewport back to
        // live — that's the whole point of using them.
        if is_scroll_page_up_shortcut(vk, mods_bits) {
            if app.active_is_remote() {
                app.send_remote_active_key(InputKey::ScrollUp);
                return KeyRouted::Consumed;
            }
            app.scroll_page_up();
            app.invalidate();
            return KeyRouted::Consumed;
        }
        if is_scroll_page_down_shortcut(vk, mods_bits) {
            if app.active_is_remote() {
                app.send_remote_active_key(InputKey::ScrollDown);
                return KeyRouted::Consumed;
            }
            app.scroll_page_down();
            app.invalidate();
            return KeyRouted::Consumed;
        }
        // A Command chord that is neither a shortcut, a clipboard chord nor
        // a modal key belongs to AppKit (⌘H / ⌘M / ⌘Q, menus) and must
        // never be encoded for the shell (spec §1-3). Windows never sets
        // MOD_CMD, so this is unreachable there.
        if mods_bits & MOD_CMD != 0 {
            return KeyRouted::NotConsumed;
        }
        if app.active_is_remote() {
            if vk == VK_PRIOR && (mods_bits & (MOD_SHIFT | MOD_CTRL | MOD_ALT | MOD_CMD) == 0) {
                app.send_remote_active_key(InputKey::PageUp);
                return KeyRouted::Consumed;
            }
            if vk == VK_NEXT && (mods_bits & (MOD_SHIFT | MOD_CTRL | MOD_ALT | MOD_CMD) == 0) {
                app.send_remote_active_key(InputKey::PageDown);
                return KeyRouted::Consumed;
            }
        }
        if let Some(ev) = vk_to_key_event(vk, mods_bits) {
            app.send_key_repeated(ev, repeat);
            return KeyRouted::Consumed;
        }
        KeyRouted::NotConsumed
    }

    /// A noriba chord the page handed back (Windows `AcceleratorKeyPressed`).
    /// The key never reaches `TranslateMessage`, so no `WM_CHAR` follows:
    /// the expectation `route_key` may arm is cleared, or the next matching
    /// character typed into the terminal would be lost.
    pub fn route_key_from_page(
        &mut self,
        app: &mut App,
        host: &mut impl InputHost,
        vk: u32,
        mods_bits: u32,
        is_syskey: bool,
    ) {
        let _ = self.route_key(app, host, vk, mods_bits, is_syskey, 1);
        self.swallow_char = None;
    }

    /// Advance the in-progress project cycle by one step, starting a new
    /// one anchored on the currently active project if none is in
    /// progress yet. No-ops when fewer than 2 projects exist (nothing to
    /// cycle to).
    fn step_project_cycle(&mut self, app: &mut App, dir: CycleDirection) {
        ProjectCycle::step(&mut self.cycling_project, app, dir);
    }

    /// Key release: releasing the scheme's primary modifier (Windows Ctrl,
    /// Mac Command — reported as `ShortcutScheme::primary_release_vk`)
    /// commits an in-progress project cycle's MRU reorder.
    pub fn on_key_up(&mut self, app: &mut App, vk: u32) {
        ProjectCycle::on_key_up(&mut self.cycling_project, app, self.scheme, vk);
    }

    /// Window focus loss (#15): commits an in-progress project cycle.
    pub fn on_focus_lost(&mut self, app: &mut App) {
        ProjectCycle::on_focus_lost(&mut self.cycling_project, app);
    }

    /// macOS Option+←/→ (spec §1-4): readline word motion, `ESC b` /
    /// `ESC f`, whatever the Option-as-Meta setting. With a modal open the
    /// arrow goes to the modal as usual (text-field caret).
    pub fn route_word_motion(
        &mut self,
        app: &mut App,
        host: &mut impl InputHost,
        vk: u32,
        mods_bits: u32,
    ) -> KeyRouted {
        const VK_LEFT: u32 = 0x25;
        app.dismiss_tooltip();
        if !app.modal_stack().is_empty() || app.remote_input_has_focus() {
            return self.route_key(app, host, vk, mods_bits, false, 1);
        }
        app.record_key_down(vk);
        let word = if vk == VK_LEFT { 'b' } else { 'f' };
        let ev = KeyEvent::char(word).with_modifiers(Modifiers {
            alt: true,
            ..Modifiers::default()
        });
        let sent = app.handle_key(ev);
        app.schedule_frame_after_key(sent);
        KeyRouted::Consumed
    }

    pub fn on_mouse_down(
        &mut self,
        app: &mut App,
        host: &mut impl InputHost,
        button: MouseButton,
        x: i32,
        y: i32,
        mods: u32,
    ) {
        app.dismiss_tooltip();
        // Consecutive clicks within the OS's double-click interval AND
        // within its spatial slop count up (1 → single, 2 → word, 3+ →
        // line). A miss on either resets to 1. Recomputed up front (P3
        // Task 14) so the hit-test/dispatch block below always sees the
        // count for *this* click rather than the stale pre-click value.
        if button == MouseButton::Left {
            let now = Instant::now();
            let within_time = self
                .last_click_at
                .map(|t| now.duration_since(t) <= host.double_click_interval())
                .unwrap_or(false);
            let (slop_x, slop_y) = host.double_click_slop();
            let within_slop = (x - self.last_click_xy.0).abs() <= slop_x
                && (y - self.last_click_xy.1).abs() <= slop_y;
            self.click_count = if within_time && within_slop {
                self.click_count + 1
            } else {
                1
            };
            self.last_click_at = Some(now);
            self.last_click_xy = (x, y);
            // A new left press means a link press's release was lost.
            self.link_pressed = false;
            // #239: a new left press means a rail drag's release was lost.
            if app.is_rail_dragging() {
                app.cancel_rail_drag();
            }
            app.cancel_preview_drag();
        }

        // v0.4.15 (spec §4.1): a non-left button never acts while a
        // left-button gesture (selection, splitter, scrollbar) is in flight.
        if button != MouseButton::Left && self.noriba_drag_active(app) {
            self.pressed_route[button_idx(button)] = None;
            return;
        }

        // v0.5.17: a press outside the reply panel closes it, then acts.
        let (dip_x, dip_y) = Self::physical_to_dip(app, x, y);
        app.close_remote_input_on_press_outside(dip_x, dip_y);

        // v0.5.0: a new press of a button the page still holds means its
        // release was lost; the page's claim on it ends here.
        self.viewer_pressed[button_idx(button)] = false;
        // v0.5.0: a press on the shown page goes to the page (its second
        // quick left press as a double click: the window has no
        // CS_DBLCLKS, plan 2 ruling R1).
        if !self.noriba_drag_active(app)
            && self.pressed_route.iter().all(Option::is_none)
            && Self::over_page(app, host, x, y)
        {
            let kind = if button == MouseButton::Left && self.click_count == 2 {
                ViewerMouseKind::DoubleClick(button)
            } else {
                ViewerMouseKind::Down(button)
            };
            Self::forward_page_mouse(host, kind, x, y);
            self.viewer_pressed[button_idx(button)] = true;
            if host.browser_page_shown() {
                app.browser_focus_body();
            } else {
                app.set_viewer_focused(true);
            }
            return;
        }

        if let Some(widget) = app.hit_test_at(dip_x, dip_y) {
            // #476: a card may become a drag, so it is selected at the release.
            if button == MouseButton::Left
                && self.click_count == 1
                && app.preview_drag_press(&widget, (dip_x, dip_y))
            {
                return;
            }
            let rail_pid = Self::rail_tile_pid(&widget);
            let ctx = dispatch::ClickCtx {
                button: gui_to_dispatch_button(button),
                click_count: self.click_count,
                mods,
            };
            let body_rect = app.main_terminal_body_rect();
            if let Some(action) =
                dispatch::widget_id_to_action(widget, dip_x, dip_y, body_rect, &ctx)
            {
                let is_main_terminal_body =
                    matches!(action, dispatch::WidgetAction::MainTerminalBody { .. });
                // v0.4.15 (spec §4.1): widget actions ignore the button, so
                // only the terminal body may see a non-left press.
                if button != MouseButton::Left && !is_main_terminal_body {
                    self.pressed_route[button_idx(button)] = None;
                    return;
                }
                // #3: Ctrl / Cmd + left on a link opens it; nothing of this
                // click selects or reaches the PTY.
                if is_main_terminal_body
                    && button == MouseButton::Left
                    && links::try_take_click(app, self.scheme, x, y, mods)
                {
                    self.pressed_route[0] = None;
                    self.dragging = false;
                    self.link_pressed = true;
                    self.last_click_at = None;
                    return;
                }
                let route = app.dispatch(action);
                app.invalidate();
                // #239: a single left press on a rail tile may become a drag.
                if let Some(pid) =
                    rail_pid.filter(|_| button == MouseButton::Left && self.click_count == 1)
                {
                    app.rail_drag_press(pid, (dip_x, dip_y));
                }
                if is_main_terminal_body {
                    // `App::dispatch` already routed the click (PTY bytes
                    // sent, or `begin_selection` called) — mirror its
                    // route decision into the router-owned drag/release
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
            // #13: a widget with no action of its own (the sidebar
            // background, `ProjectHeader`, `PreviewCarousel`) is a hit, not
            // a miss; its press does nothing and never reaches the PTY.
            self.pressed_route[button_idx(button)] = None;
            return;
        }
        // A hit-test miss (before the first frame has rendered) falls back
        // to the pre-widget-tree click routing.
        // v0.4.15 (spec §4.1): the pre-widget-tree fallback is left-only.
        // v0.4.19: and never runs under a modal, which owns every click
        // (a miss before the modal's first frame must not reach the
        // terminal behind it).
        if button != MouseButton::Left || !app.modal_stack().is_empty() {
            self.pressed_route[button_idx(button)] = None;
            return;
        }
        let route = app.handle_mouse_click(button, x, y, mods);
        self.pressed_route[button_idx(button)] = Some(route);
        if route == ClickRoute::Pty {
            // Bytes sent to PTY; child will drive repaint. No selection
            // state change and no local invalidate.
            return;
        }
        self.dragging = true;
        app.begin_selection(x, y, mode_for_click_count(self.click_count));
        app.invalidate();
    }

    pub fn on_mouse_move(
        &mut self,
        app: &mut App,
        host: &mut impl InputHost,
        x: i32,
        y: i32,
        buttons: u32,
        mods: u32,
    ) {
        // #239: a move never cancels the rail drag, even with the button up.
        if app.is_rail_dragging() {
            let dip = Self::physical_to_dip(app, x, y);
            if app.rail_drag_move(dip) {
                app.invalidate();
            }
            return;
        }
        if app.is_preview_dragging() {
            let dip = Self::physical_to_dip(app, x, y);
            if app.preview_drag_move(dip) {
                app.invalidate();
            }
            return;
        }
        if app.is_splitter_dragging() {
            host.set_cursor(CursorShape::ResizeLeftRight);
            let (dip_x, _dip_y) = Self::physical_to_dip(app, x, y);
            app.drag_splitter_to(dip_x);
            app.invalidate();
            return;
        }
        if app.is_viewer_splitter_dragging() {
            host.set_cursor(CursorShape::ResizeLeftRight);
            let (dip_x, _dip_y) = Self::physical_to_dip(app, x, y);
            app.drag_viewer_splitter_to(dip_x);
            app.invalidate();
            return;
        }
        if app.is_settings_scrollbar_dragging() {
            let (_dip_x, dip_y) = Self::physical_to_dip(app, x, y);
            app.drag_settings_scrollbar_to(dip_y);
            app.invalidate();
            return;
        }
        // v0.5.0: a page press whose button is up again lost its release
        // (capture lost to Alt+Tab, WM_CAPTURECHANGED); its claim ends here.
        // The page is sent nothing for it: WebView2 resyncs its button
        // state from the next event's virtual keys. Only `viewer_pressed`
        // is cleared this way (macOS never sets it; its left-drag state
        // must never be cleared on a move, v0.4.15).
        for (button, bit) in [
            (MouseButton::Left, MB_LEFT),
            (MouseButton::Middle, MB_MIDDLE),
            (MouseButton::Right, MB_RIGHT),
        ] {
            if buttons & bit == 0 {
                self.viewer_pressed[button_idx(button)] = false;
            }
        }
        // v0.5.0: motion over the shown page, or while a press the page
        // took is held, belongs to the page.
        let pressed = self.viewer_pressed.iter().any(|p| *p);
        let over = !self.noriba_drag_active(app)
            && self.pressed_route.iter().all(Option::is_none)
            && Self::over_page(app, host, x, y);
        if pressed || over {
            Self::forward_page_mouse(host, ViewerMouseKind::Move, x, y);
            host.set_cursor(CursorShape::Page);
            links::clear_hover(app);
            self.viewer_hover = true;
            let prev_hover = app.hover_widget();
            if prev_hover.is_some() {
                app.on_hover_change(prev_hover, None);
                app.invalidate();
            }
            return;
        }
        if std::mem::take(&mut self.viewer_hover) {
            Self::forward_page_mouse(host, ViewerMouseKind::Leave, x, y);
        }
        let (dip_x, dip_y) = Self::physical_to_dip(app, x, y);
        let hit = app.hit_test_at(dip_x, dip_y);
        // #3: no link hover while a press is in flight.
        let busy = self.press_in_flight(app);
        let on_link = links::update_hover(app, self.scheme, x, y, if busy { 0 } else { mods });
        if matches!(hit, Some(WidgetId::Splitter | WidgetId::ViewerSplitter)) {
            host.set_cursor(CursorShape::ResizeLeftRight);
        } else if on_link {
            host.set_cursor(CursorShape::Hand);
        } else {
            host.set_cursor(CursorShape::Arrow);
        }
        let prev_hover = app.hover_widget();
        if hit != prev_hover {
            app.on_hover_change(prev_hover, hit);
            app.invalidate();
        }
        // v0.4.15 (spec §3.3.3): report motion only for buttons whose press
        // the mouse-tracking app actually received.
        let forwarded = pty_pressed_buttons(buttons, &self.pressed_route);
        let route = app.handle_mouse_drag(x, y, forwarded, mods);
        if route == ClickRoute::Pty {
            return;
        }
        // Only extend while the button we started the drag with is still
        // held. Bare hover moves don't do anything (no hover state yet;
        // Feature 7's URL hover will grow this).
        if !self.dragging || (buttons & MB_LEFT) == 0 {
            return;
        }
        app.update_selection(x, y);
        app.invalidate();
    }

    pub fn on_mouse_up(
        &mut self,
        app: &mut App,
        host: &mut impl InputHost,
        button: MouseButton,
        x: i32,
        y: i32,
    ) {
        // v0.5.0: the release of a press the page took goes to the page.
        if std::mem::take(&mut self.viewer_pressed[button_idx(button)]) {
            Self::forward_page_mouse(host, ViewerMouseKind::Up(button), x, y);
            // A leave held back during the press (`on_mouse_leave`) would
            // never come again for a release outside the window, so a
            // release off the page ends the hover here.
            if !self.viewer_pressed.iter().any(|p| *p)
                && !Self::over_page(app, host, x, y)
                && std::mem::take(&mut self.viewer_hover)
            {
                Self::forward_page_mouse(host, ViewerMouseKind::Leave, x, y);
            }
            return;
        }
        // #3: the release of a press that opened a link goes nowhere.
        if links::take_link_release(button, &mut self.link_pressed) {
            return;
        }
        // v0.4.15 (spec §4.1): route a non-left release before the
        // left-button drag state machines below, so it can never end a
        // splitter / scrollbar drag or touch the selection.
        if button != MouseButton::Left {
            if self.pressed_route[button_idx(button)].take() == Some(ClickRoute::Pty) {
                let mods = host.live_modifiers();
                app.handle_mouse_release(button, x, y, mods, ClickRoute::Pty);
            }
            return;
        }
        if app.is_rail_dragging() {
            app.rail_drag_release();
            app.invalidate();
            return;
        }
        if app.is_preview_dragging() {
            app.preview_drag_release();
            app.invalidate();
            return;
        }
        if app.is_splitter_dragging() {
            app.end_splitter_drag();
            app.invalidate();
            return;
        }
        if app.is_viewer_splitter_dragging() {
            app.end_viewer_splitter_drag();
            app.invalidate();
            return;
        }
        if app.is_settings_scrollbar_dragging() {
            app.end_settings_scrollbar_drag();
            app.invalidate();
            return;
        }
        // WM_LBUTTONUP does not carry modifier state in wParam, so we
        // still reconstruct live keyboard state for the SGR byte's own
        // modifier bits below — but the *route* itself is never
        // re-derived from it. It's pinned to whatever `on_mouse_down`
        // decided for this button, so a press/release pair can't split
        // across Selection/Pty when Shift gets toggled mid-click (final
        // review finding I2). A left release with no matching press (e.g.
        // the press landed on a widget other than the terminal body) falls
        // back to Selection, the pre-Feature-3 default.
        let mods = host.live_modifiers();
        let forced_route = self.pressed_route[button_idx(button)]
            .take()
            .unwrap_or(ClickRoute::Selection);
        let route = app.handle_mouse_release(button, x, y, mods, forced_route);
        if route == ClickRoute::Pty {
            return;
        }
        // v0.4.15 (spec §3.3.4): a drag / word / line selection is copied the
        // moment the button is released. A bare click has no effective
        // selection, so `copy_selection_to_clipboard` leaves the clipboard
        // alone.
        if should_copy_on_release(
            app.clipboard_settings().copy_on_select,
            route,
            self.dragging,
        ) {
            app.copy_selection_to_clipboard();
        }
        self.dragging = false;
        // The selection itself stays put — it only clears on input sent
        // to the shell, resize, a screen switch or clear, scrollback
        // eviction of its rows, or a fresh mouse-down elsewhere.
    }

    /// The pointer left the view (macOS `mouseExited:`, Windows
    /// `WM_MOUSELEAVE`, armed by main-window moves (#3) and page moves;
    /// never during a capture): clear the hover widget so its hover fade runs out, and tell
    /// the page the pointer is gone unless a page press is still held.
    pub fn on_mouse_leave(&mut self, app: &mut App, host: &mut impl InputHost) {
        links::clear_hover(app);
        let prev_hover = app.hover_widget();
        if prev_hover.is_some() {
            app.on_hover_change(prev_hover, None);
            app.invalidate();
        }
        // A press the page took owns the pointer until its release: Win32
        // posts WM_MOUSELEAVE when SetCapture runs with TME_LEAVE armed, and
        // a Leave there would cut the page's drag selection short. The hover
        // stays set, so a leave after the release still reaches the page.
        if self.viewer_pressed.iter().any(|p| *p) {
            return;
        }
        if std::mem::take(&mut self.viewer_hover) {
            Self::forward_page_mouse(host, ViewerMouseKind::Leave, 0, 0);
        }
    }

    pub fn on_anim_tick(&mut self, app: &mut App) {
        // Advance any active animations, then invalidate so the next
        // paint re-renders their new state.
        app.animations_mut().tick(Instant::now());
        app.drive_modal_animation();
        // Put the tick source back to sleep once every hover fade,
        // gradient-bar transition, and modal open/close animation has
        // finished — otherwise it would keep ticking (and this handler
        // would keep invalidating) forever after the very first hover or
        // modal open.
        let hover_animating = app.animations_mut().is_active();
        let modal_animating = app.is_modal_animating();
        set_anim_tick_awake(!app.is_window_hidden() && (hover_animating || modal_animating));
        app.invalidate();
    }

    pub fn on_blink_tick(&mut self, app: &mut App) {
        let before = app.blink_visible();
        app.toggle_blink();
        // A tick inside the hold after a key (v0.5.10) changes nothing.
        if app.blink_visible() == before {
            return;
        }
        // v0.5.17: the reply field's caret is no part of the cursor rect.
        if app.state().remote_input.is_some() {
            app.repaint_remote_input_blink();
            return;
        }
        // v0.4.7: partial invalidate (MainTerminal body_rect) instead of
        // the old full-client-area InvalidateRect. Falls back to full
        // invalidate on Empty state / pre-first-frame.
        app.invalidate_for_blink();
    }
}
