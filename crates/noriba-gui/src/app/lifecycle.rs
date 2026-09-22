//! `App` construction: `App::new` (real Win32 window) and the
//! `new_test_app`/`new_test_app_with_settings` headless test
//! constructors, plus the free functions that seed the very first
//! frame's sessions — restoring a persisted workspace or seeding a
//! fresh "General" project when none exists.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use noriba_config::settings::SettingsState;
use noriba_config::workspace::WorkspaceState;
use noriba_config::{Config, FontConfig};
use noriba_gallery::fonts::FontLoader;
use noriba_gallery::tokens::Palette;
use noriba_pty::{Pty, PtySpec, WindowsPty};
use noriba_render::{GraphicsDevice, GridPainter, RenderSurface};
use noriba_terminal::{CursorStyle, TerminalDefaults};
// TODO(macos): HWND is required verbatim by `noriba_render::RenderSurface::new`,
// which creates the DXGI swap chain directly against the raw window handle —
// abstracting this would mean changing noriba-render's public API, which is
// out of scope here. A macOS backend would pass its own surface handle type.
use windows::Win32::Foundation::HWND;

use crate::animation::AnimationState;
use crate::hit_test::HitTestMap;
use crate::session::Session;
use crate::state::app_state::AppState;
use crate::state::ids::TerminalId;
use crate::state::project::TerminalSpec;
use crate::state::shell_choice::{ShellChoice, ShellInit};
use crate::window::Window;

use super::{App, AppError};

/// Build the `PtySpec` for a persisted or first-run `TerminalSpec` at
/// `cols` x `rows` — the same `ShellChoice::to_pty_spec` call `App::new`
/// (pre-Task-5) and `App::spawn_terminal` already used, extracted so
/// `restore_from_workspace` and `first_run` share it too.
fn pty_spec_for(
    spec: &TerminalSpec,
    cols: u16,
    rows: u16,
    integration_enabled: bool,
) -> (PtySpec, ShellInit) {
    spec.shell
        .to_pty_spec(cols, rows, spec.cwd.as_deref(), integration_enabled)
}

/// Spawn a ConPTY-backed `Session` for `pty_spec`, wired to post
/// `WM_NORIBA_WAKE` to `hwnd_raw` on every output chunk / exit. Extracted
/// in Task 5 from the wake-closure construction that `App::new` and
/// `App::spawn_terminal` used to duplicate, so `restore_from_workspace`
/// and `first_run` can reuse it too.
pub(super) fn spawn_session(
    pty_spec: PtySpec,
    init: ShellInit,
    hwnd_raw: isize,
    cols: u16,
    rows: u16,
    defaults: TerminalDefaults,
) -> Result<Session, AppError> {
    let wake = Window::from_raw(hwnd_raw).make_wake_fn();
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
    integration_enabled: bool,
) -> Result<(AppState, HashMap<TerminalId, Session>, bool), AppError> {
    let mut state = AppState::from_workspace(&ws);
    let mut sessions = HashMap::new();

    // Collect failed spec ids and remove them after the walk — mutating
    // `state.projects` while iterating it above is awkward.
    let mut failed: Vec<TerminalId> = Vec::new();
    for project in &state.projects {
        for spec in &project.terminals {
            let (pty_spec, init) = pty_spec_for(spec, cols, rows, integration_enabled);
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
    integration_enabled: bool,
) -> Result<(AppState, HashMap<TerminalId, Session>, bool), AppError> {
    let (mut state, pid) = AppState::seeded();
    let shell = cli_shell.unwrap_or_else(|| ShellChoice::from_config(config));
    let (pty_spec, init) = shell.to_pty_spec(cols, rows, None, integration_enabled);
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

impl App {
    pub fn new(
        hwnd: HWND,
        config: &Config,
        dpi_scale: f32,
        workspace: Option<WorkspaceState>,
        cli_shell: Option<ShellChoice>,
        settings: SettingsState,
        cli: crate::cli::Cli,
    ) -> Result<Self, AppError> {
        let cols = config.grid.cols.max(1);
        let rows = config.grid.rows.max(1);

        // The swap chain wants an initial physical size. We ask the OS
        // for the window's current client area rather than pass a 1x1
        // placeholder — the window has already been created by main.rs
        // at some initial size, and matching that avoids a frame of
        // degenerate paint before the first WM_SIZE arrives. Falls back
        // to 1x1 if the query fails, which is what the earlier
        // placeholder did anyway.
        let (initial_w, initial_h) = Window::from_hwnd(hwnd).client_size();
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

        // v0.4.6: AND-compose settings.toml's `[shell_integration] enabled`
        // with `--no-shell-integration` — either mechanism can opt out.
        let integration_enabled = crate::cli::compose_integration_enabled(
            settings.shell_integration.enabled,
            cli.no_shell_integration,
        );

        // v0.4.6 (2026-09-23 revision): materialise the WSL rcfile / ZDOTDIR
        // hook files under %LOCALAPPDATA%\noriba\wsl-hook\. Idempotent —
        // repeated startups with unchanged embedded scripts are a no-op.
        // A write failure is not fatal: WSL sessions will fall back to the
        // no-integration launch path (see ShellChoice::Wsl::to_pty_spec).
        if integration_enabled && let Err(e) = crate::shell_integration::write_wsl_hook_files() {
            tracing::warn!(target: "noriba", "WSL hook file write failed: {e:?}");
        }

        // Restore every persisted project/terminal, or seed a single
        // default project + one CLI-specified terminal when no workspace
        // exists yet (spec §6).
        let (mut state, sessions, initial_dirty) = match workspace {
            Some(ws) => {
                restore_from_workspace(ws, hwnd_raw, cols, rows, defaults, integration_enabled)?
            }
            None => first_run(
                cli_shell,
                config,
                hwnd_raw,
                cols,
                rows,
                defaults,
                integration_enabled,
            )?,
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
            shell_integration_window_override: std::cell::Cell::new(None),
            shell_integration_flash_count: std::cell::Cell::new(0),
            last_spinner_tick: Instant::now(),
            cli,
        };
        if initial_dirty {
            app.mark_dirty();
        }
        Ok(app)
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
        let hwnd = Window::create_test()
            .map_err(|e| AppError::Render(noriba_render::RenderError::Hr(e.to_string())))?
            .hwnd();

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
            shell_integration_window_override: std::cell::Cell::new(None),
            shell_integration_flash_count: std::cell::Cell::new(0),
            last_spinner_tick: Instant::now(),
            cli: crate::cli::Cli::parse_from(["noriba"]),
        })
    }
}
