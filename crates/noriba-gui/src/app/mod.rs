//! The application core: owns every live `Session`, the UI-routing
//! `AppState`, and the render/device/painter stack, and wires them
//! together once per frame.
//!
//! `App::render` pumps every session's PTY output, builds a fresh
//! `WidgetTree` from `AppState` plus the current viewport rect
//! (`build_widget_tree`), resizes each session in the active project to
//! that tree's `MainTerminalContainer` body rect
//! (`resize_all_project_sessions_to_layout`), then walks the tree to
//! draw it and rebuild the hit-test map (`walk_and_draw`). Input from
//! `Runner` in `main.rs` either calls an `App` method directly (keys,
//! wheel, IME) or queries `hit_test_at` and routes the result through
//! `dispatch` to resolve a `WidgetAction`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub use noriba_config::BellStyle;
use noriba_config::settings::{CURRENT_SETTINGS_SCHEMA_VERSION, SettingsState, TerminalSettings};
use noriba_config::workspace::WorkspaceState;
use noriba_config::{Config, FontConfig};
use noriba_gallery::fonts::FontLoader;
use noriba_gallery::primitives::{BodyMdFontMetrics, CompositionSnapshot, KeyMods, Rect};
use noriba_gallery::tokens::{Palette, Rgb};
use noriba_gallery::widgets::MainTerminalContainer;
use noriba_input::{
    KeyEvent, MouseAction as InputMouseAction, MouseButton as InputMouseButton, MouseModifiers,
    encode, encode_mouse_event, encode_wheel,
};
use noriba_pty::{Pty, PtySpec, WakeFn, WindowsPty};
use noriba_render::{GraphicsDevice, GridPainter, RenderSurface};
use noriba_terminal::{
    CursorStyle, MouseTrackingMode, SYNC_OUTPUT_TIMEOUT_MS, SelectionMode, TerminalDefaults,
};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::UI::Input::Ime::{
    CANDIDATEFORM, CFS_EXCLUDE, CFS_POINT, COMPOSITIONFORM, CPS_CANCEL, ImmGetContext,
    ImmNotifyIME, ImmReleaseContext, ImmSetCandidateWindow, ImmSetCompositionWindow,
    NI_COMPOSITIONSTR,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, PostQuitMessage};

use crate::animation::{AnimationState, SplitterDrag};
use crate::composition::CompositionState;
use crate::dispatch::{self, WidgetAction};
use crate::hit_test::HitTestMap;
use crate::session::Session;
use crate::shadows::PhaseShadows;
use crate::shortcut::ShortcutAction;
use crate::state::app_state::{AppState, TerminalCycleDir, ToastItem};
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::modal::{Modal, ModalAnimation, ModalForm, ModalKeyAction, handle_modal_key};
use crate::state::project::{TerminalSpec, TerminalStatus};
use crate::state::shell_choice::{ShellChoice, ShellInit};
use crate::state::window_snapshot::normalize_placement;
use crate::widget_id::{NewTerminalShell, WidgetId};
use crate::widget_tree::build::build_widget_tree;
use crate::widget_tree::draw::{GridDrawContext, walk_and_draw};
use crate::widget_tree::{WidgetNode, WidgetTree};

use crate::window::{
    MB_LEFT, MB_MIDDLE, MB_RIGHT, MOD_ALT, MOD_CTRL, MOD_SHIFT, MouseButton as GuiMouseButton,
    WM_NORIBA_WAKE, Window, dip_to_px, set_anim_tick_awake,
};

/// Uniform inset applied to the widget-tree viewport on every side —
/// keeps the sidebar / preview strip / main terminal container from
/// sitting flush against the window's client-area edge and gives the
/// whole app a soft margin. The leftover strip is filled by
/// `App::render`'s `Clear` with the canvas background, so no widget
/// has to know it exists.
const WINDOW_PADDING_DIP: f32 = 12.0;

/// What `App::handle_mouse_*` decided to do with an incoming event.
/// The Runner uses this to know whether it should still drive its
/// selection-UI state machine (click count, drag flag) — `Pty` events
/// bypass the selection entirely.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickRoute {
    Selection,
    Pty,
}

/// Pure decision function for click routing. Extracted so `mouse_route_tests`
/// can exercise the matrix without an `App` / `Terminal` / `Session`.
pub(crate) fn route_mouse_pure(tracking: MouseTrackingMode, mods: u32) -> ClickRoute {
    let shift = mods & MOD_SHIFT != 0;
    if tracking == MouseTrackingMode::Off || shift {
        ClickRoute::Selection
    } else {
        ClickRoute::Pty
    }
}

/// Pure decision function for `App::handle_mouse_drag`. Layers a
/// bare-hover filter on top of `route_mouse_pure`: xterm's ?1002
/// (ButtonEvent) tracking only reports motion *while a button is held* —
/// hover-only motion belongs to ?1003, a documented non-goal (spec §2) —
/// so any `WM_MOUSEMOVE` with no tracked button in `buttons` stays local
/// regardless of tracking mode or Shift.
pub(crate) fn drag_should_route_to_pty(
    tracking: MouseTrackingMode,
    buttons: u32,
    mods: u32,
) -> ClickRoute {
    if buttons & (MB_LEFT | MB_MIDDLE | MB_RIGHT) == 0 {
        return ClickRoute::Selection;
    }
    if tracking != MouseTrackingMode::ButtonEvent {
        return ClickRoute::Selection;
    }
    route_mouse_pure(tracking, mods)
}

/// Translate our GUI-side modifier bitfield into `noriba-input`'s
/// `MouseModifiers` struct. Keeps the encoding call sites terse and
/// makes it obvious which bits map where.
fn mods_to_input(mods: u32) -> MouseModifiers {
    MouseModifiers {
        shift: mods & MOD_SHIFT != 0,
        alt: mods & MOD_ALT != 0,
        ctrl: mods & MOD_CTRL != 0,
    }
}

/// Translate GUI-side `MouseButton` (Left/Middle/Right only for click)
/// into `noriba-input`'s enum. Wheel gets its own callers.
fn gui_button_to_input(b: GuiMouseButton) -> InputMouseButton {
    match b {
        GuiMouseButton::Left => InputMouseButton::Left,
        GuiMouseButton::Middle => InputMouseButton::Middle,
        GuiMouseButton::Right => InputMouseButton::Right,
    }
}

/// Translate `dispatch`'s copy of `MouseButton` (lib-side, free of
/// `windows-rs`) into the window layer's (bin-side, Win32-facing) —
/// the inverse of `gui_to_dispatch_button` in `main.rs`. `App::dispatch`'s
/// `MainTerminalBody` arm needs this to reuse `handle_mouse_click`.
fn dispatch_button_to_gui(b: dispatch::MouseButton) -> GuiMouseButton {
    match b {
        dispatch::MouseButton::Left => GuiMouseButton::Left,
        dispatch::MouseButton::Middle => GuiMouseButton::Middle,
        dispatch::MouseButton::Right => GuiMouseButton::Right,
    }
}

/// Turn a click count into the selection mode a user expects: single =
/// character, double = word, triple (or more) = line. Used by
/// `App::dispatch`'s `MainTerminalBody` arm; moved here from `main.rs`
/// in P3 Task 14 when the selection state machine folded into `dispatch`.
pub fn mode_for_click_count(count: u32) -> SelectionMode {
    match count {
        1 => SelectionMode::Character,
        2 => SelectionMode::Word,
        _ => SelectionMode::Line,
    }
}

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("render: {0}")]
    Render(#[from] noriba_render::RenderError),
    #[error("pty: {0}")]
    Pty(#[from] noriba_pty::PtyError),
    #[error("font: {0}")]
    Font(#[from] noriba_gallery::fonts::FontError),
    #[error("draw: {0}")]
    Draw(#[from] noriba_gallery::primitives::DrawError),
    /// Signals that the current frame was intentionally skipped because
    /// the child is inside a `?2026` synchronized update block. Not a
    /// true error — the caller (Runner) treats it as "arm the watchdog
    /// timer and try again shortly".
    #[error("sync output active, paint deferred")]
    SyncPending,
}

/// What `App::handle_wheel` decided to do with an incoming wheel event.
/// A three-state outcome so the Runner can invalidate the client area
/// only for `LocalScrolled` (where the visible viewport changed) and
/// skip repaint for `NoOp` (accumulator not yet at a full notch — a
/// common Precision Touchpad path) and `PtyForwarded` (the child will
/// drive the next repaint via `WM_NORIBA_WAKE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WheelOutcome {
    NoOp,
    LocalScrolled,
    PtyForwarded,
}

/// Active visual bell flash animation state (v0.4.4+).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BellFlashAnim {
    pub start_time: Instant,
    pub duration_ms: u32,
}

impl BellFlashAnim {
    /// Calculate current screen flash alpha at `now`.
    /// Starts at 0.25 at elapsed = 0ms and linearly fades to 0.0 at 120ms.
    /// Returns `None` if elapsed >= duration_ms (120ms).
    pub fn alpha_at(&self, now: Instant) -> Option<f32> {
        let duration = self.duration_ms as f32;
        if duration <= 0.0 {
            return None;
        }
        let elapsed = now.saturating_duration_since(self.start_time).as_millis() as f32;
        if elapsed >= duration {
            None
        } else {
            Some(0.25 * (1.0 - elapsed / duration))
        }
    }
}

/// Actions decided by the 2x2 bell dispatch matrix (v0.4.4+).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BellDispatchActions {
    pub play_sound: bool,
    pub flash_screen: bool,
    pub flash_taskbar: bool,
    pub unread_terminals: Vec<TerminalId>,
}

/// Pure evaluation of the 2x2 bell dispatch matrix (Window State x Terminal State)
/// across active/inactive sessions.
pub fn evaluate_bell_dispatch(
    bell_style: BellStyle,
    is_window_active: bool,
    active_tid: Option<TerminalId>,
    session_bells: &[(TerminalId, u64)],
) -> BellDispatchActions {
    if bell_style == BellStyle::Off {
        return BellDispatchActions::default();
    }

    let mut any_bell = false;
    let mut active_bell = false;
    let mut unread_terminals = Vec::new();

    for &(tid, count) in session_bells {
        if count > 0 {
            any_bell = true;
            if Some(tid) == active_tid {
                active_bell = true;
            } else if (bell_style == BellStyle::All || bell_style == BellStyle::Visual)
                && !unread_terminals.contains(&tid)
            {
                unread_terminals.push(tid);
            }
        }
    }

    if !any_bell {
        return BellDispatchActions::default();
    }

    let play_sound = bell_style == BellStyle::All || bell_style == BellStyle::Audible;
    let flash_screen =
        active_bell && (bell_style == BellStyle::All || bell_style == BellStyle::Visual);
    let flash_taskbar =
        !is_window_active && (bell_style == BellStyle::All || bell_style == BellStyle::Visual);

    BellDispatchActions {
        play_sound,
        flash_screen,
        flash_taskbar,
        unread_terminals,
    }
}

pub struct App {
    /// Every live shell session, keyed by its `TerminalId`. Exactly one
    /// entry exists in P3 Task 2 (the auto-created startup terminal);
    /// later tasks populate this as the user opens more terminals.
    sessions: HashMap<TerminalId, Session>,
    /// UI + session-routing state (spec §5.1): which project/terminal is
    /// active, sidebar/carousel bookkeeping, focus/hover. Carries no
    /// PTY/Session handles itself — those live in `sessions` above.
    state: AppState,
    /// Graphics device + swap-chain surface + grid painter. Before P2.5
    /// these were bundled inside `Renderer`, which owned the frame and
    /// therefore could not be nested inside another one. `App` owns them
    /// now so `render` can open one frame and draw everything into it.
    device: GraphicsDevice,
    surface: RenderSurface,
    pub painter: GridPainter,
    /// DPI scale relative to 96 DPI. Moves on WM_DPICHANGED. Exposed via
    /// `present_scale` at every DIP → physical boundary.
    dpi_scale: f32,
    // Cursor blink phase, toggled by `toggle_blink` on the window's blink
    // timer. `true` means "cursor visible" for the current frame; `false`
    // means the blink is in its off phase. Steady (non-blinking) cursor
    // styles ignore this because `render` always shows them.
    blink_visible: bool,
    /// Active IME composition, if any. `Some` between
    /// `on_ime_start` and (`on_ime_result` OR `on_ime_end`); `None`
    /// otherwise. `render` overlays this at the cursor cell during
    /// `App::render` when present.
    composition: Option<CompositionState>,
    /// Running sum of raw `WM_MOUSEWHEEL` deltas that have not yet
    /// crossed a `WHEEL_DELTA` (120) threshold. Feeds
    /// `wheel::accumulate_wheel` so Precision Touchpad's small,
    /// high-frequency deltas accumulate into whole notches instead of
    /// being truncated to zero. Reset to the incoming delta on a
    /// direction reversal; see `wheel::accumulate_wheel` doc.
    wheel_accumulator: i32,
    /// Cached "how many lines per wheel notch" — mirrors the user's
    /// `SPI_GETWHEELSCROLLLINES` setting. Seeded by the Runner at
    /// startup and refreshed when Windows broadcasts `WM_SETTINGCHANGE`
    /// for the mouse setting (Task 5). Default 3 (Windows Terminal /
    /// iTerm default) if the seed hasn't happened yet. `u32` because
    /// the OS SPI returns unsigned; cast to `i32` at multiplication
    /// with `notches`.
    cached_scroll_lines: u32,
    /// Widget-level animation state (hover fade, gradient bars, etc.).
    /// Phase 0 scaffold — empty struct that always reports inactive.
    animations: AnimationState,
    /// Pre-baked elevation shadows for the P3 widget tree (spec §6.4).
    /// Baked once here and re-baked in `rescale` on a DPI change.
    shadows: PhaseShadows,
    /// Mint & Sky Studio design tokens (spec §6.1). Built once — the
    /// palette has no DPI dependence, unlike `shadows`.
    palette: Palette,
    /// Custom DirectWrite font collection backing every P3 widget's
    /// text (spec §6.2). Built once against the shared `IDWriteFactory`.
    fonts: FontLoader,
    /// The widget tree drawn on the most recent successful frame. `None`
    /// until the first `render` call. Read by `main_terminal_body_rect`
    /// to translate a `MainTerminal` hit into body-local coordinates.
    last_tree: Option<WidgetTree>,
    /// Every hit-testable widget rect from the most recent successful
    /// `render` call, rebuilt from scratch each frame during the same
    /// paint walk that draws the widget tree (`widget_tree::draw::walk_and_draw`).
    /// `hit_test_at` queries this between frames — mouse events don't
    /// re-run layout or drawing just to answer "what's under the cursor".
    hits: HitTestMap,
    /// The window handle, squashed to `isize` the same way `App::new`'s
    /// startup `WakeFn` closure captures it. Stored so `spawn_terminal`
    /// can build a fresh `WakeFn` for each terminal opened after startup
    /// without `App` needing to hold a non-`Send` `HWND` directly.
    hwnd_raw: isize,
    /// `TerminalDefaults` derived from `config.toml` at startup (cursor
    /// style/blink, scrollback length). Every terminal — the startup one
    /// and any `spawn_terminal` creates later — is built with the same
    /// defaults.
    pub terminal_defaults: TerminalDefaults,
    /// Active cursor style for terminals.
    pub cursor_style: CursorStyle,
    /// Active cursor blinking state for terminals.
    pub cursor_blinking: bool,
    /// Set by `App::new` (Task 5). Taken by `WM_CLOSE` (Task 6). `None`
    /// means either pre-Task-5 landing state or post-shutdown —
    /// `mark_dirty` is a no-op in both cases.
    pub save: Option<crate::state::persist::SaveHandle<WorkspaceState>>,
    /// Background save handle for `settings.toml` (window geometry).
    /// Spawned alongside `save` in `App::new`; flushed on both close
    /// paths (`on_close_request`, the `ExitApp` modal confirm) right
    /// after the workspace flush.
    pub settings_save: Option<crate::state::persist::SaveHandle<SettingsState>>,
    /// Live snapshot of user-global settings (v0.3.4 window geometry +
    /// v0.3.5 drag_drop). Loaded at startup by `main.rs` and passed to
    /// `App::new`. Read-only from within `App` in v0.3.5; v0.4.0's
    /// Settings modal will add a setter that mutates this snapshot
    /// before calling `mark_settings_dirty`, which already persists
    /// both window geometry AND `self.settings.drag_drop`.
    pub settings: SettingsState,
    /// Cached system font families enumerated via DirectWrite (v0.4.0 Task 5).
    pub cached_system_fonts: Option<Arc<Vec<String>>>,
    /// Active visual bell flash animation state, if currently flashing (v0.4.4+).
    pub bell_flash: Option<BellFlashAnim>,
}

/// Build the `PtySpec` for a persisted or first-run `TerminalSpec` at
/// `cols` x `rows` — the same `ShellChoice::to_pty_spec` call `App::new`
/// (pre-Task-5) and `App::spawn_terminal` already used, extracted so
/// `restore_from_workspace` and `first_run` share it too.
fn pty_spec_for(spec: &TerminalSpec, cols: u16, rows: u16) -> (PtySpec, ShellInit) {
    spec.shell.to_pty_spec(cols, rows, spec.cwd.as_deref())
}

