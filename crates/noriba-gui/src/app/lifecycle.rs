//! `App` construction: `App::new` (real Win32 window) and the
//! `new_test_app`/`new_test_app_with_settings` headless test
//! constructors, plus the free functions that seed the very first
//! frame's sessions — restoring a persisted workspace or seeding a
//! fresh "General" project when none exists.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_config::crash_report::{
    SessionSnapshot, SettingsSummary, StateSnapshot, WorkspaceSummary,
};
use noriba_config::settings::SettingsState;
use noriba_config::workspace::WorkspaceState;
use noriba_config::{Config, FontConfig};
#[cfg(target_os = "windows")]
use noriba_gallery::primitives::Rect;
use noriba_gallery::tokens::Palette;
use noriba_gallery::ui_fonts::UiFonts;
use noriba_pty::{NativePty, Pty, PtySpec};
#[cfg(target_os = "windows")]
use noriba_render::Bounds;
#[cfg(target_os = "windows")]
use noriba_render::d2d::D2dBackend;
use noriba_render::{GridPainter, RenderBackend};
use noriba_terminal::{CursorStyle, TerminalDefaults};
#[cfg(target_os = "windows")]
use windows::Win32::Foundation::HWND;

use crate::animation::AnimationState;
use crate::crash::CrashConfig;
use crate::crash::action_history::ActionHistoryRing;
use crate::crash::state_hook::StateSnapshotSource;
use crate::hit_test::HitTestMap;
use crate::session::Session;
use crate::state::app_state::{AppState, ToastItem};
use crate::state::ids::TerminalId;
use crate::state::project::{TerminalSpec, TerminalStatus};
use crate::state::session_status::SessionStatus;
use crate::state::shell_choice::{ShellChoice, ShellInit, shell_display_name};
use crate::state::window_state::PowerSource;
#[cfg(target_os = "windows")]
use crate::widget_tree::build::build_widget_tree;
#[cfg(target_os = "windows")]
use crate::window::Window;

#[cfg(target_os = "windows")]
use super::render::{apply_running_badges, draw_scene, viewport_rect_for};
use super::{App, AppError};

/// v0.4.8: read-only snapshot of `App` state shared with the panic hook /
/// SEH filter via `crash::state_hook::register`. Captured once at
/// `App::new` time (opt-in only) — sessions/settings changes made after
/// startup are NOT reflected, except for `action_history`, which is a
/// shared `Arc<ActionHistoryRing>` still being pushed to live by
/// `App`'s own copy. This is a documented v0.4.8 MVP limitation, not a
/// bug: a crashing process's state at startup is still far more useful
/// for postmortem triage than no state at all.
pub(crate) struct AppSharedState {
    inner: Mutex<AppSnapshotInner>,
}

struct AppSnapshotInner {
    sessions_meta: Vec<SessionMeta>,
    action_history: Arc<ActionHistoryRing>,
    output_tails: HashMap<TerminalId, Arc<Mutex<VecDeque<String>>>>,
    workspace_summary: WorkspaceSummary,
    settings_summary: SettingsSummary,
}

#[derive(Clone)]
struct SessionMeta {
    session_id: String,
    name: String,
    shell: String,
    status: String,
    project_id: String,
}