/// Spawn a ConPTY-backed `Session` for `pty_spec`, wired to post
/// `WM_NORIBA_WAKE` to `hwnd_raw` on every output chunk / exit. Extracted
/// in Task 5 from the wake-closure construction that `App::new` and
/// `App::spawn_terminal` used to duplicate, so `restore_from_workspace`
/// and `first_run` can reuse it too.
fn spawn_session(
    pty_spec: PtySpec,
    init: ShellInit,
    hwnd_raw: isize,
    cols: u16,
    rows: u16,
    defaults: TerminalDefaults,
) -> Result<Session, AppError> {
    let wake: WakeFn = std::sync::Arc::new(move || unsafe {
        let _ = PostMessageW(
            Some(HWND(hwnd_raw as *mut _)),
            WM_NORIBA_WAKE,
            WPARAM(0),
            LPARAM(0),
        );
    });
    let mut pty = WindowsPty::spawn_with_wake(pty_spec, Some(wake))?;
    if let ShellInit::SendBytes(bytes) = init {
        // Best-effort: shell may not be ready to read for a few ms after
        // spawn; portable-pty buffers writes so the bytes reach stdin once
        // the master pipe drains. A write failure here isn't fatal — the
        // shell still works, cwd tracking just doesn't fire for it.
        if let Err(e) = pty.write(&bytes) {
            tracing::warn!(target: "noriba", "cwd hook install failed: {e:?}");
        }
    }
    Ok(Session::with_defaults(Box::new(pty), cols, rows, defaults))
}

/// Rebuild every persisted project/terminal from a loaded workspace,
/// spawning a ConPTY session for each `TerminalSpec` in
/// `project.terminals[]` order (spec §6.2). A terminal whose shell fails
/// to spawn (e.g. a WSL distro that was uninstalled since last run) is
/// logged and dropped from `AppState` rather than aborting the whole
/// restore — `initial_dirty` (the returned `bool`) tells `App::new`
/// whether to persist that pruned state right away.
fn restore_from_workspace(
    ws: WorkspaceState,
    hwnd_raw: isize,
    cols: u16,
    rows: u16,
    defaults: TerminalDefaults,
) -> Result<(AppState, HashMap<TerminalId, Session>, bool), AppError> {
    let mut state = AppState::from_workspace(&ws);
    let mut sessions = HashMap::new();

    // Collect failed spec ids and remove them after the walk — mutating
    // `state.projects` while iterating it above is awkward.
    let mut failed: Vec<TerminalId> = Vec::new();
    for project in &state.projects {
        for spec in &project.terminals {
            let (pty_spec, init) = pty_spec_for(spec, cols, rows);
            match spawn_session(pty_spec, init, hwnd_raw, cols, rows, defaults) {
                Ok(session) => {
                    sessions.insert(spec.id, session);
                }
                Err(e) => {
                    tracing::warn!(
                        terminal_id = %spec.id.into_uuid(),
                        shell = ?spec.shell,
                        error = %e,
                        "restore: failed to spawn shell for persisted terminal; skipping"
                    );
                    failed.push(spec.id);
                }
            }
        }
    }
    let partial_failure = !failed.is_empty();
    for tid in failed {
        state.close_terminal(tid);
    }

    if let Some(tid) = state.active_terminal {
        state.ensure_preview_visible(tid);
    }

    let session_count: usize = state.projects.iter().map(|p| p.terminals.len()).sum();
    tracing::info!(
        projects = state.projects.len(),
        sessions = session_count,
        "workspace restored"
    );

    Ok((state, sessions, partial_failure))
}

/// No persisted workspace: seed the single default ("General") project
/// and spawn one terminal for it, using `cli_shell` (the `--shell` flag)
/// when given, else the config file's `[shell]` default. Always reports
/// `initial_dirty = true` so `App::new` persists this freshly-seeded
/// state on the very first save tick rather than waiting for the user to
/// mutate something.
fn first_run(
    cli_shell: Option<ShellChoice>,
    config: &Config,
    hwnd_raw: isize,
    cols: u16,
    rows: u16,
    defaults: TerminalDefaults,
) -> Result<(AppState, HashMap<TerminalId, Session>, bool), AppError> {
    let (mut state, pid) = AppState::seeded();
    let shell = cli_shell.unwrap_or_else(|| ShellChoice::from_config(config));
    let (pty_spec, init) = shell.to_pty_spec(cols, rows, None);
    let spec = TerminalSpec::plant(shell, pty_spec.cwd.clone());
    let session = spawn_session(pty_spec, init, hwnd_raw, cols, rows, defaults)?;
    let tid = spec.id;
    state
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .expect("seeded() always returns the id of its own project")
        .terminals
        .push(spec);
    state.active_terminal = Some(tid);
    let mut sessions = HashMap::new();
    sessions.insert(tid, session);
    Ok((state, sessions, true))
}

/// Bridges the wnd_proc-facing `CompositionState` (IMM32 wchar/attr
/// layout, `noriba-gui`-local) into the widget-facing `CompositionSnapshot`
/// (`noriba-gallery`'s `TextField::on_composition_update` input) so a
/// single IMM32 read feeds either destination.
impl From<&CompositionState> for CompositionSnapshot {
    fn from(cs: &CompositionState) -> Self {
        Self {
            text: cs.text.clone(),
            attrs: cs.attrs.clone(),
            cursor_wchar: cs.cursor_wchar,
        }
    }
}

impl App {
    pub fn new(
        hwnd: HWND,
        config: &Config,
        dpi_scale: f32,
        workspace: Option<WorkspaceState>,
        cli_shell: Option<ShellChoice>,
        settings: SettingsState,
    ) -> Result<Self, AppError> {
        let cols = config.grid.cols.max(1);
        let rows = config.grid.rows.max(1);

        // The swap chain wants an initial physical size. We ask the OS
        // for the window's current client area rather than pass a 1x1
        // placeholder — the window has already been created by main.rs
        // at some initial size, and matching that avoids a frame of
        // degenerate paint before the first WM_SIZE arrives.
        let (initial_w, initial_h) = unsafe {
            use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
            // (falls back to 1x1 if GetClientRect fails, which is what
            // the earlier placeholder did anyway.)
            let mut rect = windows::Win32::Foundation::RECT::default();
            if GetClientRect(hwnd, &mut rect).is_ok() {
                let w = (rect.right - rect.left).max(1) as u32;
                let h = (rect.bottom - rect.top).max(1) as u32;
                (w, h)
            } else {
                (1u32, 1u32)
            }
        };
        // Clamp once here so the value `App` stores is exactly the one
        // the surface and painter were built with. Both clamp defensively
        // too, but `present_scale` reads the stored copy, so it has to be
        // the same number.
        let dpi_scale = dpi_scale.max(0.1);
        let device = GraphicsDevice::new()?;
        let surface = RenderSurface::new(&device, hwnd, initial_w, initial_h, dpi_scale)?;
        let font_cfg = FontConfig {
            family: settings.terminal.font.family.clone(),
            size: settings.terminal.font.size,
        };
        let theme_cfg =
            noriba_config::color_scheme::find_color_scheme(&settings.terminal.color_scheme)
                .map(|s| s.to_theme_config())
                .unwrap_or(config.theme);
        let painter = GridPainter::new(&device, &font_cfg, &theme_cfg, dpi_scale)?;
        let shadows = crate::shadows::bake_all(&device)
            .map_err(|e| AppError::Render(noriba_render::RenderError::Hr(e.to_string())))?;
        let fonts = FontLoader::new(device.dwrite_factory())?;
        let palette = Palette::mint_and_sky_studio_light();

        // HWND wraps a raw pointer that is not `Send`, but the numeric handle
        // value itself is thread-safe to pass to `PostMessage`. Squash it to
        // `isize` for the move and reconstitute it inside the closure.
        let hwnd_raw = hwnd.0 as isize;
        let cursor_style: CursorStyle = settings.terminal.cursor.style.into();
        let cursor_blinking = settings.terminal.cursor.blinking;
        let defaults = TerminalDefaults {
            cursor_style,
            cursor_blinking,
            scrollback_lines: config.scrollback.lines,
        };

        // Restore every persisted project/terminal, or seed a single
        // default project + one CLI-specified terminal when no workspace
        // exists yet (spec §6).
        let (mut state, sessions, initial_dirty) = match workspace {
            Some(ws) => restore_from_workspace(ws, hwnd_raw, cols, rows, defaults)?,
            None => first_run(cli_shell, config, hwnd_raw, cols, rows, defaults)?,
        };
        // Task 18: preselect the ShellPicker with whatever shell was last
        // spawned, persisted independently of the per-workspace layout.
        if let Some(persisted) = settings.last_spawned_shell.as_ref() {
            state.last_spawned_shell = Some(
                crate::state::persist::persisted_to_new_terminal_shell(persisted),
            );
        }

        // Seed the active terminal's accent bar as already fully faded in
        // (a start time far enough in the past that `HoverFade`'s duration
        // has already elapsed) rather than leaving `animations.gradient_bars`
        // empty — otherwise the very first frame would show no bar at all
        // until the user switched terminals once, since `gradient_value`
        // defaults to 0.0 for an id that has never been animated.
        let mut animations = AnimationState::new();
        if let Some(tid) = state.active_terminal {
            animations.start_gradient_in(tid, Instant::now() - Duration::from_millis(1000));
        }

        let save = crate::state::persist::SaveHandle::<WorkspaceState>::spawn(
            noriba_config::workspace_io::default_workspace_path(),
        );
        let settings_save = crate::state::persist::SaveHandle::<SettingsState>::spawn(
            noriba_config::settings_io::default_settings_path(),
        );

        let app = Self {
            sessions,
            state,
            device,
            surface,
            painter,
            dpi_scale,
            blink_visible: true,
            composition: None,
            wheel_accumulator: 0,
            cached_scroll_lines: 3,
            animations,
            shadows,
            palette,
            fonts,
            last_tree: None,
            hits: HitTestMap::new(),
            hwnd_raw,
            terminal_defaults: defaults,
            cursor_style,
            cursor_blinking,
            save: Some(save),
            settings_save: Some(settings_save),
            settings,
            cached_system_fonts: None,
            bell_flash: None,
        };
        if initial_dirty {
            app.mark_dirty();
        }
        Ok(app)
    }

    /// Push the current `AppState` snapshot to the background save thread,
    /// if one has been spawned (`save` is `None` before Task 5 wires
    /// `App::new` to spawn it, and after `WM_CLOSE` takes it for shutdown
    /// flush — both cases make this a no-op).
    fn mark_dirty(&self) {
        if let Some(save) = self.save.as_ref() {
            save.mark_dirty(crate::state::persist::snapshot(&self.state));
        }
    }

    /// Snapshot the window's current placement via `GetWindowPlacement`
    /// plus the rest of `AppState`'s settings-facing fields (`drag_drop`,
    /// `last_spawned_shell`), and push the combined `SettingsState` to the
    /// background settings-save thread, if one has been spawned. Called
    /// from every code path that responds to `WM_SIZE` / `WM_MOVE`
    /// (`App::resize`, `Runner::on_window_move` in `main.rs`) and, since
    /// Task 18, from `spawn_terminal` after recording `last_spawned_shell`.
    /// `pub` because `Runner` — the `WindowHandler` impl — lives in the
    /// `noriba-gui` bin crate, a separate crate from this lib, so it cannot
    /// reach a private method here.
    ///
    /// A `GetWindowPlacement` failure is logged and swallowed rather than
    /// propagated — losing one geometry snapshot is harmless, and this is
    /// called from hot paths (every resize/move) that must never panic.
    pub fn mark_settings_dirty(&self) {
        let Some(save) = self.settings_save.as_ref() else {
            return;
        };
        let hwnd = HWND(self.hwnd_raw as *mut _);
        let mut wp = windows::Win32::UI::WindowsAndMessaging::WINDOWPLACEMENT {
            length: std::mem::size_of::<windows::Win32::UI::WindowsAndMessaging::WINDOWPLACEMENT>()
                as u32,
            ..Default::default()
        };
        let window = if unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetWindowPlacement(hwnd, &mut wp)
        }
        .is_ok()
        {
            Some(normalize_placement(wp))
        } else {
            tracing::debug!("GetWindowPlacement failed, using existing window settings");
            self.settings.window.clone()
        };
        save.mark_dirty(SettingsState {
            schema_version: CURRENT_SETTINGS_SCHEMA_VERSION,
            window,
            drag_drop: self.settings.drag_drop,
            last_spawned_shell: self
                .state
                .last_spawned_shell
                .map(crate::state::persist::new_terminal_shell_to_persisted),
            terminal: self.settings.terminal.clone(),
        });
    }

    /// The session driving the currently active terminal, if any.
    pub fn active_session(&self) -> Option<&Session> {
        let tid = self.state.active_terminal?;
        self.sessions.get(&tid)
    }

    /// Mutable access to the session driving the currently active
    /// terminal, if any.
    pub fn active_session_mut(&mut self) -> Option<&mut Session> {
        let tid = self.state.active_terminal?;
        self.sessions.get_mut(&tid)
    }

    /// The `ShellChoice` bound to the currently active terminal, if any.
    /// `None` when no active project / terminal is set. Used by the
    /// v0.3.5 file-drop gate to decide whether WSL path translation
    /// applies (see `crate::drop`).
    fn active_terminal_shell(&self) -> Option<&ShellChoice> {
        let tid = self.state.active_terminal?;
        let pid = self.state.active_project?;
        let project = self.state.projects.iter().find(|p| p.id == pid)?;
        project
            .terminals
            .iter()
            .find(|t| t.id == tid)
            .map(|t| &t.shell)
    }

    pub fn animations_mut(&mut self) -> &mut AnimationState {
        &mut self.animations
    }

    /// Begin dragging the Sidebar/RightSide splitter: snapshot the
    /// pointer's starting x and the sidebar width at that moment (spec
    /// §4.4). Called from `dispatch(StartSplitterDrag)`.
    pub fn start_splitter_drag(&mut self, at_x: f32) {
        self.animations.splitter_drag = Some(SplitterDrag {
            drag_start_x: at_x,
            drag_start_width: self.state.sidebar_width,
        });
    }

    /// Recompute `sidebar_width` from the pointer's current x during an
    /// active splitter drag, clamped to `AppState::SIDEBAR_MIN_PX..=
    /// SIDEBAR_MAX_PX`. A no-op when no drag is in progress.
    pub fn drag_splitter_to(&mut self, x: f32) {
        if let Some(drag) = self.animations.splitter_drag {
            self.state.sidebar_width = splitter_width_at(drag, x);
            self.mark_dirty();
        }
    }

    /// Clear the splitter drag state. Called on mouse-up.
    pub fn end_splitter_drag(&mut self) {
        self.animations.splitter_drag = None;
    }

    /// Whether the Sidebar/RightSide splitter is currently being
    /// dragged. `Runner` consults this to route `on_mouse_move` /
    /// `on_mouse_up` to the splitter instead of selection UI.
    pub fn is_splitter_dragging(&self) -> bool {
        self.animations.splitter_drag.is_some()
    }

    /// Whether the Terminal Settings modal's font list scrollbar is currently
    /// being dragged.
    pub fn is_font_scrollbar_dragging(&self) -> bool {
        if let Some(modal) = self.state.modal_stack.last()
            && let ModalForm::TerminalSettings(state) = &modal.form
        {
            state.is_scrollbar_dragging()
        } else {
            false
        }
    }

    /// Update font list scroll position while the scrollbar thumb is dragged.
    pub fn drag_font_scrollbar_to(&mut self, at_y: f32) {
        if let Some(modal) = self.state.modal_stack.last_mut()
            && let ModalForm::TerminalSettings(state) = &mut modal.form
        {
            state.drag_scrollbar_to(at_y);
            self.invalidate();
        }
    }

    /// Clear the font list scrollbar drag state.
    pub fn end_font_scrollbar_drag(&mut self) {
        if let Some(modal) = self.state.modal_stack.last_mut()
            && let ModalForm::TerminalSettings(state) = &mut modal.form
        {
            state.end_scrollbar_drag();
            self.invalidate();
        }
    }

    /// Whether the Terminal Settings modal's color scheme list scrollbar is currently
    /// being dragged.
    pub fn is_scheme_scrollbar_dragging(&self) -> bool {
        if let Some(modal) = self.state.modal_stack.last()
            && let ModalForm::TerminalSettings(state) = &modal.form
        {
            state.is_scheme_scrollbar_dragging()
        } else {
            false
        }
    }

    /// Update color scheme list scroll position while the scrollbar thumb is dragged.
    pub fn drag_scheme_scrollbar_to(&mut self, at_y: f32) {
        if let Some(modal) = self.state.modal_stack.last_mut()
            && let ModalForm::TerminalSettings(state) = &mut modal.form
        {
            state.drag_scheme_scrollbar_to(at_y);
            self.invalidate();
        }
    }

    /// Clear the color scheme list scrollbar drag state.
    pub fn end_scheme_scrollbar_drag(&mut self) {
        if let Some(modal) = self.state.modal_stack.last_mut()
            && let ModalForm::TerminalSettings(state) = &mut modal.form
        {
            state.end_scheme_scrollbar_drag();
            self.invalidate();
        }
    }

    #[allow(dead_code)] // TODO(P3): call this from wnd_proc once focus can move off MainTerminal
    pub fn focused_widget(&self) -> WidgetId {
        self.state.focused_widget
    }

    /// The widget the pointer was over as of the most recent
    /// `on_hover_change` call. `Runner::on_mouse_move` reads this each
    /// move to decide whether `hit_test_at`'s fresh result actually
    /// changed anything before paying for a fade-start + invalidate.
    pub fn hover_widget(&self) -> Option<WidgetId> {
        self.state.hover_widget
    }

    /// Update which widget is hovered: fade out `prev`'s wash (if any),
    /// fade in `next`'s (if any), and record `next` on `AppState` so the
    /// next `build_widget_tree` / hit-test pass agrees with what's being
    /// drawn. Called from `Runner::on_mouse_move` whenever
    /// `hit_test_at`'s result differs from the previous frame's.
    /// `prev` and `next` are taken as given rather than re-read from
    /// `self.state.hover_widget` so a caller that already has both in
    /// hand (as `Runner` does) doesn't pay for a redundant lookup.
    pub fn on_hover_change(&mut self, prev: Option<WidgetId>, next: Option<WidgetId>) {
        if prev == next {
            return;
        }
        let now = Instant::now();
        if let Some(p) = prev {
            self.animations.start_hover_out(p, now);
        }
        if let Some(n) = next {
            self.animations.start_hover_in(n, now);
        }
        self.state.hover_widget = next;
        self.refresh_anim_tick_awake();
    }

    /// Start the `PreviewCard` accent-bar hand-off: fade out `prev`'s
    /// bar (if it had one) and fade in `next`'s (if any is now active).
    /// Called from every path that can change `AppState::active_terminal`
    /// (`dispatch(SelectTerminal)`, `spawn_terminal`, `close_terminal`)
    /// so the bar visibly transfers instead of jump-cutting.
    fn start_gradient_transition(&mut self, prev: Option<TerminalId>, next: Option<TerminalId>) {
        if prev == next {
            return;
        }
        let now = Instant::now();
        if let Some(p) = prev {
            self.animations.start_gradient_out(p, now);
        }
        if let Some(n) = next {
            self.animations.start_gradient_in(n, now);
        }
        self.refresh_anim_tick_awake();
    }

    /// The single DIP → physical-client-pixel conversion factor.
    ///
    /// Currently just `dpi_scale` (the context's DPI). Kept as a
    /// dedicated method rather than exposing the field directly so a
    /// future factor (accessibility scale, per-view zoom, …) can be
    /// composed in one place without touching every DIP-vs-physical
    /// boundary site.
    pub fn present_scale(&self) -> f32 {
        self.dpi_scale
    }

    /// Read-only view of `AppState::modal_stack`.
    pub fn modal_stack(&self) -> &[Modal] {
        &self.state.modal_stack
    }

    /// Mutable view of `AppState::modal_stack`.
    pub fn modal_stack_mut(&mut self) -> &mut [Modal] {
        &mut self.state.modal_stack
    }

    /// Pure shortcut resolution and dispatch for `(vk, mods)`.
    /// Returns `false` if a modal is active or no shortcut resolved, `true` if handled.
    pub fn handle_key_shortcut(&mut self, vk: u32, mods: KeyMods) -> bool {
        if !self.state.modal_stack.is_empty() {
            return false;
        }
        if let Some(action) = crate::shortcut::key_to_shortcut(vk, mods) {
            return self.dispatch_shortcut(action);
        }
        false
    }

    /// Test helper: construct an `App` with a hidden window, headless Direct2D/DirectWrite,
    /// and no child processes, for integration testing shortcut and modal dispatch.
    #[doc(hidden)]
    pub fn new_test_app() -> Result<Self, AppError> {
        Self::new_test_app_with_settings(SettingsState::default())
    }

    /// Test helper: construct an `App` with pre-populated settings state.
    #[doc(hidden)]
    pub fn new_test_app_with_settings(settings: SettingsState) -> Result<Self, AppError> {
        use windows::Win32::Foundation::HINSTANCE;
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, RegisterClassW, WINDOW_EX_STYLE, WNDCLASSW,
            WS_OVERLAPPEDWINDOW,
        };

        unsafe extern "system" fn test_wnd_proc(
            hwnd: HWND,
            msg: u32,
            wparam: windows::Win32::Foundation::WPARAM,
            lparam: windows::Win32::Foundation::LPARAM,
        ) -> windows::Win32::Foundation::LRESULT {
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }

        let hinstance = unsafe {
            GetModuleHandleW(None)
                .map_err(|e| AppError::Render(noriba_render::RenderError::Hr(e.to_string())))?
        };
        let class_name = windows::core::w!("NoribaTestWindowClass");
        let wnd_class = WNDCLASSW {
            lpfnWndProc: Some(test_wnd_proc),
            hInstance: HINSTANCE(hinstance.0),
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
                windows::core::w!("NoribaTest"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                800,
                600,
                None,
                None,
                Some(HINSTANCE(hinstance.0)),
                None,
            )
            .map_err(|e| AppError::Render(noriba_render::RenderError::Hr(e.to_string())))?
        };

        let dpi_scale = 1.0;
        let device = GraphicsDevice::new()?;
        let surface = RenderSurface::new(&device, hwnd, 800, 600, dpi_scale)?;
        let font_cfg = noriba_config::FontConfig {
            family: settings.terminal.font.family.clone(),
            size: settings.terminal.font.size,
        };
        let theme_cfg =
            noriba_config::color_scheme::find_color_scheme(&settings.terminal.color_scheme)
                .map(|s| s.to_theme_config())
                .unwrap_or_default();
        let painter = GridPainter::new(&device, &font_cfg, &theme_cfg, dpi_scale)?;
        let shadows = crate::shadows::bake_all(&device)
            .map_err(|e| AppError::Render(noriba_render::RenderError::Hr(e.to_string())))?;
        let fonts = FontLoader::new(device.dwrite_factory())?;
        let palette = Palette::mint_and_sky_studio_light();

        let (state, _pid) = AppState::seeded();
        let sessions = HashMap::new();
        let cursor_style = settings.terminal.cursor.style.into();
        let cursor_blinking = settings.terminal.cursor.blinking;
        let defaults = TerminalDefaults {
            cursor_style,
            cursor_blinking,
            scrollback_lines: 1000,
        };

        Ok(Self {
            sessions,
            state,
            device,
            surface,
            painter,
            dpi_scale,
            blink_visible: true,
            composition: None,
            wheel_accumulator: 0,
            cached_scroll_lines: 3,
            animations: AnimationState::new(),
            shadows,
            palette,
            fonts,
            last_tree: None,
            hits: HitTestMap::new(),
            hwnd_raw: hwnd.0 as isize,
            terminal_defaults: defaults,
            cursor_style,
            cursor_blinking,
            save: None,
            settings_save: None,
            settings,
            cached_system_fonts: None,
            bell_flash: None,
        })
    }

    /// Entry point for both `WM_KEYDOWN` (`vk` set, `ch: None`) and
    /// `WM_CHAR` (`vk: 0`, `ch` the decoded scalar) when a modal is on
    /// top of `AppState::modal_stack` — the modal gates all foreground
    /// input, so the Runner calls this *before* falling back to
    /// `vk_to_key_event` / `char_to_key_event` / `handle_key`. Returns
    /// `false` (and does nothing) when no modal is open, so the Runner
    /// knows to run its normal terminal-routing path instead.
    pub fn dispatch_key_maybe_modal(&mut self, vk: u32, mods: KeyMods, ch: Option<char>) -> bool {
        let Some(top_modal) = self.state.modal_stack.last_mut() else {
            return false;
        };
        let action = handle_modal_key(top_modal, vk, mods, ch);
        self.route_key_to_modal(action);
        true
    }

    /// Apply a `ModalKeyAction` decided by `handle_modal_key` to the
    /// current top modal. `Cancel` / `Confirm` are stubs for now — Task
    /// 10's animation driver wires the real close semantics (including
    /// invoking `Modal`'s `on_complete`); here they just pop the stack.
    fn route_key_to_modal(&mut self, action: ModalKeyAction) {
        match action {
            ModalKeyAction::Cancel => {
                self.close_top_modal_cancel();
                return;
            }
            ModalKeyAction::Confirm => {
                self.confirm_top_modal();
                return;
            }
            ModalKeyAction::ShellPickerConfirm(shell) => {
                self.confirm_shell_picker(shell);
                return;
            }
            ModalKeyAction::TerminalSettingsConfirm(settings, wsl) => {
                self.confirm_terminal_settings(settings, wsl);
                return;
            }
            _ => {}
        }
        let font_metrics = BodyMdFontMetrics(&self.fonts);
        let Some(modal) = self.state.modal_stack.last_mut() else {
            return;
        };
        match action {
            ModalKeyAction::FocusPrev => modal.focus_prev(),
            ModalKeyAction::FocusNext => modal.focus_next(),
            ModalKeyAction::TextInsertChar(c) => {
                if let Some(tf) = modal.text_field_mut() {
                    tf.insert_char(c);
                    tf.ensure_caret_visible(&font_metrics);
                }
            }
            ModalKeyAction::TextDeleteBack => {
                if let Some(tf) = modal.text_field_mut() {
                    tf.delete_backward();
                    tf.ensure_caret_visible(&font_metrics);
                }
            }
            ModalKeyAction::TextDeleteFwd => {
                if let Some(tf) = modal.text_field_mut() {
                    tf.delete_forward();
                    tf.ensure_caret_visible(&font_metrics);
                }
            }
            ModalKeyAction::TextCursor(dir, mods) => {
                if let Some(tf) = modal.text_field_mut() {
                    tf.move_cursor(dir, mods);
                    tf.ensure_caret_visible(&font_metrics);
                }
            }
            ModalKeyAction::TextSelectAll => {
                if let Some(tf) = modal.text_field_mut() {
                    tf.select_all();
                    // select_all leaves cursor at end; keep it in view.
                    tf.ensure_caret_visible(&font_metrics);
                }
            }
            ModalKeyAction::TextCut => {
                if let Some(text) = modal.text_field_mut().and_then(|tf| tf.cut()) {
                    let _ = crate::clipboard::write_text(HWND(self.hwnd_raw as *mut _), &text);
                    if let Some(tf) = modal.text_field_mut() {
                        tf.ensure_caret_visible(&font_metrics);
                    }
                }
            }
            ModalKeyAction::TextCopy => {
                if let Some(text) = modal.text_field_mut().and_then(|tf| tf.copy()) {
                    let _ = crate::clipboard::write_text(HWND(self.hwnd_raw as *mut _), &text);
                }
            }
            ModalKeyAction::TextPaste => {
                if let Some(text) = crate::clipboard::read_text(HWND(self.hwnd_raw as *mut _))
                    && let Some(tf) = modal.text_field_mut()
                {
                    tf.paste(&text);
                    tf.ensure_caret_visible(&font_metrics);
                }
            }
            ModalKeyAction::Ignore => {}
            ModalKeyAction::Cancel
            | ModalKeyAction::Confirm
            | ModalKeyAction::ShellPickerConfirm(_)
            | ModalKeyAction::TerminalSettingsConfirm(_, _) => unreachable!("handled above"),
        }
        // Every arm above except `Ignore` (and the two handled earlier)
        // either moves the caret or edits the text, so the IME candidate
        // window must follow to the new position (B5).
        if !matches!(action, ModalKeyAction::Ignore) {
            self.refresh_ime_windows();
        }
    }

    /// Handle a `WM_CLOSE` request (Task 21). If a modal is already open,
    /// this `WM_CLOSE` (e.g. a repeated Alt+F4) is ignored until the user
    /// resolves it — checked first so it can't race past whatever the
    /// open modal is asking about, regardless of live terminal count.
    /// Otherwise: with no live terminals there is nothing to confirm, so
    /// flush the workspace synchronously and quit immediately; with any
    /// live terminal, push the `ExitApp` confirmation modal instead.
    pub fn on_close_request(&mut self) {
        // A modal is already open — ignore this WM_CLOSE (e.g. a
        // repeated Alt+F4) regardless of live terminal count, so it
        // can't bypass whatever the open modal is asking the user to
        // resolve.
        if !self.state.modal_stack.is_empty() {
            return;
        }
        let count = self.state.live_terminal_count();
        if count == 0 {
            if let Some(save) = &self.save {
                save.flush_sync();
            }
            if let Some(save) = self.settings_save.as_ref() {
                save.flush_sync();
            }
            unsafe {
                PostQuitMessage(0);
            }
            return;
        }
        self.push_modal(Modal::exit_app(count));
    }

    /// Push `modal` onto `AppState::modal_stack`: save the currently
    /// focused widget so it can be restored on close, focus the modal's
    /// own initial control, and make sure the anim-tick thread is awake
    /// to drive its `Opening` fade (spec §9.2). Later tasks (16-21) call
    /// this from the button handlers that open each modal form.
    /// Task 11 (v0.3.6): open the ShellPicker modal, preselecting
    /// `last_spawned_shell` so a `Ctrl+Shift+T` after a WSL spawn opens
    /// with WSL already focused. Called from `dispatch_shortcut`'s
    /// `OpenShellPicker` arm (Ctrl+Shift+T) and — later — from the
    /// ProjectHeaderBar's "+ new terminal (pick shell)" affordance once
    /// that surface is added; for v0.3.6 the ProjectHeaderBar keeps its
    /// per-shell pills as the direct-spawn path.
    pub fn push_shell_picker_modal(&mut self) {
        let last = self.state.last_spawned_shell;
        self.push_modal(Modal::shell_picker(last));
    }

    /// Task 5 (v0.4.0): open the Terminal Settings modal, initializing
    /// system fonts from DirectWrite (cached across opens) and pushing
    /// the modal onto `modal_stack`. No-ops if a modal is already open.
    pub fn open_terminal_settings_modal(&mut self) {
        if !self.state.modal_stack.is_empty() {
            return;
        }
        if self.cached_system_fonts.is_none() {
            let fonts = match noriba_render::enumerate_system_font_families(&self.device) {
                Ok(fonts) => fonts,
                Err(err) => {
                    tracing::warn!(
                        ?err,
                        "failed to enumerate system fonts; falling back to defaults"
                    );
                    vec!["Cascadia Mono".into(), "Consolas".into()]
                }
            };
            self.cached_system_fonts = Some(Arc::new(fonts));
        }
        let modal = Modal::terminal_settings(
            &self.settings.terminal,
            self.settings.drag_drop.wsl_translate_paths,
            Arc::clone(self.cached_system_fonts.as_ref().unwrap()),
        );
        self.push_modal(modal);
    }

    /// Task 11 (v0.3.6): commit the shell choice — close the modal and
    /// spawn the terminal. `spawn_terminal` (Task 10) records
    /// `last_spawned_shell` and marks the workspace dirty. Not
    /// unit-tested at App level (same convention as `commit_cycle_mru`);
    /// Task 19's integration test verifies the end-to-end flow.
    pub fn confirm_shell_picker(&mut self, shell: NewTerminalShell) {
        // Defer the spawn into the modal's on_complete closure so:
        //   1. Auto-repeat re-entry (held 1/2/3 or Enter) just overwrites
        //      the pending closure — no duplicate spawn, no stalled
        //      animation (see `close_top_modal_confirm_with`).
        //   2. `spawn_terminal` runs AFTER the modal is popped, so the
        //      next Ctrl+Shift+T (or any code inspecting `modal_stack`
        //      after the spawn) sees an empty stack.
        // Matches NewProject/RenameProject's ModalPrimary →
        // `commit_primary_action` convention exactly.
        self.close_top_modal_confirm_with(move |app| {
            let _ = app.spawn_terminal(shell);
        });
    }

    /// Commit Terminal Settings: update settings, live appearance, cursor,
    /// persistence to settings.toml, and close the modal dialog with animation.
    pub fn confirm_terminal_settings(&mut self, new_settings: TerminalSettings, wsl_paths: bool) {
        self.settings.terminal = new_settings.clone();
        self.settings.drag_drop.wsl_translate_paths = wsl_paths;
        self.cursor_style = new_settings.cursor.style.into();
        self.cursor_blinking = new_settings.cursor.blinking;
        self.terminal_defaults.cursor_style = self.cursor_style;
        self.terminal_defaults.cursor_blinking = self.cursor_blinking;
        // Propagate the new cursor state into every already-open session;
        // TerminalDefaults only feeds new terminals, so without this each
        // existing tab keeps its cursor shape/blink baked in at spawn time
        // (bug reported during v0.4.0 manual QA).
        for session in self.sessions.values_mut() {
            session.set_cursor_style(self.cursor_style);
            session.set_cursor_blinking(self.cursor_blinking);
        }

        let theme = noriba_config::color_scheme::find_color_scheme(&new_settings.color_scheme)
            .map(|s| s.to_theme_config())
            .unwrap_or_default();
        let font_cfg = FontConfig {
            family: new_settings.font.family,
            size: new_settings.font.size,
        };
        if let Err(err) = self
            .painter
            .update_appearance(&self.device, &font_cfg, &theme)
        {
            tracing::error!(?err, "failed to update terminal appearance");
        }

        self.mark_settings_dirty();
        self.close_top_modal_cancel();
        self.invalidate();
    }

    pub fn push_modal(&mut self, modal: Modal) {
        self.state
            .focus_before_modal
            .push(self.state.focused_widget);
        let initial_focus = modal.initial_focus();
        self.state.modal_stack.push(modal);
        self.set_focused_widget(initial_focus);
        // Rename modals arrive with `cursor_pos` at the end of a
        // pre-filled name; scroll so the caret is visible from the
        // start (otherwise a 100-char name would open with the caret
        // painted outside the field).
        let font_metrics = BodyMdFontMetrics(&self.fonts);
        if let Some(top) = self.state.modal_stack.last_mut()
            && let Some(tf) = top.text_field_mut()
        {
            tf.ensure_caret_visible(&font_metrics);
        }
        self.invalidate();
        self.refresh_anim_tick_awake();
    }

    /// Dismiss the top modal as a cancellation (Escape, scrim click, the
    /// secondary/Cancel button) — starts the `Closing` fade with a no-op
    /// `on_complete`; `drive_modal_animation` finishes the pop once it's
    /// done.
    pub fn close_top_modal_cancel(&mut self) {
        self.close_top_modal_confirm_with(|_app| {});
    }

    /// Start the top modal's closing animation with `on_complete` to run
    /// once it finishes (`drive_modal_animation` pops the stack, restores
    /// focus, then invokes it). Used both for plain cancellation
    /// (`close_top_modal_cancel`'s no-op closure) and for confirmed
    /// actions that need to mutate `App` only after the modal is
    /// visually gone (Tasks 16-21).
    pub fn close_top_modal_confirm_with<F>(&mut self, on_complete: F)
    where
        F: FnOnce(&mut App) + Send + 'static,
    {
        let Some(modal) = self.state.modal_stack.last_mut() else {
            return;
        };
        modal.animation = ModalAnimation::Closing {
            started_at: Instant::now(),
            on_complete: Box::new(on_complete),
        };
        self.refresh_anim_tick_awake();
    }

    /// Confirm the top modal (Enter, or the primary/destructive button).
    /// Semantics differ by form: a name-entry form (`NewProject` /
    /// `RenameProject`) always fires its primary action on Enter, but
    /// only when validation passes; a confirm form (`DeleteProject` /
    /// `CloseTerminal` / `ExitApp`) fires whichever button
    /// `focused_ordinal` currently sits on — the destructive action at
    /// ordinal 1, otherwise a plain cancel.
    pub fn confirm_top_modal(&mut self) {
        let Some(modal) = self.state.modal_stack.last() else {
            return;
        };
        match &modal.form {
            ModalForm::NewProject { .. } | ModalForm::RenameProject { .. } => {
                if modal.primary_enabled(&self.state.projects) {
                    self.commit_primary_action();
                }
            }
            ModalForm::DeleteProject { .. }
            | ModalForm::CloseTerminal { .. }
            | ModalForm::ExitApp { .. } => {
                if modal.focused_ordinal == 1 {
                    self.commit_destructive_action();
                } else {
                    self.close_top_modal_cancel();
                }
            }
            // ShellPicker's confirm paths (Enter → ModalKeyAction::ShellPickerConfirm
            // handled in route_key_to_modal, click → WidgetAction::ShellPickerConfirm
            // handled in App::dispatch) bypass this generic confirm_top_modal entirely
            // (Tasks 9 & 11). This arm exists only for exhaustive-match satisfaction;
            // reaching it means a routing bug in one of those paths, so panic loudly
            // rather than silently no-op.
            ModalForm::ShellPicker { .. } => {
                unreachable!(
                    "ShellPicker confirms via ShellPickerConfirm (Tasks 9/11), not confirm_top_modal"
                );
            }
            ModalForm::TerminalSettings(state) => {
                let (settings, wsl) = state.to_settings();
                self.confirm_terminal_settings(settings, wsl);
            }
        }
    }

    /// Commit the top modal's name-entry primary action: `NewProject`
    /// creates and activates the project once the closing animation
    /// finishes; `RenameProject` renames it, or cancels if the trimmed
    /// name is unchanged. Re-validates (empty name / conflict) rather
    /// than trusting `confirm_top_modal`'s
    /// `primary_enabled` gate alone — defensive because this also runs
    /// as the mouse-click path for `WidgetAction::ModalPrimary`, not just
    /// the Enter key.
    fn commit_primary_action(&mut self) {
        let Some(modal) = self.state.modal_stack.last() else {
            return;
        };
        match &modal.form {
            ModalForm::NewProject { text_field } => {
                let name = text_field.text.trim().to_string();
                if name.is_empty() || self.state.project_name_conflict(&name, None) {
                    return;
                }
                self.close_top_modal_confirm_with(move |app| {
                    let pid = app.state.add_project(name);
                    app.state.set_active_project(pid);
                    app.mark_dirty();
                    app.invalidate();
                });
            }
            ModalForm::RenameProject { pid, text_field } => {
                let pid = *pid;
                let name = text_field.text.trim().to_string();
                if name.is_empty() || self.state.project_name_conflict(&name, Some(pid)) {
                    return;
                }
                let unchanged = self
                    .state
                    .projects
                    .iter()
                    .find(|p| p.id == pid)
                    .is_some_and(|p| p.name == name);
                if unchanged {
                    self.close_top_modal_cancel();
                    return;
                }
                self.close_top_modal_confirm_with(move |app| {
                    let _ = app.state.rename_project(pid, name);
                    app.mark_dirty();
                    app.invalidate();
                });
            }
            ModalForm::TerminalSettings(state) => {
                let (settings, wsl) = state.to_settings();
                self.confirm_terminal_settings(settings, wsl);
            }
            _ => {}
        }
    }

    /// Commit the top modal's destructive confirm action. `DeleteProject`
    /// cascades through `AppState::delete_project_cascade` and drops each
    /// child terminal's `Session` (killing its PTY) once the closing
    /// animation finishes; `CloseTerminal` reuses `App::close_terminal`
    /// (the same single point of truth as the PreviewCard ✕ button);
    /// `ExitApp` flushes the workspace synchronously, drops every
    /// session (killing its PTY), and posts `WM_QUIT`.
    fn commit_destructive_action(&mut self) {
        let Some(modal) = self.state.modal_stack.last() else {
            return;
        };
        match &modal.form {
            ModalForm::DeleteProject { pid, .. } => {
                let pid = *pid;
                self.close_top_modal_confirm_with(move |app| {
                    let prev_active = app.state.active_terminal;
                    let terminal_ids = app.state.delete_project_cascade(pid);
                    for tid in terminal_ids {
                        app.sessions.remove(&tid);
                    }
                    app.start_gradient_transition(prev_active, app.state.active_terminal);
                    app.mark_dirty();
                    app.invalidate();
                });
            }
            ModalForm::CloseTerminal { tid, .. } => {
                let tid = *tid;
                self.close_top_modal_confirm_with(move |app| {
                    app.close_terminal(tid);
                });
            }
            ModalForm::ExitApp { .. } => {
                self.close_top_modal_confirm_with(|app| {
                    if let Some(save) = &app.save {
                        save.flush_sync();
                    }
                    if let Some(save) = app.settings_save.as_ref() {
                        save.flush_sync();
                    }
                    let tids: Vec<_> = app.sessions.keys().copied().collect();
                    for tid in tids {
                        app.sessions.remove(&tid);
                    }
                    unsafe {
                        PostQuitMessage(0);
                    }
                });
            }
            _ => {}
        }
    }

    /// Advance the top modal's open/close animation. Called at the top
    /// of every `App::render`, before the widget tree (and therefore the
    /// alpha/scale it reads from `Modal::animation`) is built:
    /// `Opening` flips to `Idle` once its 140ms have elapsed;
    /// `Closing` — once its 100ms have elapsed — pops the modal,
    /// restores the focus `push_modal` saved, and finally runs the
    /// closing `on_complete` (Tasks 16-21 mutate `App` there, e.g.
    /// deleting the project the confirm modal was about).
    ///
    /// Only requests a repaint (`invalidate`) when it was called with an
    /// animation still in flight — an `Idle` modal just sitting on
    /// screen must not keep re-invalidating every frame, which would
    /// spin the message loop even while nothing changes. Repaint cadence
    /// during an actual `Opening`/`Closing` run comes from the anim-tick
    /// thread (`refresh_anim_tick_awake` keeps it awake for exactly that
    /// window).
    pub fn drive_modal_animation(&mut self) {
        let Some(top) = self.state.modal_stack.last_mut() else {
            return;
        };
        let was_animating = !matches!(top.animation, ModalAnimation::Idle);
        match &mut top.animation {
            ModalAnimation::Opening { .. } => {
                if top.animation.is_done() {
                    top.animation = ModalAnimation::Idle;
                }
            }
            ModalAnimation::Idle => {}
            ModalAnimation::Closing { .. } => {
                if top.animation.is_done() {
                    let closed = self
                        .state
                        .modal_stack
                        .pop()
                        .expect("checked non-empty above");
                    let restored_focus = self
                        .state
                        .focus_before_modal
                        .pop()
                        .unwrap_or(WidgetId::MainTerminal);
                    self.set_focused_widget(restored_focus);
                    if let ModalAnimation::Closing { on_complete, .. } = closed.animation {
                        on_complete(self);
                    }
                }
            }
        }
        if was_animating {
            self.invalidate();
        }
    }

    /// Whether the top-of-stack modal has an `Opening`/`Closing`
    /// animation in flight. `false` when idle or when there is no modal
    /// at all. `Runner::on_anim_tick` (`main.rs`) reads this alongside
    /// `AnimationState::is_active` to decide whether the anim-tick
    /// thread should keep posting `WM_NORIBA_ANIM_TICK`.
    pub fn is_modal_animating(&self) -> bool {
        self.state
            .modal_stack
            .last()
            .map(|m| !matches!(m.animation, ModalAnimation::Idle))
            .unwrap_or(false)
    }

    /// Recompute whether the anim-tick thread should stay awake: any
    /// hover/gradient fade (`AnimationState::is_active`) or modal
    /// open/close animation (`is_modal_animating`) keeps it running.
    /// Every site that can start or stop one of those animations calls
    /// this so the awake bit never goes stale — in particular, without
    /// this a modal `Opening` fade that started between two unrelated
    /// hover events could get put back to sleep by
    /// `on_hover_change`/`start_gradient_transition`'s own (hover-only)
    /// recompute.
    fn refresh_anim_tick_awake(&self) {
        set_anim_tick_awake(
            self.animations.is_active() || self.is_modal_animating() || self.bell_flash.is_some(),
        );
    }

    /// Change which widget has input focus, dropping any in-flight IME
    /// composition tied to the widget losing it — a modal opening or
    /// closing must not leave a stale preedit overlay targeting a widget
    /// that no longer has focus. When the widget losing focus was an
    /// actual IME target (`ModalTextField` or `MainTerminal`), also tell
    /// IMM32 itself to cancel — otherwise the IME can carry a live
    /// composition across the focus change and resurrect it against
    /// whatever now has focus.
    fn set_focused_widget(&mut self, wid: WidgetId) {
        let old = self.state.focused_widget;
        if old == wid {
            return;
        }
        if matches!(old, WidgetId::ModalTextField | WidgetId::MainTerminal) {
            if old == WidgetId::ModalTextField
                && let Some(modal) = self.state.modal_stack.last_mut()
                && let Some(tf) = modal.text_field_mut()
            {
                tf.on_composition_cancel();
            }
            self.cancel_imm32_composition();
        }
        self.composition = None;
        self.state.focused_widget = wid;
    }

    /// Cancel any in-flight IMM32 composition at the OS level
    /// (`NI_COMPOSITIONSTR` / `CPS_CANCEL`). Shared by `set_focused_widget`
    /// (focus leaving an IME target) and the `on_widget_ime_*` fallthrough
    /// arms (a composition event arrives while a modal is open but not
    /// focused on its `TextField`) — both cases must stop the IME from
    /// carrying a live composition into a context that isn't expecting
    /// one.
    fn cancel_imm32_composition(&self) {
        unsafe {
            let hwnd = HWND(self.hwnd_raw as *mut _);
            let himc = ImmGetContext(hwnd);
            if !himc.is_invalid() {
                let _ = ImmNotifyIME(himc, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
                let _ = ImmReleaseContext(hwnd, himc);
            }
        }
    }

    /// Mark the client area dirty so Windows schedules a repaint.
    /// Mirrors `Runner::invalidate` in `main.rs`; kept as a private
    /// helper here too so modal lifecycle methods (`push_modal`,
    /// `drive_modal_animation`) can request one without routing back
    /// through the Runner.
    fn invalidate(&self) {
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(
                Some(HWND(self.hwnd_raw as *mut _)),
                None,
                false,
            );
        }
    }

    pub fn handle_key(&mut self, ev: KeyEvent) -> bool {
        let Some(tid) = self.state.active_terminal else {
            return false;
        };
        let is_alive = self
            .state
            .find_terminal(tid)
            .is_some_and(|t| t.status == TerminalStatus::Alive);
        if !is_alive {
            return false;
        }
        let Some(session) = self.sessions.get_mut(&tid) else {
            return false;
        };
        let app_mode = session.terminal().cursor_key_app_mode();
        let bytes = encode(&ev, app_mode);
        if !bytes.is_empty() {
            // Any keypress that will be sent to the shell also snaps the
            // viewport back to the live tail: browsing history must never
            // eat what the user is trying to type.
            session.scroll_to_live();
            let _ = session.send(&bytes);
            true
        } else {
            false
        }
    }

    pub fn handle_char(&mut self, ch: char) -> bool {
        if let Some(ev) = crate::input::char_to_key_event(ch, 0) {
            self.handle_key(ev)
        } else {
            false
        }
    }

    /// Shift the viewport `rows` rows in the scrollback direction (positive)
    /// or back toward live (negative). Called from the mouse-wheel path in
    /// `Runner::on_wheel`.
    pub fn scroll_by(&mut self, rows: i32) {
        if let Some(session) = self.active_session_mut() {
            session.scroll_by(rows);
        }
    }

    /// Update the cached "lines per wheel notch" — called by the
    /// Runner at startup and whenever `WM_SETTINGCHANGE` reports the
    /// mouse setting has changed. The `App` itself is OS-agnostic; the
    /// actual `SPI_GETWHEELSCROLLLINES` read lives in `window.rs`.
    /// Clamps to `>= 1` so a bogus 0 never disables scrolling silently.
    pub fn set_scroll_lines(&mut self, lines: u32) {
        self.cached_scroll_lines = lines.max(1);
    }

    /// Scroll one visible screen upward into history. Bound to
    /// Shift+PageUp in the GUI.
    pub fn scroll_page_up(&mut self) {
        if let Some(session) = self.active_session_mut() {
            let rows = session.rows() as i32;
            session.scroll_by(rows);
        }
    }

    /// Scroll one visible screen back toward live. Bound to Shift+PageDown
    /// in the GUI.
    pub fn scroll_page_down(&mut self) {
        if let Some(session) = self.active_session_mut() {
            let rows = session.rows() as i32;
            session.scroll_by(-rows);
        }
    }

    /// Snap directly back to the live tail, ignoring any current offset.
    #[allow(dead_code)] // reserved for a future explicit "jump to end" shortcut
    pub fn scroll_to_live(&mut self) {
        if let Some(session) = self.active_session_mut() {
            session.scroll_to_live();
        }
    }

    /// Whether the viewport is currently showing history. `App::render`
    /// consults this to hide the cursor while scrolled — matching Windows
    /// Terminal / iTerm behaviour.
    #[allow(dead_code)] // App::render currently reaches through session directly; kept for future callers
    pub fn is_scrolled(&self) -> bool {
        self.active_session()
            .map(|s| s.is_scrolled())
            .unwrap_or(false)
    }

    /// Paste clipboard-style text into the running shell. Windows clipboards
    /// hold CRLF; shells expect LF (a lone CR echoes as `^M`). If the shell
    /// has enabled xterm bracketed-paste mode we wrap the payload with the
    /// `ESC[200~` / `ESC[201~` markers so the line editor treats it as one
    /// atomic paste rather than a series of typed characters - critical for
    /// bash+readline / PSReadLine, and safe to skip when the shell has not
    /// opted in (bare markers would otherwise be echoed literally).
    pub fn paste(&mut self, text: &str) {
        let normalised = normalise_paste_newlines(text);
        if normalised.is_empty() {
            return;
        }
        tracing::info!(
            raw_len = text.len(),
            normalised_len = normalised.len(),
            "paste"
        );
        self.send_as_paste(&normalised);
    }

    /// Send `text` as if the user had pasted it: wraps with
    /// `ESC[200~` / `ESC[201~` when the shell has opted into xterm
    /// bracketed-paste mode, otherwise sends raw. Empty text is a
    /// no-op. Shared between `paste()` (clipboard) and
    /// `on_drop_files()` (v0.3.5 external drop).
    fn send_as_paste(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let Some(tid) = self.state.active_terminal else {
            return;
        };
        let is_alive = self
            .state
            .find_terminal(tid)
            .is_some_and(|t| t.status == TerminalStatus::Alive);
        if !is_alive {
            return;
        }
        let Some(session) = self.sessions.get_mut(&tid) else {
            return;
        };
        // Drain any pending shell output so `bracketed_paste_active`
        // reflects the latest `ESC[?2004h/l` the shell sent. Without
        // this, sending shortly after the prompt appears would still
        // see the default `false` and send raw text.
        session.pump();
        let bracketed = session.bracketed_paste_active();
        tracing::info!(
            bracketed_paste_active = bracketed,
            payload_len = text.len(),
            "send_as_paste"
        );
        if bracketed {
            let mut buf = Vec::with_capacity(text.len() + 12);
            buf.extend_from_slice(b"\x1b[200~");
            buf.extend_from_slice(text.as_bytes());
            buf.extend_from_slice(b"\x1b[201~");
            let _ = session.send(&buf);
        } else {
            let _ = session.send(text.as_bytes());
        }
    }

    /// Handle a file drop from the OS. `paths` is what the user
    /// dragged (1+), `(x, y)` is the drop location in **client-area
    /// pixels**. Silently ignored unless all three gates pass:
    ///   1. no modal is open
    ///   2. an active terminal exists in the active project
    ///   3. the drop landed inside `MainTerminalContainer.body_rect`
    ///
    /// When accepted, the paths are formatted (optional WSL
    /// translation, whitespace-quoting, space-joined) and injected
    /// through `send_as_paste` — the same bracketed-paste path
    /// `paste()` uses.
    pub fn on_drop_files(&mut self, paths: Vec<PathBuf>, x: i32, y: i32) {
        let scale = self.present_scale();
        let drop_dip = (x as f32 / scale, y as f32 / scale);
        let modal_open = !self.state.modal_stack.is_empty();
        // Clone the shell out so we don't hold an immutable borrow of
        // `self` across the mutable `send_as_paste` call below.
        let shell_owned = self.active_terminal_shell().cloned();
        let body_rect = self.main_terminal_body_rect_dip();

        let decision = crate::drop::decide_drop_action(
            modal_open,
            shell_owned.as_ref(),
            body_rect,
            drop_dip,
            &self.settings.drag_drop,
        );

        let translate_wsl = match decision {
            crate::drop::DropDecision::Ignore(reason) => {
                tracing::debug!(reason, files = paths.len(), "drop ignored");
                return;
            }
            crate::drop::DropDecision::Send { translate_wsl } => translate_wsl,
        };

        let payload = crate::drop::format_drop_payload(&paths, translate_wsl);
        if payload.is_empty() {
            return;
        }
        tracing::info!(
            files = paths.len(),
            translate_wsl,
            payload_len = payload.len(),
            "drop accepted -> sending to active session"
        );
        self.send_as_paste(&payload);
    }

    /// Flip the blink phase. Called from the blink-timer tick; the resulting
    /// visibility is applied on the next `render`.
    pub fn toggle_blink(&mut self) {
        self.blink_visible = !self.blink_visible;
    }

    /// Viewport rect for the widget-tree layout, in DIPs. The client
    /// area (`self.surface.size()`) is physical pixels; dividing by
    /// `present_scale()` (= DPI, the same factor `pixel_to_cell_math`
    /// uses) undoes the DPI scaling D2D's device context applies.
    ///
    /// Inset by `WINDOW_PADDING_DIP` on every side so the widget tree
    /// does not sit flush with the window's client-area edge — the
    /// leftover strip is filled by `App::render`'s `Clear` with the
    /// canvas background, giving the whole app a soft margin.
    /// Downstream (layout engine → widget tree → hit map → pixel_to_cell)
    /// treats this rect as authoritative, so the inset propagates
    /// consistently without touching any other call site.
    fn viewport_rect_dip(&self) -> Rect {
        let (w, h) = self.surface.size();
        let scale = self.present_scale();
        let pad = WINDOW_PADDING_DIP;
        let inner_w = ((w as f32 / scale) - pad * 2.0).max(0.0);
        let inner_h = ((h as f32 / scale) - pad * 2.0).max(0.0);
        Rect::new(pad, pad, inner_w, inner_h)
    }

    /// Resize every live session belonging to the active project to
    /// `MainTerminalContainer`'s body-rect cell dimensions — not to each
    /// session's own `PreviewCard` rect, which is a scaled-down miniature
    /// rather than a second independent grid size. Every session renders
    /// at "main terminal grid size" so a `PreviewCard`'s `ScaledTerminalRenderer`
    /// always downscales from a consistent, correctly-proportioned source;
    /// letting background sessions drift to whatever `(cols, rows)` they
    /// were last active at would otherwise skew their preview aspect and
    /// overflow the card body (bounded by `ScaledTerminalRenderer`'s own
    /// clip, but still visibly wrong). `Session::resize` itself no-ops
    /// when `(cols, rows)` is unchanged, so no extra delta bookkeeping is
    /// needed to debounce sub-cell layout churn (e.g. during a splitter
    /// drag).
    fn resize_all_project_sessions_to_layout(&mut self, tree: &WidgetTree) {
        let (cw, ch) = self.painter.cell_size();
        let Some((cols, rows)) = tree.nodes.iter().find_map(|node| match node {
            WidgetNode::MainTerminalContainer { rect, .. } => {
                let area = MainTerminalContainer::new(*rect, "").grid_area_rect();
                let cols = (area.width / cw).floor().max(1.0) as u16;
                let rows = (area.height / ch).floor().max(1.0) as u16;
                Some((cols, rows))
            }
            _ => None,
        }) else {
            return;
        };

        let Some(pid) = self.state.active_project else {
            return;
        };
        let Some(project) = self.state.projects.iter().find(|p| p.id == pid) else {
            return;
        };
        for terminal in &project.terminals {
            if let Some(session) = self.sessions.get_mut(&terminal.id)
                && let Err(err) = session.resize(cols, rows)
            {
                tracing::warn!(?err, tid = ?terminal.id, "failed to resize session to its layout rect");
            }
        }
    }

    /// Copy each session's live OSC 0/2 title into its owning
    /// `TerminalSpec.name`. Runs once per frame, right after the pump loop,
    /// so the sidebar list, `PreviewCard` label, and
    /// `MainTerminalContainer` name pill — which all read `TerminalSpec.name`
    /// rather than reaching into `sessions` themselves — reflect a shell's
    /// `title myshell` (or WSL `printf '\e]0;...\a'`) within one frame.
    /// Snapshots `(TerminalId, title)` pairs first because `sessions` and
    /// `state.projects` need to be borrowed independently: the lookup walks
    /// `&self.sessions` while the write walks `&mut self.state.projects`.
    fn sync_terminal_names(&mut self) {
        // Collect newly-emitted titles from sessions. Using `take_title_update`
        // ensures that title changes are event-driven: emitting the same title
        // after a cwd change (e.g. user running `$Host.UI.RawUI.WindowTitle = "foo"`
        // again) successfully updates `spec.name`, while idle frames do not
        // clobber cwd-derived names. Path-like executable titles (e.g. `pwsh.exe`)
        // are suppressed via `is_pathlike_title`.
        let updates: Vec<(TerminalId, String)> = self
            .sessions
            .iter_mut()
            .filter_map(|(tid, session)| {
                let title = session.take_title_update()?;
                if title.is_empty() || crate::cwd_sync::is_pathlike_title(&title) {
                    return None;
                }
                if crate::cwd_sync::is_fixed_prompt_title(&title)
                    && session.last_synced_title() == Some(&title)
                {
                    return None;
                }
                Some((*tid, title))
            })
            .collect();

        let mut changed = false;
        for (tid, title) in &updates {
            if let Some(session) = self.sessions.get_mut(tid) {
                session.set_last_synced_title(Some(title.clone()));
            }
            for project in &mut self.state.projects {
                if let Some(spec) = project.terminals.iter_mut().find(|s| s.id == *tid) {
                    if spec.name != *title {
                        spec.name = title.clone();
                        changed = true;
                    }
                    break;
                }
            }
        }
        if changed {
            self.mark_dirty();
        }
    }

    /// Mirror `Session::observed_cwd` into `TerminalSpec.cwd` once per
    /// frame. Same shape as `sync_terminal_names` but for OSC 7 payloads.
    /// A cwd update marks the workspace dirty so P4's debounced save
    /// picks it up. WSL emits OSC 7 twice per prompt (bracketed-paste
    /// redraw side effect — see spike §6), so the `spec.cwd != new_cwd`
    /// guard short-circuits the redundant write.
    ///
    /// The actual comparison/update logic lives in
    /// `crate::cwd_sync::sync_terminal_cwds` so it can be exercised
    /// from an integration test without constructing a full `App`.
    fn sync_terminal_cwds(&mut self) {
        if crate::cwd_sync::sync_terminal_cwds(&self.sessions, &mut self.state.projects) {
            self.mark_dirty();
        }
    }

    /// Window handle wrapper for notification and window state APIs.
    pub fn window(&self) -> Window {
        Window::from_raw(self.hwnd_raw)
    }

    /// Play the system default beep sound asynchronously.
    pub fn play_bell_sound(&self) {
        self.window().play_bell_sound();
    }

    /// Flash the window taskbar entry until the window becomes active.
    pub fn flash_taskbar(&self) {
        self.window().flash_taskbar();
    }

    /// Whether this window is currently active (in foreground and not minimized).
    pub fn is_window_active(&self) -> bool {
        self.window().is_window_active()
    }

    /// Drain bell events from all sessions and dispatch feedback according to the 2x2 matrix.
    pub fn sync_bell_events(&mut self) {
        let bell_style = self.settings.terminal.bell;
        if bell_style == BellStyle::Off {
            for session in self.sessions.values_mut() {
                let _ = session.take_bell_events();
            }
            return;
        }

        let mut session_bells = Vec::with_capacity(self.sessions.len());
        for (tid, session) in &mut self.sessions {
            let bells = session.take_bell_events();
            if bells > 0 {
                tracing::info!(tid = ?tid, count = bells, "BEL received");
                session_bells.push((*tid, bells));
            }
        }

        let actions = evaluate_bell_dispatch(
            bell_style,
            self.window().is_window_active(),
            self.state.active_terminal,
            &session_bells,
        );

        let mut invalidated = false;
        for tid in actions.unread_terminals {
            if self.state.unread_bells.insert(tid) {
                invalidated = true;
            }
        }

        if actions.play_sound {
            self.window().play_bell_sound();
        }

        if actions.flash_screen {
            self.bell_flash = Some(BellFlashAnim {
                start_time: Instant::now(),
                duration_ms: 120,
            });
            self.refresh_anim_tick_awake();
            invalidated = true;
        }

        if actions.flash_taskbar {
            self.window().flash_taskbar();
        }

        if invalidated {
            self.invalidate();
        }
    }

    pub fn render(&mut self) -> Result<(), AppError> {
        // Advance the top modal's open/close animation before anything
        // else reads `AppState::modal_stack` this frame — `build_widget_tree`
        // (below) shapes `WidgetNode::Modal`'s alpha/scale from
        // `Modal::animation`, so a transition decided here must land
        // before that read, not after.
        self.drive_modal_animation();

        // Always pump PTY bytes into every session's Terminal state —
        // never let the OS buffer fill just because we're waiting for an
        // ESU on the active one. State stays fresh even during a skip.
        for session in self.sessions.values_mut() {
            session.pump();
        }

        // Reap any session whose shell has exited since the last frame (v0.4.2).
        self.reap_exited_sessions();

        // Mirror each session's live OSC 0/2 title into its `TerminalSpec.name`
        // so the sidebar / PreviewCard / MainTerminalContainer widgets — which
        // only ever read `TerminalSpec.name` — pick it up without their own
        // Session lookups.
        // Sync order matters: sync_terminal_cwds runs AFTER sync_terminal_names so a
        // same-frame cwd change wins over an unchanged title (Last-Change-Wins by call
        // order; see spec §4.1). Reversing this order would let fixed prompt titles
        // clobber cwd-derived names.
        self.sync_terminal_names();
        self.sync_terminal_cwds();
        self.sync_bell_events();

        let now = Instant::now();
        let sync_pending = self
            .state
            .active_terminal
            .and_then(|tid| self.sessions.get(&tid))
            .is_some_and(|session| should_skip_paint(session, now));
        if sync_pending {
            // Ask the caller to re-invalidate after a short delay so the
            // 150ms watchdog eventually forces a flush even if ESU never
            // arrives. The Runner arms the actual OS timer (see main.rs).
            return Err(AppError::SyncPending);
        }

        // Forward any host-response bytes the active terminal queued
        // while parsing that feed (DSR/CPR replies, etc.) back into the
        // PTY. Kept right after the pump so all events from *this* wake
        // are folded into a single response burst — one syscall per pump
        // rather than one per DSR.
        if let Some(tid) = self.state.active_terminal
            && let Some(session) = self.sessions.get_mut(&tid)
        {
            let response = session.drain_terminal_out();
            if !response.is_empty()
                && let Err(err) = session.send(&response)
            {
                tracing::warn!(?err, "failed to forward terminal response to pty");
            }
        }

        let viewport = self.viewport_rect_dip();
        let cell_metrics = self.painter.cell_size();
        let tree = build_widget_tree(&mut self.state, viewport, cell_metrics);
        self.resize_all_project_sessions_to_layout(&tree);

        let bell_flash_alpha = if let Some(anim) = self.bell_flash {
            let alpha = anim.alpha_at(now);
            if alpha.is_some() {
                self.refresh_anim_tick_awake();
                self.invalidate();
            } else {
                self.bell_flash = None;
                self.refresh_anim_tick_awake();
            }
            alpha
        } else {
            None
        };

        let frame = self.surface.begin_frame(&self.device);
        let ctx = frame.context();
        // Clearing the whole surface is the frame's job, not any single
        // widget's. No explicit transform is set here — the D2D context
        // sits at identity (`ScaledTerminalRenderer` is the only widget
        // that touches `SetTransform` and always resets itself), and
        // `frame.reset_transform` below reasserts identity in case a
        // future widget forgets.
        unsafe { ctx.Clear(Some(&palette_to_d2d_color(self.palette.canvas_bg, 1.0))) };

        // A modal gates all foreground input while it's open, so the
        // terminal caret reads as inactive too — force the "off" blink
        // phase rather than let a stale phase happen to show it lit.
        let blink_visible = if self.state.modal_stack.is_empty() {
            self.blink_visible
        } else {
            false
        };
        let composition = self.composition.as_ref();
        let mut grid_ctx = GridDrawContext {
            painter: &mut self.painter,
            sessions: &self.sessions,
            blink_visible,
            composition,
        };

        let mut hits = HitTestMap::new();
        walk_and_draw(
            &tree,
            ctx,
            &self.palette,
            &self.fonts,
            &self.shadows,
            &self.animations,
            Some(&mut grid_ctx),
            &mut hits,
            !self.state.modal_stack.is_empty(),
            bell_flash_alpha,
        )?;

        frame.reset_transform();
        frame.present()?;
        self.last_tree = Some(tree);
        self.hits = hits;
        Ok(())
    }

    /// Which widget, if any, covers client-area point `(x, y)`.
    ///
    /// The widget tree's rects (and therefore the hit-test map built from
    /// them) are in DIPs, so callers must convert Win32's physical client
    /// pixels via `present_scale()` before querying (see
    /// `Runner::physical_to_dip` in `main.rs`). Queries the hit-test map
    /// built during the most recent successful `render`; `None` before
    /// the first frame or when the point misses every widget.
    pub fn hit_test_at(&self, x: f32, y: f32) -> Option<WidgetId> {
        self.hits.query(x, y)
    }

    /// The main terminal's body rect (below its header) in DIPs, from
    /// the most recent successful `render`. `None` before the first
    /// frame or when the current layout has no `MainTerminalContainer`
    /// node (e.g. the active project has no terminals — spec §4.1's
    /// `Empty` state). Used by `Runner::on_mouse_down` to translate a
    /// `WidgetId::MainTerminal` hit into body-local coordinates for
    /// `WidgetAction::MainTerminalBody`.
    pub fn main_terminal_body_rect(&self) -> Option<Rect> {
        let tree = self.last_tree.as_ref()?;
        tree.nodes.iter().find_map(|node| match node {
            WidgetNode::MainTerminalContainer { rect, .. } => {
                Some(MainTerminalContainer::new(*rect, "").body_rect())
            }
            _ => None,
        })
    }

    /// Alias of `main_terminal_body_rect` for the v0.3.5 file-drop path
    /// (see `crate::drop`), which rejects a drop that lands outside the
    /// terminal body. Kept as a distinct, private accessor so the drop
    /// gate's call site reads self-documenting without implying it
    /// shares `main_terminal_body_rect`'s public click-routing contract.
    fn main_terminal_body_rect_dip(&self) -> Option<Rect> {
        self.main_terminal_body_rect()
    }

    /// `body_rect` shrunk by `MainTerminalContainer::BODY_PADDING_PX`
    /// on every side — the safe zone the terminal grid actually paints
    /// into. Distinct from `main_terminal_body_rect` because that one
    /// is still what `WidgetAction::MainTerminalBody` uses for its
    /// body-local coordinate translation (a click in the padding strip
    /// should still route into the terminal, just clamped to the
    /// nearest cell by `pixel_to_cell`).
    fn main_terminal_grid_area_rect(&self) -> Option<Rect> {
        let tree = self.last_tree.as_ref()?;
        tree.nodes.iter().find_map(|node| match node {
            WidgetNode::MainTerminalContainer { rect, .. } => {
                Some(MainTerminalContainer::new(*rect, "").grid_area_rect())
            }
            _ => None,
        })
    }

    /// The active session's grid origin (in DIPs) inside the main
    /// terminal container: `main_terminal_body_rect` shifted so the
    /// `(cols × cell_w, lines × cell_h)` painted extent is centred on
    /// the body. Keeps click math and cursor placement aligned with
    /// what the user actually sees — `paint_active_grid` paints at
    /// this same origin, so a click hit-test that resolved to
    /// `WidgetId::MainTerminal` lands on the cell under the cursor
    /// even in the centred layout, not on the top-left-aligned one
    /// the old floor-remainder-goes-to-bottom-right code assumed.
    /// `None` before the first frame or without an active session.
    fn main_terminal_grid_origin_dip(&self) -> Option<(f32, f32)> {
        let area = self.main_terminal_grid_area_rect()?;
        let session = self.active_session()?;
        let (cw, ch) = self.painter.cell_size();
        let grid_w = session.cols() as f32 * cw;
        let grid_h = session.rows() as f32 * ch;
        let hpad = ((area.width - grid_w) / 2.0).max(0.0);
        let vpad = ((area.height - grid_h) / 2.0).max(0.0);
        Some((area.x + hpad, area.y + vpad))
    }

    /// Spawn a new terminal running `shell`: build its `ShellChoice` +
    /// `PtySpec`, launch the ConPTY, register a `Session`, attach its
    /// `TerminalSpec` to the active project, and make it the active
    /// terminal (spec §5.5) — mirrors what `App::new` does for the
    /// startup terminal, just triggered from a `[+ PS7]`-style sidebar
    /// button instead of process start. Falls back to an 80x24 grid when
    /// there is no active session to inherit dimensions from (e.g. every
    /// terminal has been closed).
    pub fn spawn_terminal(&mut self, shell: NewTerminalShell) -> Result<TerminalId, AppError> {
        let shell_choice = ShellChoice::from_new_shell(shell);
        let (cols, rows) = self
            .active_session()
            .map(|s| (s.cols(), s.rows()))
            .unwrap_or((80, 24));

        // Task 5: reuses the free-function wake-closure + spawn helper that
        // `restore_from_workspace` / `first_run` also call, instead of
        // duplicating it here.
        let (pty_spec, init) = shell_choice.to_pty_spec(cols, rows, None);
        let spec = TerminalSpec::plant(shell_choice, pty_spec.cwd.clone());
        let tid = spec.id;
        debug_assert!(
            !self.sessions.contains_key(&tid),
            "fresh TerminalId collided with an existing session"
        );

        let session = spawn_session(
            pty_spec,
            init,
            self.hwnd_raw,
            cols,
            rows,
            self.terminal_defaults,
        )?;

        let active_pid = self.state.active_project;
        if let Some(project) = self
            .state
            .projects
            .iter_mut()
            .find(|p| Some(p.id) == active_pid)
        {
            project.terminals.push(spec);
        }

        self.sessions.insert(tid, session);
        let prev_active = self.state.active_terminal;
        self.state.set_active_terminal(tid);
        self.start_gradient_transition(prev_active, self.state.active_terminal);
        self.mark_dirty();
        // Task 10: record the shell choice. Task 19's integration test verifies
        // this recording end-to-end. mark_dirty() already queued workspace
        // persistence; mark_settings_dirty() below persists it into
        // settings.toml too, so a fresh launch's Ctrl+Shift+T preselects the
        // same shell.
        self.state.last_spawned_shell = Some(shell);
        self.mark_settings_dirty();
        Ok(tid)
    }

    /// Reconnect terminal `tid` by spawning a new shell process and attaching
    /// it to the existing session (v0.4.2).
    pub fn reconnect_terminal(&mut self, tid: TerminalId) -> Result<(), AppError> {
        let Some(spec) = self.state.find_terminal(tid) else {
            return Ok(());
        };
        let (cols, rows) = self
            .sessions
            .get(&tid)
            .map(|s| (s.cols(), s.rows()))
            .unwrap_or((80, 24));
        let (pty_spec, init) = spec.shell.to_pty_spec(cols, rows, spec.cwd.as_deref());
        let hwnd_raw = self.hwnd_raw;
        let wake: WakeFn = std::sync::Arc::new(move || unsafe {
            let _ = PostMessageW(
                Some(HWND(hwnd_raw as *mut _)),
                WM_NORIBA_WAKE,
                WPARAM(0),
                LPARAM(0),
            );
        });
        let mut pty = WindowsPty::spawn_with_wake(pty_spec, Some(wake))?;
        if let ShellInit::SendBytes(bytes) = init
            && let Err(e) = pty.write(&bytes)
        {
            tracing::warn!(target: "noriba", "cwd hook install failed: {e:?}");
        }
        self.reconnect_terminal_with_pty(tid, Box::new(pty));
        Ok(())
    }

    /// Reconnect terminal `tid` with a provided PTY implementation,
    /// transitioning status back to `Alive` and focusing the terminal (v0.4.2).
    pub fn reconnect_terminal_with_pty(&mut self, tid: TerminalId, new_pty: Box<dyn Pty>) {
        if let Some(session) = self.sessions.get_mut(&tid) {
            session.reconnect(new_pty);
        }
        if let Some(spec) = self.state.find_terminal_mut(tid) {
            spec.status = TerminalStatus::Alive;
        }
        let prev_active = self.state.active_terminal;
        self.state.set_active_terminal(tid);
        self.start_gradient_transition(prev_active, self.state.active_terminal);
        self.mark_dirty();
    }

    /// Push a `Modal::close_terminal` confirmation for `tid` instead of
    /// tearing it down directly — `commit_destructive_action` calls
    /// `close_terminal` once the user confirms.
    fn request_close_terminal(&mut self, tid: TerminalId) {
        let name = self.close_terminal_display_name(tid);
        self.push_modal(Modal::close_terminal(tid, name));
    }

    /// Resolve the name shown in the CloseTerminal modal for `tid` via
    /// `TerminalSpec::display_name` (spec §5.4) so the prompt reads
    /// `Close "PowerShell 7"?` rather than the generic `Close "shell"?`
    /// we used to emit.
    fn close_terminal_display_name(&self, tid: TerminalId) -> String {
        self.state
            .projects
            .iter()
            .flat_map(|p| &p.terminals)
            .find(|t| t.id == tid)
            .map(|t| t.display_name())
            .unwrap_or_else(|| "shell".to_string())
    }

    /// Make `tid` the active terminal, updating AppState, starting the
    /// gradient transition for the active terminal bar, and marking dirty.
    pub fn set_active_terminal(&mut self, tid: TerminalId) {
        let prev_active = self.state.active_terminal;
        self.state.set_active_terminal(tid);
        self.start_gradient_transition(prev_active, self.state.active_terminal);
        self.mark_dirty();
    }

    /// Close terminal `tid`: drop its `Session` (which drops the PTY —
    /// killing the reader thread and, via ConPTY teardown, the shell
    /// process) and let `AppState::close_terminal` pick the next active
    /// terminal (right neighbour, then left, then `None`; spec §5.5).
    /// `AppState::close_terminal` already updates `active_terminal`
    /// itself, so there is nothing else to reconcile here.
    pub fn close_terminal(&mut self, tid: TerminalId) {
        let was_active = self.state.active_terminal == Some(tid);
        self.sessions.remove(&tid);
        self.state.close_terminal(tid);
        // Only the active terminal's bar needs a hand-off — closing a
        // background card (spec §5.5) never touches `active_terminal`,
        // so its (nonexistent) bar has nothing to fade.
        if was_active {
            self.start_gradient_transition(Some(tid), self.state.active_terminal);
        }
        self.mark_dirty();
    }

    /// Reap any session whose shell has exited since the last frame (v0.4.2).
    /// Clean exits (exit_status.success == true) immediately close the terminal.
    /// Abnormal exits transition the terminal to `TerminalStatus::Dead` and push
    /// a crash recovery toast notification.
    pub fn reap_exited_sessions(&mut self) {
        let exited: Vec<(TerminalId, Option<noriba_pty::ProcessExitStatus>)> = self
            .sessions
            .iter()
            .filter(|(_, session)| !session.is_alive())
            .map(|(tid, session)| (*tid, session.exit_status()))
            .collect();

        for (tid, exit_status) in exited {
            let is_clean = exit_status.as_ref().is_some_and(|st| st.success);
            if is_clean {
                self.close_terminal(tid);
            } else if let Some(spec) = self.state.find_terminal_mut(tid)
                && spec.status == TerminalStatus::Alive
            {
                let exit_code = exit_status.and_then(|st| st.code);
                spec.status = TerminalStatus::Dead { exit_code };
                let terminal_name = spec.display_name();
                self.state.push_toast(ToastItem {
                    terminal_id: tid,
                    terminal_name,
                    exit_code,
                });
                self.mark_dirty();
            }
        }
    }

    /// Routed from `App::render`'s per-frame reap of exited sessions.
    /// Identical to `close_terminal` — shell EOF takes exactly the same
    /// path as clicking a PreviewCard's ✕ — and idempotent when `tid`
    /// was already removed (e.g. the user closed it manually the same
    /// frame the shell happened to exit).
    pub fn terminal_exited(&mut self, tid: TerminalId) {
        self.close_terminal(tid);
    }

    /// Read-only access to the UI/session-routing state. Task 16 uses
    /// this from the Runner to read `active_project` when anchoring a
    /// project cycle.
    pub fn state(&self) -> &AppState {
        &self.state
    }

    /// Mutable access to the UI/session-routing state.
    pub fn state_mut(&mut self) -> &mut AppState {
        &mut self.state
    }

    /// Whether terminal `tid` exists in `AppState`.
    pub fn has_terminal(&self, tid: TerminalId) -> bool {
        self.state.find_terminal(tid).is_some()
    }

    /// Status of terminal `tid` in `AppState`, if present.
    pub fn terminal_status(&self, tid: TerminalId) -> Option<TerminalStatus> {
        self.state.find_terminal(tid).map(|t| t.status)
    }

    /// Active crash recovery toast notifications.
    pub fn toasts(&self) -> &[ToastItem] {
        &self.state.toasts
    }

    /// The currently active terminal id, if any.
    pub fn active_terminal(&self) -> Option<TerminalId> {
        self.state.active_terminal
    }

    /// The topmost modal dialog, if any.
    pub fn modal(&self) -> Option<&Modal> {
        self.state.modal_stack.last()
    }

    /// Insert a test session directly into `self.sessions`.
    #[doc(hidden)]
    pub fn insert_test_session(&mut self, tid: TerminalId, session: Session) {
        self.sessions.insert(tid, session);
    }

    /// Simulate a shell exit for `tid` and immediately invoke `reap_exited_sessions`.
    #[doc(hidden)]
    pub fn simulate_session_exit(&mut self, tid: TerminalId, code: Option<u32>, success: bool) {
        let mut fake_pty = noriba_pty::FakePty::new();
        fake_pty.kill();
        fake_pty.set_exit_status(Some(noriba_pty::ProcessExitStatus { code, success }));
        if let Some(session) = self.sessions.get_mut(&tid) {
            session.replace_pty(Box::new(fake_pty));
        } else {
            let session =
                Session::with_defaults(Box::new(fake_pty), 80, 24, self.terminal_defaults);
            self.sessions.insert(tid, session);
        }
        self.reap_exited_sessions();
    }

    /// Delegates to `AppState::snapshot_project_ids`. Task 16 calls this
    /// from the Runner to capture the cycle's snapshot.
    pub fn snapshot_project_ids(&self) -> Vec<ProjectId> {
        self.state.snapshot_project_ids()
    }

    /// Delegates to `AppState::cycle_step`. Task 16 calls this on each
    /// Ctrl+Shift+←/→ press while cycling. Does NOT mark the workspace
    /// dirty — the MRU write is deferred to `commit_cycle_mru`.
    ///
    /// When cycling switches to a project whose first terminal differs
    /// from the pre-cycle active terminal, kick off the gradient
    /// transition on the PreviewCard's active-indicator bar so the
    /// keyboard cycle stays 3-way-synced (mirrors the mouse-click path
    /// in `dispatch(WidgetAction::SelectTerminal)`).
    pub fn cycle_step(&mut self, pid: ProjectId) {
        let prev_active_terminal = self.state.active_terminal;
        self.state.cycle_step(pid);
        if prev_active_terminal != self.state.active_terminal {
            self.start_gradient_transition(prev_active_terminal, self.state.active_terminal);
        }
    }

    /// Task 17 calls this on WM_KEYUP (Ctrl release) to flush the cycle:
    /// promotes the current `active_project` to MRU front and marks the
    /// workspace dirty so the reorder is persisted. Guarded no-op when
    /// no active project (unreachable in practice — the default seed
    /// guarantees at least one).
    // Not unit-tested at App level (matches existing App-mutator
    // convention); Task 19's integration test verifies the end-to-end
    // MRU commit through the Runner path.
    pub fn commit_cycle_mru(&mut self) {
        if let Some(pid) = self.state.active_project {
            self.state.move_project_to_front(pid);
            self.mark_dirty();
        }
    }

    /// Runner calls this after modal + cycle handling but before the PTY
    /// fallback (spec §3.1). Returns `true` when the shortcut was
    /// recognised — even for no-op cases like an out-of-range index — so
    /// the Runner does NOT forward the key to the PTY. `CycleProjectPrev`
    /// / `CycleProjectNext` are consumed by the Runner earlier via
    /// `snapshot_project_ids` / `cycle_step` / `commit_cycle_mru` and are
    /// unreachable here.
    //
    // Not unit-tested at App level (matches `commit_cycle_mru`'s
    // convention): `SelectTerminalByIndex`'s logic lives on
    // `AppState::select_terminal_by_index` and is covered there. Task 19's
    // integration test exercises this wrapper end-to-end through the
    // Runner path. The OpenNewProject / RenameActiveProject /
    // DeleteActiveProject / CloseActiveTerminal arms are not unit-tested at
    // App level (matches existing App-mutator convention; Task 19's
    // integration test verifies the end-to-end modal-opening flow).
    pub fn dispatch_shortcut(&mut self, action: ShortcutAction) -> bool {
        match action {
            ShortcutAction::SelectTerminalByIndex(i) => {
                let prev_active = self.state.active_terminal;
                self.state.select_terminal_by_index(i as usize);
                if prev_active != self.state.active_terminal {
                    self.start_gradient_transition(prev_active, self.state.active_terminal);
                    self.mark_dirty();
                }
                true
            }
            ShortcutAction::CycleProjectPrev | ShortcutAction::CycleProjectNext => {
                unreachable!("cycle actions are handled by Runner state (see route_key step 2)")
            }
            ShortcutAction::FocusPrevTerminal => {
                let prev_active = self.state.active_terminal;
                self.state
                    .focus_terminal_in_active_project(TerminalCycleDir::Prev);
                if prev_active != self.state.active_terminal {
                    self.start_gradient_transition(prev_active, self.state.active_terminal);
                    self.mark_dirty();
                }
                true
            }
            ShortcutAction::FocusNextTerminal => {
                let prev_active = self.state.active_terminal;
                self.state
                    .focus_terminal_in_active_project(TerminalCycleDir::Next);
                if prev_active != self.state.active_terminal {
                    self.start_gradient_transition(prev_active, self.state.active_terminal);
                    self.mark_dirty();
                }
                true
            }
            ShortcutAction::OpenNewProject => {
                self.dispatch(WidgetAction::NewProject);
                true
            }
            ShortcutAction::RenameActiveProject => {
                if let Some(pid) = self.state.active_project {
                    self.dispatch(WidgetAction::EditProject(pid));
                }
                true
            }
            ShortcutAction::DeleteActiveProject => {
                if let Some(pid) = self.state.active_project {
                    self.dispatch(WidgetAction::DeleteProject(pid));
                }
                true
            }
            ShortcutAction::CloseActiveTerminal => {
                if let Some(tid) = self.state.active_terminal {
                    self.dispatch(WidgetAction::CloseTerminal(tid));
                }
                true
            }
            ShortcutAction::OpenShellPicker => {
                self.push_shell_picker_modal();
                true
            }
            ShortcutAction::OpenTerminalSettings => {
                self.open_terminal_settings_modal();
                true
            }
        }
    }

    /// Dispatcher for `WidgetAction` (P3 Task 7; fleshed out through
    /// Task 14). Returns `Some(ClickRoute)` only for `MainTerminalBody` —
    /// the one action whose caller (`Runner::on_mouse_down`) still needs
    /// to know the routing decision to keep its own drag/release
    /// bookkeeping (`pressed_route`, `dragging`) in sync. Every other
    /// arm is fully self-contained and returns `None`.
    pub fn dispatch(&mut self, action: WidgetAction) -> Option<ClickRoute> {
        match action {
            WidgetAction::NewProject => {
                self.push_modal(Modal::new_project());
                None
            }
            WidgetAction::SelectProject(pid) => {
                let prev_active = self.state.active_terminal;
                self.state.set_active_project(pid);
                self.start_gradient_transition(prev_active, self.state.active_terminal);
                self.mark_dirty();
                None
            }
            WidgetAction::ToggleProject(pid) => {
                self.state.toggle_expanded(pid);
                self.mark_dirty();
                None
            }
            WidgetAction::EditProject(pid) => {
                // `EditProjectButton` is only ever drawn for non-default
                // projects (S1); this guard is defensive against a stray
                // dispatch for one that isn't.
                let project = self.state.projects.iter().find(|p| p.id == pid)?;
                if project.is_default {
                    return None;
                }
                let name = project.name.clone();
                self.push_modal(Modal::rename_project(pid, &name));
                None
            }
            WidgetAction::DeleteProject(pid) => {
                // `DeleteProjectButton` is only ever drawn for non-default
                // projects (Task 17); this guard is defensive against a
                // stray dispatch for one that isn't.
                let project = self.state.projects.iter().find(|p| p.id == pid)?;
                if project.is_default {
                    return None;
                }
                let name = project.name.clone();
                let count = project.terminals.len();
                self.push_modal(Modal::delete_project(pid, name, count));
                None
            }
            WidgetAction::NewTerminal(shell) => {
                if let Err(err) = self.spawn_terminal(shell) {
                    tracing::warn!(?err, ?shell, "failed to spawn terminal");
                }
                None
            }
            WidgetAction::SelectTerminal(tid) => {
                self.set_active_terminal(tid);
                None
            }
            WidgetAction::CloseTerminal(tid) => {
                self.request_close_terminal(tid);
                None
            }
            WidgetAction::CarouselPrev => {
                self.state.carousel_prev();
                None
            }
            WidgetAction::CarouselNext => {
                let session_count = self
                    .state
                    .active_project
                    .and_then(|pid| self.state.projects.iter().find(|p| p.id == pid))
                    .map(|p| p.terminals.len())
                    .unwrap_or(0);
                self.state.carousel_next(session_count);
                None
            }
            WidgetAction::StartSplitterDrag { at_x } => {
                self.start_splitter_drag(at_x);
                None
            }
            WidgetAction::MainTerminalBody {
                x_in_body,
                y_in_body,
                button,
                click_count,
                mods,
            } => {
                // No session to select in or forward mouse bytes to.
                self.state.active_terminal?;
                // `x_in_body`/`y_in_body` are in DIP, relative to the
                // body rect's origin (see `dispatch::widget_id_to_action`).
                // Adding the origin back recovers the hit point in DIP;
                // multiplying by `present_scale()` recovers the physical
                // client-pixel coordinate `handle_mouse_click` /
                // `begin_selection` expect (both feed `pixel_to_cell_math`,
                // which divides by `present_scale()` internally).
                let body = self.main_terminal_body_rect()?;
                let scale = self.present_scale();
                let x = ((x_in_body + body.x) * scale) as i32;
                let y = ((y_in_body + body.y) * scale) as i32;
                let gui_button = dispatch_button_to_gui(button);
                let route = self.handle_mouse_click(gui_button, x, y, mods);
                if route == ClickRoute::Selection && matches!(button, dispatch::MouseButton::Left) {
                    self.begin_selection(x, y, mode_for_click_count(click_count));
                }
                Some(route)
            }
            WidgetAction::MainTerminalClose => {
                if let Some(tid) = self.state.active_terminal {
                    self.request_close_terminal(tid);
                }
                None
            }
            WidgetAction::ModalScrimClick => {
                if let Some(modal) = self.state.modal_stack.last()
                    && modal.scrim_close_ok
                {
                    self.close_top_modal_cancel();
                }
                None
            }
            WidgetAction::ModalFrameClick => {
                // Absorb the click; the modal panel itself is not an
                // interactive control, but we must not fall through to
                // the scrim (which would close a `scrim_close_ok`
                // modal for a click that visibly landed on the panel).
                None
            }
            WidgetAction::ModalConfirm => {
                self.confirm_top_modal();
                None
            }
            WidgetAction::ModalPrimary => {
                self.commit_primary_action();
                None
            }
            WidgetAction::ModalDestructive => {
                self.commit_destructive_action();
                None
            }
            WidgetAction::ModalCancel => {
                self.close_top_modal_cancel();
                None
            }
            WidgetAction::ModalFocusTextField => {
                if self.state.modal_stack.last_mut().is_some() {
                    self.set_focused_widget(WidgetId::ModalTextField);
                    if let Some(modal) = self.state.modal_stack.last_mut() {
                        modal.focused_ordinal = 0;
                    }
                    self.invalidate();
                }
                None
            }
            WidgetAction::ShellPickerConfirm(shell) => {
                self.confirm_shell_picker(shell);
                None
            }
            WidgetAction::OpenTerminalSettings => {
                self.open_terminal_settings_modal();
                None
            }
            WidgetAction::TerminalSettingsClick(widget) => {
                let new_focus = if let Some(modal) = self.state.modal_stack.last_mut()
                    && let ModalForm::TerminalSettings(state) = &mut modal.form
                {
                    state.handle_click(widget);
                    Some(state.focused_widget_id())
                } else {
                    None
                };
                if let Some(focus) = new_focus {
                    self.set_focused_widget(focus);
                    self.invalidate();
                }
                None
            }
            WidgetAction::TerminalSettingsScrollbarDown { at_y } => {
                if let Some(modal) = self.state.modal_stack.last_mut()
                    && let ModalForm::TerminalSettings(state) = &mut modal.form
                {
                    state.start_scrollbar_drag(at_y);
                    self.invalidate();
                }
                None
            }
            WidgetAction::TerminalSettingsSchemeScrollbarDown { at_y } => {
                if let Some(modal) = self.state.modal_stack.last_mut()
                    && let ModalForm::TerminalSettings(state) = &mut modal.form
                {
                    state.start_scheme_scrollbar_drag(at_y);
                    self.invalidate();
                }
                None
            }
            WidgetAction::ToastReconnect(tid) => {
                self.state.dismiss_toast(tid);
                if let Err(err) = self.reconnect_terminal(tid) {
                    tracing::warn!(?err, ?tid, "failed to reconnect terminal");
                }
                None
            }
            WidgetAction::ToastDelete(tid) => {
                self.state.dismiss_toast(tid);
                self.close_terminal(tid);
                None
            }
            WidgetAction::ToastDismiss(tid) => {
                self.state.dismiss_toast(tid);
                self.mark_dirty();
                None
            }
        }
    }

    /// Called from the WM_SIZE path. Resizes only the swapchain
    /// backbuffer so Direct2D can paint into the new physical client
    /// extent; the widget-tree layout picks up the new viewport rect on
    /// the next `render` via `viewport_rect_dip`, which reads
    /// `self.surface.size()` fresh every frame.
    pub fn resize(&mut self, width: u32, height: u32) {
        // Minimize fires WM_SIZE(0, 0); mark_settings_dirty happens via the
        // accompanying WM_MOVE path instead.
        if width == 0 || height == 0 {
            return;
        }
        if let Err(e) = self.surface.resize(&self.device, width, height) {
            tracing::warn!(error = %e, width, height, "surface resize failed");
        }
        self.mark_settings_dirty();
    }

    /// Adopt a new DPI scale: push it into the surface (which is what
    /// actually scales what reaches the screen) and into the painter
    /// (which only needs it as a pixel-snapping basis). Window sizing
    /// on DPI change is Windows' job — the `WM_DPICHANGED` handler in
    /// `window.rs` already applies the OS-supplied suggested rect via
    /// `SetWindowPos`, which preserves the perceived (DIP) window size
    /// across the monitor change. `App` deliberately does NOT compute
    /// a follow-up size from the old grid dimensions here: doing that
    /// in P3 composition — where cols/rows are derived from the
    /// container, not user-fixed — collapses the window to `cols × cell
    /// × new_dpi` of the OLD grid, shrinking it dramatically when
    /// moving 150% → 100% (and blowing it up 100% → 150%). That was
    /// the v0.2.0 fixed-grid contract; P3 keeps the physical size and
    /// lets `resize_all_project_sessions_to_layout` reflow the grid.
    pub fn rescale(&mut self, scale: f32) {
        self.dpi_scale = scale.max(0.1);
        if let Err(e) = self.surface.set_dpi(&self.device, self.dpi_scale) {
            tracing::warn!(error = %e, scale, "surface DPI update failed");
            return;
        }
        self.painter.set_dpi(self.dpi_scale);
        match crate::shadows::bake_all(&self.device) {
            Ok(shadows) => self.shadows = shadows,
            Err(e) => tracing::warn!(error = %e, "shadow rebake failed; keeping prior bake"),
        }
        tracing::info!(scale, "DPI scale changed");
    }

    /// Physical client-area pixel position where an IME composition
    /// window should anchor: the top-left of the current cursor cell,
    /// expressed in the shell's live-viewport coordinates (via
    /// `Terminal::cursor`, not `viewport_cursor`). Using the live position
    /// keeps the IME preview parked where the shell thinks the caret is
    /// even when the user has scrolled back into history — the actual
    /// typing goes to the shell regardless of what they're looking at, so
    /// the composition window should follow.
    ///
    /// The grid is painted at `body_rect.origin * present_scale` inside
    /// `MainTerminalContainer`, so cell (0, 0) is offset from client
    /// (0, 0) by the sidebar+splitter+header. We add that body origin
    /// (in physical pixels) so the returned point is client-area
    /// physical, matching what Win32 IME APIs (`ImmSetCandidateWindow`,
    /// `CompositionForm`) expect.
    pub fn cursor_pixel_pos(&self) -> (i32, i32) {
        let Some(session) = self.active_session() else {
            return (0, 0);
        };
        let cur = session.terminal().cursor();
        let (cw, ch) = self.painter.cell_size();
        let z = self.present_scale();
        let (grid_ox, grid_oy) = match self.main_terminal_grid_origin_dip() {
            Some((x, y)) => ((x * z) as i32, (y * z) as i32),
            None => (0, 0),
        };
        let x = grid_ox + (cur.col as f32 * cw * z) as i32;
        let y = grid_oy + (cur.row as f32 * ch * z) as i32;
        (x, y)
    }

    /// Convert client-area pixels to a `(col, screen_row)` cell address,
    /// clamped to the terminal's current dimensions. Negative pixel
    /// values (which happen when the mouse is captured outside the
    /// window during a drag) round down to `(0, 0)`; values past the
    /// right / bottom edge snap to the last cell.
    ///
    /// The terminal grid is painted at `body_rect.origin * present_scale`
    /// (see `widget_tree::draw::paint_active_grid`), not at client (0, 0),
    /// so cell (0, 0) sits below the sidebar+splitter+header offset. We
    /// subtract the body origin (in physical pixels) here so callers can
    /// keep handing us raw client-area pixels and `pixel_to_cell_math`
    /// stays a pure divide-by-effective-cell operation.
    fn pixel_to_cell(&self, x: i32, y: i32) -> (u16, u16) {
        let (cw, ch) = self.painter.cell_size();
        let z = self.present_scale();
        let (grid_ox, grid_oy) = match self.main_terminal_grid_origin_dip() {
            Some((x, y)) => ((x * z) as i32, (y * z) as i32),
            None => (0, 0),
        };
        let (cols, rows) = self
            .active_session()
            .map(|s| (s.cols(), s.rows()))
            .unwrap_or((1, 1));
        pixel_to_cell_math(x - grid_ox, y - grid_oy, cw, ch, z, cols, rows)
    }

    /// Begin a mouse selection at the client-area pixel `(x, y)` using
    /// `mode`. Called on WM_LBUTTONDOWN by `Runner`.
    pub fn begin_selection(&mut self, x: i32, y: i32, mode: SelectionMode) {
        let (col, row) = self.pixel_to_cell(x, y);
        if let Some(session) = self.active_session_mut() {
            session.begin_selection(row, col, mode);
        }
    }

    /// Extend the active selection to client-area pixel `(x, y)`. Called
    /// on WM_MOUSEMOVE with the left button held.
    pub fn update_selection(&mut self, x: i32, y: i32) {
        let (col, row) = self.pixel_to_cell(x, y);
        if let Some(session) = self.active_session_mut() {
            session.update_selection(row, col);
        }
    }

    /// Discard any active selection.
    #[allow(dead_code)] // callers land as Feature 6 grows (Escape to cancel etc.)
    pub fn clear_selection(&mut self) {
        if let Some(session) = self.active_session_mut() {
            session.clear_selection();
        }
    }

    /// Selection text ready for the clipboard, if any. `Runner` writes
    /// this out via `clipboard::write_text` on Ctrl+Shift+C.
    pub fn selected_text(&self) -> Option<String> {
        self.active_session().and_then(|s| s.selected_text())
    }

    /// Decide whether an incoming mouse event should drive local
    /// selection UI or be forwarded to the PTY as an SGR mouse sequence.
    /// Shift always forces `Selection`, even when the child app has
    /// requested mouse tracking — the xterm/WT/WezTerm escape hatch.
    pub fn route_mouse(&self, mods: u32) -> ClickRoute {
        let tracking = self
            .active_session()
            .map(|s| s.terminal().mouse_tracking())
            .unwrap_or(MouseTrackingMode::Off);
        route_mouse_pure(tracking, mods)
    }

    /// Handle a mouse button press. Returns whether the event was
    /// consumed by the selection UI (Runner should keep driving its
    /// click-count / drag state) or forwarded to the PTY.
    pub fn handle_mouse_click(
        &mut self,
        button: GuiMouseButton,
        x: i32,
        y: i32,
        mods: u32,
    ) -> ClickRoute {
        match self.route_mouse(mods) {
            ClickRoute::Selection => ClickRoute::Selection,
            ClickRoute::Pty => {
                let (col, row) = self.pixel_to_cell(x, y);
                let bytes = encode_mouse_event(
                    gui_button_to_input(button),
                    InputMouseAction::Press,
                    col + 1, // 0-based → 1-based
                    row + 1,
                    mods_to_input(mods),
                );
                if let Some(session) = self.active_session_mut() {
                    let _ = session.send(&bytes);
                }
                ClickRoute::Pty
            }
        }
    }

    /// Handle a mouse move while a button is held. Drag events only
    /// reach the PTY when the child has requested ButtonEvent tracking
    /// (?1002) — Normal tracking (?1000) reports press/release but not
    /// drag.
    pub fn handle_mouse_drag(&mut self, x: i32, y: i32, buttons: u32, mods: u32) -> ClickRoute {
        let tracking = self
            .active_session()
            .map(|s| s.terminal().mouse_tracking())
            .unwrap_or(MouseTrackingMode::Off);
        match drag_should_route_to_pty(tracking, buttons, mods) {
            ClickRoute::Selection => ClickRoute::Selection,
            ClickRoute::Pty => {
                let (col, row) = self.pixel_to_cell(x, y);
                let bytes = encode_mouse_event(
                    InputMouseButton::Left, // Windows only wires left today
                    InputMouseAction::Move,
                    col + 1,
                    row + 1,
                    mods_to_input(mods),
                );
                if let Some(session) = self.active_session_mut() {
                    let _ = session.send(&bytes);
                }
                ClickRoute::Pty
            }
        }
    }

    /// Handle a mouse button release. `forced_route` is the route
    /// `handle_mouse_click` already decided for this button's *press* —
    /// reused here instead of re-derived from live modifier state so a
    /// press/release pair can never split across Selection/Pty when the
    /// user toggles Shift mid-click (which would otherwise send an
    /// orphaned SGR release with no matching press, or leave a press
    /// with no matching release; see final-review finding I2).
    pub fn handle_mouse_release(
        &mut self,
        button: GuiMouseButton,
        x: i32,
        y: i32,
        mods: u32,
        forced_route: ClickRoute,
    ) -> ClickRoute {
        match forced_route {
            ClickRoute::Selection => ClickRoute::Selection,
            ClickRoute::Pty => {
                let (col, row) = self.pixel_to_cell(x, y);
                let bytes = encode_mouse_event(
                    gui_button_to_input(button),
                    InputMouseAction::Release,
                    col + 1,
                    row + 1,
                    mods_to_input(mods),
                );
                if let Some(session) = self.active_session_mut() {
                    let _ = session.send(&bytes);
                }
                ClickRoute::Pty
            }
        }
    }

    /// Feed a raw `WM_MOUSEWHEEL` delta through the accumulator and
    /// either scroll locally (mouse-tracking off, or Shift bypass) or
    /// forward one wheel event per full notch to the PTY (mouse-tracking
    /// on). Shift is the xterm-compat escape hatch for local scrollback
    /// even inside a TUI (spec §7.2). Returns a `WheelOutcome` so the
    /// Runner can invalidate the client area only when the visible
    /// viewport actually moved.
    pub fn handle_wheel(&mut self, delta_raw: i32, x: i32, y: i32, mods: u32) -> WheelOutcome {
        let notches = crate::wheel::accumulate_wheel(&mut self.wheel_accumulator, delta_raw);
        if notches == 0 {
            return WheelOutcome::NoOp;
        }
        if !self.state.modal_stack.is_empty() {
            let s = self.present_scale();
            let dip_x = x as f32 / s;
            let dip_y = y as f32 / s;
            let hit = self.hits.query(dip_x, dip_y);
            if let Some(modal) = self.state.modal_stack.last_mut()
                && let ModalForm::TerminalSettings(state) = &mut modal.form
                && let Some(hit) = hit
            {
                if matches!(
                    hit,
                    WidgetId::TerminalSettingsFontList
                        | WidgetId::TerminalSettingsFontItem(_)
                        | WidgetId::TerminalSettingsFontScrollbar
                ) {
                    state.scroll_font_list(-notches);
                    return WheelOutcome::LocalScrolled;
                }
                if matches!(
                    hit,
                    WidgetId::TerminalSettingsColorSchemeList
                        | WidgetId::TerminalSettingsColorSchemeItem(_)
                        | WidgetId::TerminalSettingsColorSchemeScrollbar
                ) {
                    state.scroll_scheme_list(-notches);
                    return WheelOutcome::LocalScrolled;
                }
            }
            return WheelOutcome::NoOp;
        }
        let shift = mods & MOD_SHIFT != 0;
        let tracking = self
            .active_session()
            .map(|s| s.terminal().mouse_tracking())
            .unwrap_or(MouseTrackingMode::Off);
        if shift || tracking == MouseTrackingMode::Off {
            self.scroll_by(notches * self.cached_scroll_lines as i32);
            return WheelOutcome::LocalScrolled;
        }
        let (col, row) = self.pixel_to_cell(x, y);
        // Each notch fires one wheel event, matching xterm behaviour and
        // Ink's per-notch line-count expectation.
        let button = if notches > 0 {
            InputMouseButton::WheelUp
        } else {
            InputMouseButton::WheelDown
        };
        if let Some(session) = self.active_session_mut() {
            for _ in 0..notches.unsigned_abs() as usize {
                let bytes = encode_wheel(button, col + 1, row + 1, mods_to_input(mods));
                let _ = session.send(&bytes);
            }
        }
        WheelOutcome::PtyForwarded
    }

    /// Begin a new IME composition session. Called from the Runner's
    /// `on_ime_start` on WM_IME_STARTCOMPOSITION. Resets state so the
    /// first `update_composition` starts from a clean slate.
    pub fn begin_composition(&mut self) {
        // No active terminal to preedit into — leave composition unset so
        // the overlay never anchors at the (0, 0) fallback `cursor_pixel_pos`
        // would otherwise hand it.
        if self.state.active_terminal.is_none() {
            return;
        }
        self.composition = Some(CompositionState::new(String::new(), Vec::new(), 0));
    }

    /// Replace the current composition with a fresh snapshot from the
    /// IME. Called on every WM_IME_COMPOSITION that carries GCS_COMPSTR.
    /// The IME always sends the full preedit string (not a delta) so we
    /// simply overwrite.
    pub fn update_composition(&mut self, text: String, attrs: Vec<u8>, cursor_wchar: usize) {
        if self.state.active_terminal.is_none() {
            return;
        }
        self.composition = Some(CompositionState::new(text, attrs, cursor_wchar));
    }

    /// Commit the composition string as if the user had typed it — the
    /// UTF-8 bytes go through the same `session.send` path that a
    /// WM_CHAR would use. Also clears composition state so the renderer
    /// stops drawing the overlay.
    pub fn commit_composition(&mut self, text: String) {
        self.composition = None;
        if text.is_empty() {
            return;
        }
        let Some(session) = self.active_session_mut() else {
            return;
        };
        session.scroll_to_live();
        let _ = session.send(text.as_bytes());
    }

    /// Clear composition state defensively — called on
    /// WM_IME_ENDCOMPOSITION. Usually a no-op because
    /// `commit_composition` already cleared, but handles the "IME
    /// cancelled without committing" path (Esc during composition).
    pub fn end_composition(&mut self) {
        self.composition = None;
    }

    /// Widget-generic `WM_IME_COMPOSITION` (`GCS_COMPSTR`) routing (spec
    /// §3.5 / §4.5). `focused_widget` decides the destination: a modal's
    /// `TextField` when it is `ModalTextField`, otherwise the terminal's
    /// existing inline-preedit overlay.
    pub fn on_widget_ime_composition(&mut self, text: String, attrs: Vec<u8>, cursor_wchar: usize) {
        if self.state.focused_widget == WidgetId::ModalTextField {
            let cs = CompositionState::new(text, attrs, cursor_wchar);
            let snapshot: CompositionSnapshot = (&cs).into();
            let font_metrics = BodyMdFontMetrics(&self.fonts);
            if let Some(modal) = self.state.modal_stack.last_mut()
                && let Some(tf) = modal.text_field_mut()
            {
                tf.on_composition_update(&snapshot);
                tf.ensure_caret_visible(&font_metrics);
            }
            self.update_ime_windows_for_text_field();
            return;
        }
        if !self.state.modal_stack.is_empty() {
            // A modal is open but focus isn't on its TextField (e.g. a
            // Confirm modal's Cancel/Delete button) — there is no IME
            // target to preedit into. Cancel at the IMM32 level too, so
            // a stray keystroke can't resurrect a phantom composition
            // once the modal closes and focus returns to the terminal.
            self.cancel_imm32_composition();
            return;
        }
        self.update_composition(text, attrs, cursor_wchar);
    }

    /// Widget-generic `WM_IME_COMPOSITION` (`GCS_RESULTSTR`) commit,
    /// mirroring `on_widget_ime_composition`'s routing. A focused modal
    /// `TextField` gets the committed text inserted in place of its
    /// preedit; otherwise it falls back to `commit_composition`, which
    /// sends the bytes to the active terminal session.
    pub fn on_widget_ime_result(&mut self, text: String) {
        if self.state.focused_widget == WidgetId::ModalTextField {
            let font_metrics = BodyMdFontMetrics(&self.fonts);
            if let Some(modal) = self.state.modal_stack.last_mut()
                && let Some(tf) = modal.text_field_mut()
            {
                tf.on_composition_commit(&text);
                tf.ensure_caret_visible(&font_metrics);
            }
            return;
        }
        if !self.state.modal_stack.is_empty() {
            self.cancel_imm32_composition();
            return;
        }
        self.commit_composition(text);
    }

    /// Widget-generic `WM_IME_ENDCOMPOSITION`, mirroring
    /// `on_widget_ime_composition`'s routing. Handles the IME's
    /// "cancelled without committing" path (Esc during composition) for
    /// whichever widget is focused.
    pub fn on_widget_ime_end(&mut self) {
        if self.state.focused_widget == WidgetId::ModalTextField {
            if let Some(modal) = self.state.modal_stack.last_mut()
                && let Some(tf) = modal.text_field_mut()
            {
                tf.on_composition_cancel();
            }
            return;
        }
        if !self.state.modal_stack.is_empty() {
            self.cancel_imm32_composition();
            return;
        }
        self.end_composition();
    }

    /// Reposition the IMM32 composition/candidate windows at the
    /// focused modal `TextField`'s caret. Stubbed in Task 11 (no-op);
    /// Task 12 implements the `ImmSetCompositionWindow` /
    /// `ImmSetCandidateWindow` calls.
    pub fn update_ime_windows_for_text_field(&self) {
        let Some(modal) = self.state.modal_stack.last() else {
            return;
        };
        let Some(text_field) = modal.text_field() else {
            return;
        };
        let font_metrics = BodyMdFontMetrics(&self.fonts);
        let caret_rect = text_field.cursor_pixel_rect(&font_metrics);
        let scale = self.dpi_scale;

        let point = POINT {
            x: dip_to_px(caret_rect.x, scale),
            y: dip_to_px(caret_rect.y + caret_rect.height, scale),
        };
        let excl = RECT {
            left: dip_to_px(caret_rect.x, scale),
            top: dip_to_px(caret_rect.y, scale),
            right: dip_to_px(caret_rect.x + caret_rect.width, scale),
            bottom: dip_to_px(caret_rect.y + caret_rect.height, scale),
        };

        unsafe {
            let hwnd = HWND(self.hwnd_raw as *mut _);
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

    /// Refresh IME composition/candidate window positions if a modal
    /// `TextField` is currently focused.
    pub fn refresh_ime_windows(&self) {
        if matches!(self.state.focused_widget, WidgetId::ModalTextField) {
            self.update_ime_windows_for_text_field();
        }
    }

    /// Physical client-area pixel position + cell metrics of the
    /// character at `char_pos` (wchar units) within the current
    /// composition. Used by `IMR_QUERYCHARPOSITION` so the IME's
    /// candidate popup can anchor to the right column. Returns `None`
    /// when no composition is active or `char_pos` is past the string
    /// end.
    pub fn composition_char_pixel_pos(&self, char_pos: u32) -> Option<(i32, i32, i32, i32)> {
        let state = self.composition.as_ref()?;
        if (char_pos as usize) > state.utf16_len() {
            return None;
        }
        let (cw, ch) = self.painter.cell_size();
        let z = self.present_scale();
        let (cursor_x, cursor_y) = self.cursor_pixel_pos();
        let cell_w = (cw * z) as i32;
        let cell_h = (ch * z) as i32;
        Some((
            cursor_x + cell_w * char_pos as i32,
            cursor_y,
            cell_w,
            cell_h,
        ))
    }

    /// Read-only view of the active composition (renderer / manual QA
    /// hooks). `None` when no composition is active.
    #[allow(dead_code)] // renderer/QA hook API; not consumed on the main path today
    pub fn composition(&self) -> Option<&CompositionState> {
        self.composition.as_ref()
    }

    /// Provide the current line context around the cursor for the IME's
    /// `IMR_DOCUMENTFEED` (typically ATOK 推測変換). Extracts 24 cells
    /// left + 24 cells right of the caret from the terminal grid — a
    /// balance between "enough context for prediction" and "not the
    /// whole scrollback".
    pub fn document_feed_context(&self) -> Option<String> {
        let session = self.active_session()?;
        Some(session.terminal().extract_line_around_caret(24, 24))
    }
}

/// Whether the terminal is inside an active `?2026` synchronized update
/// block whose watchdog has not yet expired at `now`. Extracted as a free
/// function (rather than an `App` method) so `App::render` can call it
/// while still holding a direct field borrow of the active `Session` —
/// see the comment at the top of `App::render`.
fn should_skip_paint(session: &Session, now: Instant) -> bool {
    let so = session.terminal().sync_output();
    so.started_at().is_some()
        && !so.watchdog_expired_at(now, Duration::from_millis(SYNC_OUTPUT_TIMEOUT_MS))
}

/// Convert a `noriba-gallery` design-token colour to a Direct2D colour.
/// Every widget module bakes its own private copy of this conversion
/// (see e.g. `noriba_gallery::primitives::rounded_rect::win_impl`) since
/// it's a two-line leaf; `App::render` needs the same conversion for the
/// canvas `Clear` call, which happens before any widget draw runs.
fn palette_to_d2d_color(rgb: Rgb, alpha: f32) -> D2D1_COLOR_F {
    let [r, g, b, a] = rgb.to_rgba_f32(alpha);
    D2D1_COLOR_F { r, g, b, a }
}

/// Convert client-area pixel coordinates — which the OS delivers in
/// *physical* client pixels — to a `(col, screen_row)` cell address.
/// `cell_w` / `cell_h` are DIPs, so the caller passes `present_scale()`
/// as `scale`: the factor that takes DIPs to physical pixels. Kept as
/// a free function so unit tests can drive it with arbitrary cell
/// metrics and scale without spinning up a Direct2D device.
pub(crate) fn pixel_to_cell_math(
    x: i32,
    y: i32,
    cell_w: f32,
    cell_h: f32,
    scale: f32,
    cols: u16,
    rows: u16,
) -> (u16, u16) {
    let effective_w = (cell_w * scale).max(1.0);
    let effective_h = (cell_h * scale).max(1.0);
    let col = if x <= 0 {
        0
    } else {
        let c = (x as f32 / effective_w).floor() as i32;
        c.clamp(0, cols as i32 - 1) as u16
    };
    let row = if y <= 0 {
        0
    } else {
        let r = (y as f32 / effective_h).floor() as i32;
        r.clamp(0, rows as i32 - 1) as u16
    };
    (col, row)
}

/// The sidebar width implied by the splitter pointer being at `x`,
/// given the drag's starting snapshot — `drag_start_width` shifted by
/// however far the pointer has moved from `drag_start_x`, clamped to
/// spec §4.4's 200..=500 range. Extracted as a free function (mirrors
/// `pixel_to_cell_math`) so the clamp/delta arithmetic is testable
/// without a live `App`.
pub(crate) fn splitter_width_at(drag: SplitterDrag, x: f32) -> f32 {
    (drag.drag_start_width + (x - drag.drag_start_x))
        .clamp(AppState::SIDEBAR_MIN_PX, AppState::SIDEBAR_MAX_PX)
}

/// Normalise clipboard newlines for terminal paste: CRLF and lone CR both
/// collapse to LF so shells don't render CR as `^M`. Extracted so the tests
/// can exercise it without a real clipboard.
fn normalise_paste_newlines(text: &str) -> String {
    // First pass: CRLF -> LF (must precede the lone-CR pass to avoid
    // eating the LF half of a CRLF pair).
    let intermediate = text.replace("\r\n", "\n");
    // Second pass: any surviving CR -> LF.
    intermediate.replace('\r', "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalise_paste_newlines_collapses_crlf_to_lf() {
        assert_eq!(normalise_paste_newlines("a\r\nb\r\nc"), "a\nb\nc");
    }

    #[test]
    fn normalise_paste_newlines_collapses_lone_cr_to_lf() {
        assert_eq!(normalise_paste_newlines("a\rb\rc"), "a\nb\nc");
    }

    #[test]
    fn normalise_paste_newlines_leaves_lf_alone() {
        assert_eq!(normalise_paste_newlines("a\nb\nc"), "a\nb\nc");
    }
}

#[cfg(test)]
mod mouse_route_tests {
    use super::{ClickRoute, route_mouse_pure};
    use noriba_terminal::MouseTrackingMode;

    // Shift alone with tracking off → selection
    #[test]
    fn tracking_off_always_selection() {
        assert_eq!(
            route_mouse_pure(MouseTrackingMode::Off, 0),
            ClickRoute::Selection,
        );
        assert_eq!(
            route_mouse_pure(MouseTrackingMode::Off, /* MOD_SHIFT */ 4),
            ClickRoute::Selection,
        );
    }

    #[test]
    fn tracking_on_no_shift_goes_to_pty() {
        assert_eq!(
            route_mouse_pure(MouseTrackingMode::Normal, 0),
            ClickRoute::Pty,
        );
        assert_eq!(
            route_mouse_pure(MouseTrackingMode::ButtonEvent, 0),
            ClickRoute::Pty,
        );
    }

    #[test]
    fn shift_forces_selection_even_when_tracking_active() {
        assert_eq!(
            route_mouse_pure(MouseTrackingMode::Normal, /* MOD_SHIFT */ 4),
            ClickRoute::Selection,
        );
        assert_eq!(
            route_mouse_pure(MouseTrackingMode::ButtonEvent, /* MOD_SHIFT */ 4),
            ClickRoute::Selection,
        );
    }
}

#[cfg(test)]
mod handle_mouse_drag_tests {
    use super::{ClickRoute, drag_should_route_to_pty};
    use crate::window::{MB_LEFT, MB_MIDDLE, MB_RIGHT};
    use noriba_terminal::MouseTrackingMode;

    // I1: bare hover (no button held) must never reach the PTY under
    // ?1002 — that's ?1003 territory, a documented non-goal.
    #[test]
    fn bare_hover_under_button_event_stays_local() {
        assert_eq!(
            drag_should_route_to_pty(MouseTrackingMode::ButtonEvent, 0, 0),
            ClickRoute::Selection,
        );
    }

    #[test]
    fn left_button_held_under_button_event_goes_to_pty() {
        assert_eq!(
            drag_should_route_to_pty(MouseTrackingMode::ButtonEvent, MB_LEFT, 0),
            ClickRoute::Pty,
        );
    }

    #[test]
    fn middle_or_right_held_also_counts_as_drag() {
        assert_eq!(
            drag_should_route_to_pty(MouseTrackingMode::ButtonEvent, MB_MIDDLE, 0),
            ClickRoute::Pty,
        );
        assert_eq!(
            drag_should_route_to_pty(MouseTrackingMode::ButtonEvent, MB_RIGHT, 0),
            ClickRoute::Pty,
        );
    }

    #[test]
    fn normal_tracking_never_routes_drag_to_pty() {
        assert_eq!(
            drag_should_route_to_pty(MouseTrackingMode::Normal, MB_LEFT, 0),
            ClickRoute::Selection,
        );
    }

    #[test]
    fn shift_forces_selection_even_with_button_held() {
        assert_eq!(
            drag_should_route_to_pty(
                MouseTrackingMode::ButtonEvent,
                MB_LEFT,
                /* MOD_SHIFT */ 4
            ),
            ClickRoute::Selection,
        );
    }
}

#[cfg(test)]
mod sync_gate_tests {
    use noriba_terminal::SyncOutput;
    use std::time::{Duration, Instant};

    // The pure predicate is a thin composition over SyncOutput; we
    // duplicate the shape here to keep the test independent of App
    // internals. The App wraps this in a method that reads terminal
    // state.
    fn should_skip(so: &SyncOutput, now: Instant, timeout: Duration) -> bool {
        so.started_at().is_some() && !so.watchdog_expired_at(now, timeout)
    }

    #[test]
    fn idle_never_skips() {
        let so = SyncOutput::default();
        let now = Instant::now();
        assert!(!should_skip(&so, now, Duration::from_millis(150)));
    }
    // (Deeper coverage — active/expired — is already exercised by
    // sync_output_watchdog_expires_at_deadline in noriba-terminal.)
}

#[cfg(test)]
mod pixel_to_cell_tests {
    // Kept pure — factor out the scale-aware math so tests don't need
    // a live GridPainter. Both App::pixel_to_cell and this helper route
    // through it.
    use super::pixel_to_cell_math;

    #[test]
    fn scale_one_matches_direct_division() {
        // 100px wide cell, click at x=250 → col 2
        let (col, row) = pixel_to_cell_math(250, 50, 100.0, 20.0, 1.0, 80, 24);
        assert_eq!(col, 2);
        assert_eq!(row, 2);
    }

    #[test]
    fn scale_one_point_five_scales_hits_back() {
        // The scale argument is `present_scale()`. A 100 DIP cell at
        // scale 1.5 is 150 physical pixels wide, so a click at physical
        // x=300 divides by 150 → col 2.
        let (col, _row) = pixel_to_cell_math(300, 0, 100.0, 20.0, 1.5, 80, 24);
        assert_eq!(col, 2);
    }

    #[test]
    fn a_two_hundred_percent_display_divides_once() {
        // 200% DPI puts a 100 DIP cell at 200 physical pixels wide, so a
        // click at physical x=200 lands on col 1.
        let (col, _row) = pixel_to_cell_math(200, 0, 100.0, 20.0, 2.0, 80, 24);
        assert_eq!(col, 1);
    }

    #[test]
    fn negative_pixels_clamp_to_origin() {
        let (col, row) = pixel_to_cell_math(-10, -10, 100.0, 20.0, 1.5, 80, 24);
        assert_eq!(col, 0);
        assert_eq!(row, 0);
    }

    #[test]
    fn overflow_clamps_to_last_cell() {
        let (col, row) = pixel_to_cell_math(999_999, 999_999, 100.0, 20.0, 1.5, 80, 24);
        assert_eq!(col, 79);
        assert_eq!(row, 23);
    }
}

#[cfg(test)]
mod splitter_drag_tests {
    // App itself needs a live HWND to construct (GraphicsDevice etc.), so
    // these tests exercise the extracted pure arithmetic directly — the
    // same pattern as `pixel_to_cell_tests`.
    // The full `start_splitter_drag` / `drag_splitter_to` /
    // `end_splitter_drag` loop through a live `App` is manual-QA-only
    // (flagged for Task 17).
    use super::splitter_width_at;
    use crate::animation::SplitterDrag;
    use crate::state::app_state::AppState;

    fn drag_from(start_x: f32, start_width: f32) -> SplitterDrag {
        SplitterDrag {
            drag_start_x: start_x,
            drag_start_width: start_width,
        }
    }

    #[test]
    fn splitter_drag_starts_with_current_width_snapshot() {
        // `App::start_splitter_drag` builds exactly this snapshot from
        // `(at_x, self.state.sidebar_width)` — asserting the struct's
        // fields here pins that shape.
        let drag = drag_from(120.0, AppState::SIDEBAR_INITIAL_PX);
        assert_eq!(drag.drag_start_x, 120.0);
        assert_eq!(drag.drag_start_width, AppState::SIDEBAR_INITIAL_PX);
    }

    #[test]
    fn drag_splitter_to_computes_delta_from_start_x() {
        let drag = drag_from(100.0, 288.0);
        assert_eq!(splitter_width_at(drag, 150.0), 338.0);
        assert_eq!(splitter_width_at(drag, 60.0), 248.0);
    }

    #[test]
    fn drag_splitter_to_clamps_to_min_max() {
        let drag = drag_from(288.0, 288.0);
        assert_eq!(splitter_width_at(drag, -10_000.0), AppState::SIDEBAR_MIN_PX);
        assert_eq!(splitter_width_at(drag, 10_000.0), AppState::SIDEBAR_MAX_PX);
    }

    #[test]
    fn end_splitter_drag_clears_the_state() {
        // `App::end_splitter_drag` sets `animations.splitter_drag = None`;
        // verified here via a bare `AnimationState` since `App` itself
        // can't be constructed without a live HWND.
        let mut animations = crate::animation::AnimationState::new();
        animations.splitter_drag = Some(drag_from(100.0, 288.0));
        assert!(animations.is_active());
        animations.splitter_drag = None;
        assert!(!animations.is_active());
    }
}