impl AppSharedState {
    pub(crate) fn new(app: &App) -> Self {
        let mut sessions_meta = Vec::new();
        let mut output_tails = HashMap::new();
        for project in &app.state.projects {
            let project_id = project.id.into_uuid().to_string();
            for spec in &project.terminals {
                let session = app.sessions.get(&spec.id);
                let status = match spec.status {
                    TerminalStatus::Dead { .. } => "Dead".to_string(),
                    TerminalStatus::Alive => match session.map(|s| s.status()) {
                        Some(SessionStatus::Running { .. }) => "Running".to_string(),
                        Some(SessionStatus::Idle) => "Idle".to_string(),
                        Some(SessionStatus::Finished { .. }) => "Finished".to_string(),
                        Some(SessionStatus::Unknown) | None => "Unknown".to_string(),
                    },
                };
                sessions_meta.push(SessionMeta {
                    session_id: spec.id.into_uuid().to_string(),
                    name: spec.display_name(),
                    shell: shell_display_name(&spec.shell),
                    status,
                    project_id: project_id.clone(),
                });
                if let Some(tail) = session.and_then(|s| s.output_tail.clone()) {
                    output_tails.insert(spec.id, tail);
                }
            }
        }

        let project_names: Vec<String> =
            app.state.projects.iter().map(|p| p.name.clone()).collect();
        let cwd_hashes: Vec<String> = app
            .state
            .projects
            .iter()
            .flat_map(|p| p.terminals.iter())
            .filter_map(|t| t.cwd.as_ref())
            // v0.4.8: full SHA-256 hashing would pull in a new `sha2`
            // dependency, which is out of scope for this feature — the
            // cwd's byte length is used as a privacy-safe stand-in
            // fingerprint instead (spec §3.1 asks only for a non-leaking
            // signal, not cryptographic hashing).
            .map(|cwd| format!("len={}", cwd.as_os_str().len()))
            .collect();

        let workspace_summary = WorkspaceSummary {
            project_names,
            cwd_hashes,
            active_project: app.state.active_project.map(|p| p.into_uuid().to_string()),
        };

        let settings_summary = SettingsSummary {
            font_family: app.settings.terminal.font.family.clone(),
            font_size: app.settings.terminal.font.size,
            cursor_style: format!("{:?}", app.settings.terminal.cursor.style),
            color_scheme: app.settings.terminal.color_scheme.clone(),
            bell_style: format!("{:?}", app.settings.terminal.bell),
        };

        Self {
            inner: Mutex::new(AppSnapshotInner {
                sessions_meta,
                action_history: app.action_history.clone(),
                output_tails,
                workspace_summary,
                settings_summary,
            }),
        }
    }
}

impl StateSnapshotSource for AppSharedState {
    fn snapshot(&self, cfg: &CrashConfig) -> StateSnapshot {
        // Poison-tolerant: this runs from a panic hook, so a lock poisoned
        // by the very panic being handled (e.g. a prior panic while holding
        // `output_tails`' lock) must not re-panic and abort the process
        // (v0.4.8 final review, I2).
        let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        StateSnapshot {
            project_count: inner.workspace_summary.project_names.len(),
            session_count: inner.sessions_meta.len(),
            sessions: inner
                .sessions_meta
                .iter()
                .map(|m| SessionSnapshot {
                    session_id: m.session_id.clone(),
                    name: m.name.clone(),
                    shell: m.shell.clone(),
                    status: m.status.clone(),
                    project_id: m.project_id.clone(),
                })
                .collect(),
            pty_output_tails: if cfg.include_pty_output {
                inner
                    .output_tails
                    .iter()
                    .map(|(tid, buf)| {
                        (
                            tid.into_uuid().to_string(),
                            buf.lock()
                                .unwrap_or_else(|p| p.into_inner())
                                .iter()
                                .cloned()
                                .collect(),
                        )
                    })
                    .collect()
            } else {
                HashMap::new()
            },
            action_history: if cfg.include_action_history {
                inner.action_history.drain_snapshot()
            } else {
                Vec::new()
            },
            workspace_summary: inner.workspace_summary.clone(),
            settings_summary: inner.settings_summary.clone(),
        }
    }
}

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

/// Spawn a PTY-backed `Session` for `pty_spec`, wired to post wake notifications
/// to the caller-supplied `wake` function on every output chunk / exit.
pub(super) fn spawn_session(
    pty_spec: PtySpec,
    init: ShellInit,
    wake: Option<noriba_pty::WakeFn>,
    cols: u16,
    rows: u16,
    defaults: TerminalDefaults,
    include_pty_output: bool,
) -> Result<Session, AppError> {
    let mut pty = NativePty::spawn_with_wake(pty_spec, wake)?;
    if let ShellInit::SendBytes(bytes) = init {
        // Best-effort: shell may not be ready to read for a few ms after
        // spawn; portable-pty buffers writes so the bytes reach stdin once
        // the master pipe drains. A write failure here isn't fatal — the
        // shell still works, cwd tracking just doesn't fire for it.
        if let Err(e) = pty.write(&bytes) {
            tracing::warn!(target: "noriba", "cwd hook install failed: {e:?}");
        }
    }
    let mut session = Session::with_defaults(Box::new(pty), cols, rows, defaults);
    // v0.4.8: checked once at spawn time — settings.crash_diagnostics
    // .include_pty_output toggled at runtime does NOT retroactively enable
    // the tail for sessions already spawned (documented limitation).
    if include_pty_output {
        session.enable_output_tail();
    }
    Ok(session)
}

/// Rebuild every persisted project/terminal from a loaded workspace,
/// spawning a PTY session for each `TerminalSpec` in
/// `project.terminals[]` order (spec §6.2). A terminal whose shell fails
/// to spawn (e.g. a WSL distro that was uninstalled since last run) is
/// logged and dropped from `AppState` rather than aborting the whole
/// restore — `initial_dirty` (the returned `bool`) tells `App::new`
/// whether to persist that pruned state right away.
fn restore_from_workspace(
    ws: WorkspaceState,
    wake: Option<noriba_pty::WakeFn>,
    cols: u16,
    rows: u16,
    defaults: TerminalDefaults,
    integration_enabled: bool,
    include_pty_output: bool,
) -> Result<(AppState, HashMap<TerminalId, Session>, bool), AppError> {
    let mut state = AppState::from_workspace(&ws);
    let mut sessions = HashMap::new();

    // Collect failed spec ids and remove them after the walk — mutating
    // `state.projects` while iterating it above is awkward.
    let mut failed: Vec<TerminalId> = Vec::new();
    for project in &state.projects {
        for spec in &project.terminals {
            let (pty_spec, init) = pty_spec_for(spec, cols, rows, integration_enabled);
            match spawn_session(
                pty_spec,
                init,
                wake.clone(),
                cols,
                rows,
                defaults,
                include_pty_output,
            ) {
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
#[allow(clippy::too_many_arguments)]
fn first_run(
    cli_shell: Option<ShellChoice>,
    config: &Config,
    wake: Option<noriba_pty::WakeFn>,
    cols: u16,
    rows: u16,
    defaults: TerminalDefaults,
    integration_enabled: bool,
    include_pty_output: bool,
) -> Result<(AppState, HashMap<TerminalId, Session>, bool), AppError> {
    let (mut state, pid) = AppState::seeded();
    let shell = cli_shell.unwrap_or_else(|| ShellChoice::from_config(config));
    let (pty_spec, init) = shell.to_pty_spec(cols, rows, None, integration_enabled);
    let spec = TerminalSpec::plant(shell, pty_spec.cwd.clone());
    let session = spawn_session(
        pty_spec,
        init,
        wake,
        cols,
        rows,
        defaults,
        include_pty_output,
    )?;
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
    #[cfg(target_os = "windows")]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        hwnd: HWND,
        config: &Config,
        dpi_scale: f32,
        workspace: Option<WorkspaceState>,
        cli_shell: Option<ShellChoice>,
        settings: SettingsState,
        cli: crate::cli::Cli,
        previous_crashes: Vec<crate::crash::PreviousCrash>,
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
        let mut backend = D2dBackend::new(hwnd, initial_w, initial_h, dpi_scale)?;
        let font_cfg = FontConfig {
            family: settings.terminal.font.family.clone(),
            size: settings.terminal.font.size,
        };
        let theme_cfg =
            noriba_config::color_scheme::find_color_scheme(&settings.terminal.color_scheme)
                .map(|s| s.to_theme_config())
                .unwrap_or(config.theme);
        let painter = GridPainter::new(&*backend.font_loader(), &font_cfg, &theme_cfg, dpi_scale)?;
        let shadows = crate::shadows::bake_all(&mut backend)?;
        let fonts = UiFonts::new(backend.font_loader())?;
        let palette = Palette::mint_and_sky_studio_light();

        // HWND wraps a raw pointer that is not `Send`, but the numeric handle
        // value itself is thread-safe to pass to `PostMessage`. Squash it to
        // `isize` for the move and reconstitute it inside the closure.
        let hwnd_raw = hwnd.0 as isize;
        let wake = Window::from_hwnd(hwnd).make_wake_fn();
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
        let include_pty_output = settings.crash_diagnostics.include_pty_output;
        let (mut state, sessions, initial_dirty) = match workspace {
            Some(ws) => restore_from_workspace(
                ws,
                Some(wake.clone()),
                cols,
                rows,
                defaults,
                integration_enabled,
                include_pty_output,
            )?,
            None => first_run(
                cli_shell,
                config,
                Some(wake.clone()),
                cols,
                rows,
                defaults,
                integration_enabled,
                include_pty_output,
            )?,
        };
        // Task 18: preselect the ShellPicker with whatever shell was last
        // spawned, persisted independently of the per-workspace layout.
        state.last_spawned_shell =
            crate::state::persist::restore_last_spawned_shell(settings.last_spawned_shell.as_ref());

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

        let mut app = Self {
            sessions,
            state,
            backend,
            painter,
            wake_fn: Some(wake),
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
            state_hook_keeper: None,
            action_history: Arc::new(ActionHistoryRing::new()),
        };
        if initial_dirty {
            app.mark_dirty();
        }

        // v0.4.7: baseline power probe + initial blink park decision.
        // WM_POWERBROADCAST only fires on transitions, so we sample the
        // current state here so the spinner tick interval is correct
        // even before the user unplugs / plugs in.
        app.set_power_source(Window::query_power_source());
        app.refresh_blink_tick_awake();

        // v0.4.8: enable the action-history ring only when opted into —
        // `push` no-ops behind an atomic check otherwise, but this keeps
        // the hot path from even reaching that check.
        let crash_cfg = &app.settings.crash_diagnostics;
        if crash_cfg.include_action_history {
            app.action_history.set_enabled(true);
        }

        // v0.4.8: register the process-wide state snapshot hook only when
        // at least one opt-in diagnostic is enabled — `AppSharedState`
        // captures a snapshot of `app` right here, after every field above
        // has been populated.
        if crash_cfg.include_pty_output || crash_cfg.include_action_history {
            let shared = Arc::new(AppSharedState::new(&app));
            let dyn_shared: Arc<dyn StateSnapshotSource> = shared.clone();
            crate::crash::state_hook::register(&dyn_shared);
            app.state_hook_keeper = Some(shared);
        }

        // v0.4.8: surface crash reports detected since the previous launch
        // as startup toasts. `state.toasts` is guaranteed empty here (v0.4.2
        // SessionCrash toasts only ever get pushed from the render loop), so
        // the existing 3-item cap in `push_toast` never has to evict one of
        // these in favor of a duplicate.
        let reports_dir = crate::crash::default_reports_dir();
        for crash in previous_crashes.into_iter().take(3) {
            app.state.push_toast(ToastItem::StartupCrash {
                report_filename: crash.report_filename,
                summary: crash.summary,
                reports_dir: reports_dir.clone(),
            });
        }

        Ok(app)
    }

    /// Construct an `App` on macOS backed by `MetalBackend` and an AppKit wake callback.
    #[cfg(target_os = "macos")]
    #[allow(clippy::too_many_arguments)]
    pub fn new_macos(
        mut backend: noriba_render::metal::MetalBackend,
        wake_fn: noriba_pty::WakeFn,
        config: &Config,
        dpi_scale: f32,
        workspace: Option<WorkspaceState>,
        cli_shell: Option<ShellChoice>,
        settings: SettingsState,
        cli: crate::cli::Cli,
        previous_crashes: Vec<crate::crash::PreviousCrash>,
    ) -> Result<Self, AppError> {
        let cols = config.grid.cols.max(1);
        let rows = config.grid.rows.max(1);
        let dpi_scale = dpi_scale.max(0.1);

        let font_cfg = FontConfig {
            family: settings.terminal.font.family.clone(),
            size: settings.terminal.font.size,
        };
        let theme_cfg =
            noriba_config::color_scheme::find_color_scheme(&settings.terminal.color_scheme)
                .map(|s| s.to_theme_config())
                .unwrap_or(config.theme);
        let painter = GridPainter::new(&*backend.font_loader(), &font_cfg, &theme_cfg, dpi_scale)?;
        let shadows = crate::shadows::bake_all(&mut backend)?;
        let fonts = UiFonts::new(backend.font_loader())?;
        let palette = Palette::mint_and_sky_studio_light();

        let hwnd_raw = 0isize;
        let cursor_style: CursorStyle = settings.terminal.cursor.style.into();
        let cursor_blinking = settings.terminal.cursor.blinking;
        let defaults = TerminalDefaults {
            cursor_style,
            cursor_blinking,
            scrollback_lines: config.scrollback.lines,
        };

        let integration_enabled = crate::cli::compose_integration_enabled(
            settings.shell_integration.enabled,
            cli.no_shell_integration,
        );

        let include_pty_output = settings.crash_diagnostics.include_pty_output;
        let (mut state, sessions, initial_dirty) = match workspace {
            Some(ws) => restore_from_workspace(
                ws,
                Some(wake_fn.clone()),
                cols,
                rows,
                defaults,
                integration_enabled,
                include_pty_output,
            )?,
            None => first_run(
                cli_shell,
                config,
                Some(wake_fn.clone()),
                cols,
                rows,
                defaults,
                integration_enabled,
                include_pty_output,
            )?,
        };
        state.last_spawned_shell =
            crate::state::persist::restore_last_spawned_shell(settings.last_spawned_shell.as_ref());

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

        let mut app = Self {
            sessions,
            state,
            backend,
            painter,
            wake_fn: Some(wake_fn),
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
            state_hook_keeper: None,
            action_history: Arc::new(ActionHistoryRing::new()),
        };
        if initial_dirty {
            app.mark_dirty();
        }

        app.refresh_blink_tick_awake();

        let crash_cfg = &app.settings.crash_diagnostics;
        if crash_cfg.include_action_history {
            app.action_history.set_enabled(true);
        }

        if crash_cfg.include_pty_output || crash_cfg.include_action_history {
            let shared = Arc::new(AppSharedState::new(&app));
            let dyn_shared: Arc<dyn StateSnapshotSource> = shared.clone();
            crate::crash::state_hook::register(&dyn_shared);
            app.state_hook_keeper = Some(shared);
        }

        let reports_dir = crate::crash::default_reports_dir();
        for crash in previous_crashes.into_iter().take(3) {
            app.state.push_toast(ToastItem::StartupCrash {
                report_filename: crash.report_filename,
                summary: crash.summary,
                reports_dir: reports_dir.clone(),
            });
        }

        Ok(app)
    }

    /// Test helper: construct an `App` with a hidden window, headless Direct2D/DirectWrite on Windows,
    /// or headless MetalBackend on macOS, and no child processes, for integration testing shortcut and modal dispatch.
    #[doc(hidden)]
    pub fn new_test_app() -> Result<Self, AppError> {
        Self::new_test_app_with_settings(SettingsState::default())
    }

    /// Test helper: construct an `App` with pre-populated settings state on Windows.
    #[cfg(target_os = "windows")]
    #[doc(hidden)]
    pub fn new_test_app_with_settings(settings: SettingsState) -> Result<Self, AppError> {
        let hwnd = Window::create_test()
            .map_err(|e| AppError::Render(noriba_render::RenderError::Hr(e.to_string())))?
            .hwnd();

        let dpi_scale = 1.0;
        let mut backend = D2dBackend::new(hwnd, 800, 600, dpi_scale)?;
        let font_cfg = noriba_config::FontConfig {
            family: settings.terminal.font.family.clone(),
            size: settings.terminal.font.size,
        };
        let theme_cfg =
            noriba_config::color_scheme::find_color_scheme(&settings.terminal.color_scheme)
                .map(|s| s.to_theme_config())
                .unwrap_or_default();
        let painter = GridPainter::new(&*backend.font_loader(), &font_cfg, &theme_cfg, dpi_scale)?;
        let shadows = crate::shadows::bake_all(&mut backend)?;
        let fonts = UiFonts::new(backend.font_loader())?;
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
            backend,
            painter,
            wake_fn: None,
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
            state_hook_keeper: None,
            action_history: Arc::new(ActionHistoryRing::new()),
        })
    }

    /// Test helper: construct an `App` with pre-populated settings state on macOS.
    #[cfg(target_os = "macos")]
    #[doc(hidden)]
    pub fn new_test_app_with_settings(settings: SettingsState) -> Result<Self, AppError> {
        let layer = objc2_quartz_core::CAMetalLayer::new();
        let mut backend = noriba_render::metal::MetalBackend::new(layer)?;
        backend.resize(800, 600)?;

        let dpi_scale = 1.0;
        let font_cfg = noriba_config::FontConfig {
            family: settings.terminal.font.family.clone(),
            size: settings.terminal.font.size,
        };
        let theme_cfg =
            noriba_config::color_scheme::find_color_scheme(&settings.terminal.color_scheme)
                .map(|s| s.to_theme_config())
                .unwrap_or_default();
        let painter = GridPainter::new(&*backend.font_loader(), &font_cfg, &theme_cfg, dpi_scale)?;
        let shadows = crate::shadows::bake_all(&mut backend)?;
        let fonts = UiFonts::new(backend.font_loader())?;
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
            backend,
            painter,
            wake_fn: None,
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
            hwnd_raw: 0,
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
            state_hook_keeper: None,
            action_history: Arc::new(ActionHistoryRing::new()),
        })
    }

    /// v0.4.7: composite predicate deciding whether the blink thread
    /// should be awake. All five conditions AND-composed; any false = park.
    /// Exposed as `#[doc(hidden)] pub` for test access; internal callers use
    /// this via `refresh_blink_tick_awake`.
    #[doc(hidden)]
    pub fn should_blink_tick(&self) -> bool {
        self.cursor_blinking
            && self.state.window_state.focused
            && !self.state.window_state.minimized
            && self.state.modal_stack.is_empty()
            && self.state.active_terminal.is_some()
    }

    /// v0.4.7: compute `should_blink_tick` and drive the blink thread.
    /// Called from every AppState mutation that could flip the predicate.
    pub fn refresh_blink_tick_awake(&self) {
        #[cfg(target_os = "windows")]
        crate::platform::windows::set_blink_tick_awake(self.should_blink_tick());
        #[cfg(target_os = "macos")]
        crate::platform::macos::timer::set_blink_tick_awake(self.should_blink_tick());
    }

    /// v0.4.7: apply a focus change from WM_ACTIVATE. Idempotent — a
    /// repeated call with the same value is a no-op (no condvar touch,
    /// no invalidate). Non-Windows builds behave identically for tests.
    pub fn set_window_focus(&mut self, focused: bool) {
        if self.state.window_state.focused == focused {
            return;
        }
        self.state.window_state.focused = focused;
        self.refresh_blink_tick_awake();
        // Cursor visual (filled ↔ hollow) changes with focus, so redraw.
        self.invalidate();
    }

    /// v0.4.7: apply a minimize / restore change from WM_SIZE. Idempotent
    /// on both edges — SIZE_RESTORED fires on any resize, so the "already
    /// restored" case MUST be a no-op (Review Focus #2). Restore path
    /// calls `invalidate()` so the first visible frame paints promptly;
    /// minimize path does not (a paint would be wasted work).
    pub fn set_window_minimized(&mut self, minimized: bool) {
        if self.state.window_state.minimized == minimized {
            return;
        }
        self.state.window_state.minimized = minimized;
        self.refresh_blink_tick_awake();
        if !minimized {
            self.invalidate();
        }
    }

    /// v0.4.7: apply a power-source change from WM_POWERBROADCAST or the
    /// App::new startup probe. No `refresh_blink_tick_awake` — blink rate
    /// is power-independent (spec §1.2). `spinner_tick_interval_ms`
    /// reads this fresh at each render, no cache invalidation needed.
    pub fn set_power_source(&mut self, src: PowerSource) {
        self.state.window_state.power_source = src;
    }

    /// v0.4.7: spinner tick interval for the v0.4.6 Running-elapsed
    /// counter. Foreground OR AC OR opt-out → 66 ms (v0.4.6 baseline);
    /// non-foreground AND DC AND opt-in → 500 ms.
    pub fn spinner_tick_interval_ms(&self) -> u64 {
        let bg = !self.state.window_state.focused;
        let dc = matches!(self.state.window_state.power_source, PowerSource::Battery);
        let defer = self.settings.power.battery_defer_background_ticks;
        if bg && dc && defer { 500 } else { 66 }
    }

    /// Test-only: expose `SettingsState` immutably.
    #[doc(hidden)]
    pub fn settings(&self) -> &SettingsState {
        &self.settings
    }

    /// Test-only: mutable access to the app state for snapshot scenes.
    #[doc(hidden)]
    pub fn test_state_mut(&mut self) -> &mut AppState {
        &mut self.state
    }

    /// Test-only: drain every session's pending PTY bytes into its
    /// `Terminal` (the `session.pump()` step of `render`'s Phase A)
    /// without running any of Phase A's other side effects.
    #[doc(hidden)]
    pub fn test_pump_all_sessions(&mut self) {
        for session in self.sessions.values_mut() {
            session.pump();
        }
    }

    /// Test-only: build the widget tree for a `width_px × height_px`
    /// surface at `scale` and draw it offscreen through `draw_scene`,
    /// returning BGRA pixels and the median BeginDraw..EndDraw time of 20
    /// runs. The painter's snapping DPI is switched to `scale` for the
    /// duration and restored afterwards; the device context's target and
    /// DPI are restored to the swap chain's by `D2dBackend::render_offscreen`.
    #[cfg(target_os = "windows")]
    #[doc(hidden)]
    pub fn test_render_offscreen(
        &mut self,
        width_px: u32,
        height_px: u32,
        scale: f32,
        now: Instant,
        update_clip: Option<Rect>,
    ) -> Result<(Vec<u8>, Duration), AppError> {
        let prior_dpi = self.dpi_scale;
        self.painter.set_dpi(scale);
        let viewport = viewport_rect_for((width_px, height_px), scale);
        let mut tree = build_widget_tree(&mut self.state, viewport, self.painter.cell_size());
        apply_running_badges(&mut tree, &self.sessions);
        self.resize_all_project_sessions_to_layout(&tree);

        let clip = update_clip.map(|r| Bounds {
            left: r.x,
            top: r.y,
            right: r.x + r.width,
            bottom: r.y + r.height,
        });
        let (backend, mut inputs) = self.split_for_draw();
        let result = backend.render_offscreen(width_px, height_px, scale, |canvas| {
            draw_scene(canvas, &tree, inputs.reborrow(), now, clip, None);
        });
        self.painter.set_dpi(prior_dpi);
        Ok(result?)
    }

    /// Test-only: fabricate a `TerminalId`, insert into the seeded General
    /// project, and mark it active. Does NOT spawn a real session.
    #[doc(hidden)]
    pub fn test_seed_active_terminal(&mut self) -> TerminalId {
        let tid = TerminalId::new();
        let pid = self
            .state
            .active_project
            .expect("test_seed: seeded project");
        if let Some(project) = self.state.projects.iter_mut().find(|p| p.id == pid) {
            project.terminals.push(TerminalSpec::plant(
                ShellChoice::from_config(&Config::default()),
                None,
            ));
            let last = project.terminals.last_mut().unwrap();
            last.id = tid;
        }
        self.state.active_terminal = Some(tid);
        tid
    }

    /// Test-only: flip `cursor_blinking` without touching a `Session`.
    #[doc(hidden)]
    pub fn test_set_cursor_blinking(&mut self, blinking: bool) {
        self.cursor_blinking = blinking;
    }

    /// Test-only: close the given terminal at AppState level (does not
    /// touch `self.sessions` — for predicate testing only).
    #[doc(hidden)]
    pub fn test_close_terminal(&mut self, tid: TerminalId) {
        self.state.close_terminal(tid);
    }

    /// Test-only: push a dummy modal for predicate testing (does not go
    /// through `App::push_modal`'s focus bookkeeping).
    #[doc(hidden)]
    pub fn test_push_dummy_modal(&mut self) {
        self.state
            .modal_stack
            .push(crate::state::modal::Modal::exit_app(0));
    }

    /// Test-only: pop the top modal.
    #[doc(hidden)]
    pub fn test_pop_modal(&mut self) {
        self.state.modal_stack.pop();
    }

    /// Test-only: expose the backend's Present counter.
    #[doc(hidden)]
    pub fn test_present_count(&self) -> u64 {
        self.backend.present_count()
    }

    /// Test-only: seed a Session backed by a `FakePty` pre-loaded with
    /// `pending`, insert it, and mark it active. `session.pump()` (Phase A
    /// of `App::render`) will drain `pending` into the session's `Terminal`.
    #[doc(hidden)]
    pub fn test_seed_fake_session_with_pending_bytes(
        &mut self,
        pending: &[u8],
    ) -> crate::state::ids::TerminalId {
        let tid = self.test_seed_active_terminal();
        let (session, fake) = crate::session::session_with_fake(80, 24);
        fake.lock().expect("fake pty lock").push_incoming(pending);
        self.sessions.insert(tid, session);
        tid
    }

    /// Test-only: capture the active terminal's visible screen text as a
    /// String, one row per line.
    #[doc(hidden)]
    pub fn test_session_visible_text(&self, tid: crate::state::ids::TerminalId) -> String {
        let session = self
            .sessions
            .get(&tid)
            .expect("test_session_visible_text: tid");
        let terminal = session.terminal();
        let cols = terminal.cols();
        let rows = terminal.viewport_rows();
        let mut out = String::new();
        for row in 0..rows {
            for col in 0..cols {
                out.push(terminal.cell_at(row, col).ch);
            }
            out.push('\n');
        }
        out
    }
}
