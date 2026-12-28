//! `App` construction (D20): `App::from_parts` holds the shared body;
//! `App::new` (real Win32 window), `App::new_macos` (AppKit/Metal), and
//! the `new_test_app`/`new_test_app_with_settings` headless test
//! constructors are thin platform-specific wrappers that build only the
//! backend, `Window`, and wake closure before handing off. Also hosts the
//! free functions that seed the very first frame's sessions — restoring a
//! persisted workspace or seeding a fresh "General" project when none
//! exists.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use noriba_config::settings::SettingsState;
use noriba_config::workspace::WorkspaceState;
use noriba_config::{Config, FontConfig};
use noriba_gallery::tokens::Palette;
use noriba_gallery::ui_fonts::UiFonts;
#[cfg(target_os = "windows")]
use noriba_render::d2d::D2dBackend;
use noriba_render::{GridPainter, RenderBackend};
use noriba_terminal::{CursorStyle, TerminalDefaults};
#[cfg(target_os = "windows")]
use windows::Win32::Foundation::HWND;

use crate::animation::AnimationState;
use crate::crash::action_history::ActionHistoryRing;
use crate::crash::state_hook::StateSnapshotSource;
use crate::hit_test::HitTestMap;
use crate::platform::Window;
use crate::state::shell_choice::ShellChoice;

use super::{App, AppError, PlatformBackend};

mod boot_issue;
mod boot_spawn;
mod shared_state;
mod test_support;
mod test_support_modal;
mod window_state;

pub(super) use boot_spawn::spawn_session;
use boot_spawn::{first_run, restore_from_workspace};
pub(crate) use shared_state::AppSharedState;
#[cfg(target_os = "macos")]
pub use test_support::TestBoot;

/// Where `App::from_parts` persists the workspace/settings snapshots.
/// `Enabled` spawns both background save threads; `Disabled` spawns
/// neither.
///
/// Production startup always passes `Enabled` with the user's real
/// files (`app::boot::BootPaths::user_default().persistence()`): `App::new`
/// on Windows and, since v0.5.0-mac.4 (D2), `run_app` on macOS. The
/// headless test constructors always use `Disabled`, and any other test
/// that builds an `App` must either pass `Disabled` or point `Enabled` at
/// a temporary directory — tests never write the real `config_dir()`.
///
/// (mac.3 used `Option<(PathBuf, PathBuf)>` here because an `Enabled`
/// variant built only by the Windows `App::new` would have been dead code
/// on macOS; with macOS persisting too, that condition no longer holds.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Persistence {
    Enabled {
        workspace: std::path::PathBuf,
        settings: std::path::PathBuf,
    },
    Disabled,
}

/// The defaults every terminal of this app starts from. `app_version` is
/// this crate's version, so XTVERSION reports the noriba release (#7).
pub(crate) fn terminal_defaults(
    cursor_style: CursorStyle,
    cursor_blinking: bool,
    scrollback_lines: usize,
) -> TerminalDefaults {
    TerminalDefaults {
        cursor_style,
        cursor_blinking,
        scrollback_lines,
        app_version: Some(env!("CARGO_PKG_VERSION")),
    }
}

/// Everything a platform-specific constructor (`App::new`, `App::new_macos`,
/// the headless test constructors) must build itself before handing off to
/// the shared `App::from_parts` body (D20): the render backend, the
/// `Window` handle, and the wake closure. Every other field is derived
/// from `config`/`settings`/`workspace`/`cli` inside `from_parts`.
pub(crate) struct AppParts {
    pub backend: PlatformBackend,
    pub window: Window,
    pub wake_fn: Option<noriba_pty::WakeFn>,
    pub config: Config,
    pub dpi_scale: f32,
    pub workspace: Option<WorkspaceState>,
    pub cli_shell: Option<ShellChoice>,
    pub settings: SettingsState,
    pub cli: crate::cli::Cli,
    pub previous_crashes: Vec<crate::crash::PreviousCrash>,
    pub persistence: Persistence,
    /// Shell-integration hook dir already written by the caller
    /// (`shell_integration::install_hook_files`), or `None`.
    pub hook_dir: Option<PathBuf>,
    /// v0.5.0-mac.6: `LANG` for login shells (`App::lang`).
    pub lang: Option<String>,
    /// v0.5.0: the `noriba-cli` IPC server, started before the App so shells
    /// spawned during boot already see its endpoint.
    pub viewer_ipc: Option<crate::viewer::ipc::IpcServer>,
    /// v0.5.0 plan 2: the WebView2 user data folder (Windows); `None`
    /// leaves the viewer without a WebView (tests, macOS).
    pub webview_data_dir: Option<PathBuf>,
    /// v0.5.0 plan 3: create the viewer WKWebView (macOS; the Windows
    /// branch uses `webview_data_dir` instead). `false` for tests that do
    /// not ask for it.
    pub viewer_webview: bool,
    /// #332: the OS credential store the passcodes live in (a `FakeStore`
    /// in tests).
    pub passcode_store: Box<dyn crate::passcode_store::PasscodeStore>,
    /// #359: probes which shells this PC has (a FakeProbe in tests).
    pub shell_probe: Box<dyn crate::shell_probe::ShellProbe>,
    /// #375: what the named-peer service resolves, binds and answers with (inert in tests).
    pub named_seams: crate::messaging::named::NamedSeams,
}

impl App {
    /// Shared constructor body (D20): platform wrappers build only the
    /// backend, the `Window` handle and the wake closure; everything else
    /// — grid sizing, painter/shadows/fonts, workspace restore vs.
    /// first-run seeding, animation seeding, persistence, and the
    /// v0.4.8 crash-diagnostics wiring — lives here so it cannot drift
    /// between platforms.
    fn from_parts(parts: AppParts) -> Result<Self, AppError> {
        let AppParts {
            mut backend,
            window,
            wake_fn,
            config,
            dpi_scale,
            workspace,
            cli_shell,
            settings,
            cli,
            previous_crashes,
            persistence,
            hook_dir,
            lang,
            viewer_ipc,
            webview_data_dir,
            viewer_webview,
            passcode_store,
            shell_probe,
            named_seams,
        } = parts;

        let cols = config.grid.cols.max(1);
        let rows = config.grid.rows.max(1);

        // Clamp once here so the value `App` stores is exactly the one
        // the surface and painter were built with. Both clamp defensively
        // too, but `present_scale` reads the stored copy, so it has to be
        // the same number.
        let dpi_scale = dpi_scale.max(0.1);
        // Rev.2 C4: retarget the backend's own DPI to match — without
        // this, `present_scale()` (which just reads `self.dpi_scale`)
        // could disagree with what the backend actually renders at.
        backend.set_dpi(dpi_scale)?;

        let font_cfg = FontConfig {
            family: settings.terminal.font.family.clone(),
            size: settings.terminal.font.size,
        };
        let theme_cfg =
            noriba_config::color_scheme::find_color_scheme(&settings.terminal.color_scheme)
                .map(|s| s.to_theme_config())
                .unwrap_or(config.theme);
        let painter = GridPainter::new(&*backend.font_loader(), &font_cfg, &theme_cfg, dpi_scale)?;
        let os_apps_use_dark = window.os_apps_use_dark();
        let app_theme = settings.appearance.app_theme();
        let concrete_mode = app_theme.mode.resolve(os_apps_use_dark);
        let palette = Palette::for_concrete_theme(app_theme.concept, concrete_mode);
        let shadows = crate::shadows::bake_all(&mut backend, &palette)?;
        let fonts = UiFonts::new(backend.font_loader())?;

        let cursor_style: CursorStyle = settings.terminal.cursor.style.into();
        let cursor_blinking = settings.terminal.cursor.blinking;
        let defaults = terminal_defaults(cursor_style, cursor_blinking, config.scrollback.lines);

        // v0.4.6: AND-compose settings.toml's `[shell_integration] enabled`
        // with `--no-shell-integration` — either mechanism can opt out.
        let integration_enabled = crate::cli::compose_integration_enabled(
            settings.shell_integration.enabled,
            cli.no_shell_integration,
        );

        // Restore every persisted project/terminal, or seed a single
        // default project + one CLI-specified terminal when no workspace
        // exists yet (spec §6).
        let include_pty_output = settings.crash_diagnostics.include_pty_output;
        // v0.5.0: every shell, including the ones started right here, gets
        // the viewer environment when the IPC server is up.
        let viewer_env = viewer_ipc
            .as_ref()
            .map(|s| crate::viewer::session_env::SessionEnvBase::for_this_process(s.endpoint()));
        // #359: sessions start through one closure so the boot functions can
        // be driven by a stub in tests.
        let mut spawn = |pty_spec, init| {
            spawn_session(
                pty_spec,
                init,
                wake_fn.clone(),
                cols,
                rows,
                defaults,
                include_pty_output,
            )
        };
        let (mut state, sessions, initial_dirty, boot_issues) = match workspace {
            Some(ws) => restore_from_workspace(
                ws,
                &mut spawn,
                cols,
                rows,
                integration_enabled,
                hook_dir.as_deref(),
                lang.as_deref(),
                viewer_env.as_ref(),
            )?,
            None => first_run(
                cli_shell,
                &config,
                &mut spawn,
                cols,
                rows,
                integration_enabled,
                hook_dir.as_deref(),
                lang.as_deref(),
                viewer_env.as_ref(),
            )?,
        };
        // Task 18: preselect the ShellPicker with whatever shell was last
        // spawned, persisted independently of the per-workspace layout.
        state.viewer.width_ratio =
            crate::viewer::state::sanitize_ratio(settings.viewer.width_ratio, 0.5);
        state.viewer.copy_format = match settings.viewer.copy_format {
            noriba_config::settings::PersistedCopyFormat::Quote => {
                noriba_viewer::quote::CopyFormat::Quote
            }
            noriba_config::settings::PersistedCopyFormat::Plain => {
                noriba_viewer::quote::CopyFormat::Plain
            }
        };
        state.last_spawned_shell =
            crate::state::persist::restore_last_spawned_shell(settings.last_spawned_shell.as_ref());

        // Seed the active terminal's accent bar as already fully faded in
        // (a start time far enough in the past that `HoverFade`'s duration
        // has already elapsed) rather than leaving `animations.gradient_bars`
        // empty — otherwise the very first frame would show no bar at all
        // until the user switched terminals once, since `gradient_value`
        // defaults to 0.0 for an id that has never been animated.
        let mut animations = AnimationState::new();
        animations.sidebar_motion = settings.sidebar.motion;
        if let Some(tid) = state.active_terminal {
            animations.start_gradient_in(tid, Instant::now() - Duration::from_millis(1000));
        }

        // #446 prototype: pins live beside workspace.toml.
        if let Persistence::Enabled { workspace, .. } = &persistence {
            state.pins = crate::state::pins::PinHub::load(workspace.with_file_name("pins.json"));
        }

        let (save, settings_save) = match persistence {
            Persistence::Enabled {
                workspace: workspace_path,
                settings: settings_path,
            } => (
                Some(crate::state::persist::SaveHandle::<WorkspaceState>::spawn(
                    workspace_path,
                )),
                Some(crate::state::persist::SaveHandle::<SettingsState>::spawn(
                    settings_path,
                )),
            ),
            Persistence::Disabled => (None, None),
        };

        // #332: every credential store call runs on this thread.
        let passcode_worker = crate::passcode_store::StoreWorker::spawn(
            passcode_store,
            wake_fn
                .clone()
                .unwrap_or_else(|| std::sync::Arc::new(|| {})),
        );

        // #359: every shell probe runs on this thread.
        let shell_probe_worker = crate::shell_probe::ProbeWorker::spawn(
            shell_probe,
            wake_fn
                .clone()
                .unwrap_or_else(|| std::sync::Arc::new(|| {})),
        );

        // #375: one hub for the process; `start` only spawns, and with no peers nothing is resolved or bound.
        let named_hub = crate::messaging::named::NamedHub::new(
            wake_fn
                .clone()
                .unwrap_or_else(|| std::sync::Arc::new(|| {})),
        );
        let named_peers = crate::messaging::named::NamedPeers::start(
            named_hub.clone(),
            // Production sanitized it at load (`plan_boot`); the headless constructors did not.
            (&settings.network.clone().sanitized()).into(),
            named_seams,
        );

        let mut app = Self {
            named_hub,
            named_peers,
            named_states_seen: 0,
            named_rows_override: None,
            named_port_override: None,
            peer_rows_override: None,
            sessions,
            state,
            backend,
            painter,
            wake_fn,
            viewer_loader: None,
            viewer_ipc,
            viewer_page_requests: Vec::new(),
            page_reply_wait: std::time::Duration::from_secs(
                noriba_viewer::protocol::PAGE_REPLY_SECS,
            ),
            messaging: std::collections::HashMap::new(),
            messaging_nets: std::collections::HashMap::new(),
            messaging_epochs: Default::default(),
            policy_notified: Default::default(),
            messaging_mdns: true,
            messaging_test_failure: None,
            passcode_store: passcode_worker,
            shell_probe: shell_probe_worker,
            passcode_seq: std::collections::HashMap::new(),
            messaging_starting: std::collections::HashMap::new(),
            messaging_failed: std::collections::HashMap::new(),
            messaging_sync_start: false,
            viewer_copy_request: 0,
            viewer_declared: None,
            browser_declared: None,
            viewer_watched: std::collections::HashSet::new(),
            viewer_watch_disabled: false,
            link_probes: Vec::new(),
            wsl_distros: Default::default(),
            link_hover_state: Default::default(),
            viewer_last_active: None,
            viewer_env,
            dpi_scale,
            blink: super::blink::BlinkPhase::new(),
            composition: None,
            ime_off_applied: false,
            wheel_accumulator: 0,
            cached_scroll_lines: 3,
            animations,
            shadows,
            shadow_bakes: 0,
            palette,
            os_apps_use_dark,
            fonts,
            last_tree: None,
            rail_drag: None,
            hits: HitTestMap::new(),
            window,
            terminal_defaults: defaults,
            cursor_style,
            cursor_blinking,
            save,
            settings_save,
            settings,
            cached_system_fonts: None,
            bell_flash: None,
            shell_integration_window_override: std::cell::Cell::new(None),
            shell_integration_flash_count: std::cell::Cell::new(0),
            bell_sound_count: std::cell::Cell::new(0),
            frame_stats: super::frame_stats::FrameStats::new(Instant::now()),
            frame_policy: super::frame_policy::FramePolicy::default(),
            frame_deadlines: super::FrameDeadlines::default(),
            device_retry: None,
            seen_device_generation: 0,
            deliveries: Default::default(),
            mirror_last_state: Default::default(),
            mirror_last_screen: Default::default(),
            mirror_wait_epochs: Default::default(),
            mirror_last_kinds: Default::default(),
            mirror_epoch_seq: 0,
            last_wait_text: Default::default(),
            render_epoch: 0,
            preview_cache: Default::default(),
            preview_layers: std::collections::HashMap::new(),
            exit_pending_since: std::collections::HashMap::new(),
            attention_seen: None,
            os_notify: crate::os_notify::OsNotifyPlanner::new(),
            pending_command_starts: Vec::new(),
            pending_startup_crash: false,
            pending_completions: Vec::new(),
            remote_texts: Vec::new(),
            remote_last_wants: Default::default(),
            remote_input_recorder: None,
            remote_seen_recorder: None,
            cli,
            hook_dir,
            home_dir: noriba_dirs::home_dir(),
            lang,
            state_hook_keeper: None,
            action_history: Arc::new(ActionHistoryRing::new()),
            fake_spawns: None,
            pending_notices: Vec::new(),
            fail_next_spawn: None,
            modal_surface_ids: Vec::new(),
            next_modal_surface_id: 1,
            modal_hits: HitTestMap::new(),
            force_inline_modals: false,
            status_item_last: None,
            status_item_tids: Vec::new(),
            status_popup: None,
            status_popup_size: None,
        };
        if app.viewer_ipc.is_some() {
            let wake = app
                .wake_fn
                .clone()
                .unwrap_or_else(|| app.window().make_wake_fn());
            if let Some(server) = &app.viewer_ipc {
                server.set_wake(wake);
            }
        }
        app.note_boot_wsl_distros();
        if initial_dirty {
            app.mark_dirty();
        }

        app.refresh_blink_tick_awake();
        // v0.5.3 / v0.5.37: the title bar follows the theme. Windows' `Window::create`
        // already applied it before the window was shown; asking again is
        // harmless there and is what test windows and macOS act on.
        app.window()
            .set_dark_chrome(concrete_mode == noriba_config::ConcreteThemeMode::Dark);
        // #144: the tray popup's render target shares App's fonts, like the native modals.
        #[cfg(target_os = "windows")]
        app.window()
            .set_status_popup_fonts(app.backend.dwrite_font_loader());
        #[cfg(target_os = "macos")]
        app.window()
            .set_status_popup_fonts(app.backend.coretext_font_loader());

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

        // #213: crash reports detected since the previous launch are
        // announced by one OS notification (posted on the next frame sync).
        app.pending_startup_crash = !previous_crashes.is_empty();

        #[cfg(target_os = "windows")]
        if let Some(dir) = webview_data_dir {
            app.enable_viewer_webview(dir);
            // Real app only (tests give `None`): the browser's own profile.
            if let Some(browser_dir) = crate::browser::browser_data_dir() {
                app.enable_browser_webview(browser_dir);
            }
        }
        #[cfg(target_os = "windows")]
        let _ = viewer_webview;
        #[cfg(target_os = "macos")]
        if viewer_webview {
            app.window().enable_viewer();
        }
        #[cfg(not(target_os = "windows"))]
        let _ = webview_data_dir;

        // #332: load the marked projects' passcodes and migrate plain text ones (async; never deletes).
        app.start_passcode_store();
        // #359: the first look at which shells this PC has.
        app.shell_probe.request();
        // #359: what could not be reopened, in one Notice once no modal is open.
        if let Some(notice) = boot_issue::boot_notice(&boot_issues) {
            app.queue_notice(notice);
        }

        Ok(app)
    }

    /// Construct an `App` on Windows: build the D2D backend + `Window` +
    /// wake closure, run the Windows-only side effects that must happen
    /// before any session spawns inside `from_parts` (the WSL hook files),
    /// then hand off. `set_power_source`'s baseline probe runs after,
    /// since it only refines a predicate `from_parts` already primed via
    /// `refresh_blink_tick_awake` (D20).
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
        viewer_ipc: Option<crate::viewer::ipc::IpcServer>,
    ) -> Result<Self, AppError> {
        let window = Window::from_hwnd(hwnd);
        // The swap chain wants an initial physical size. We ask the OS
        // for the window's current client area rather than pass a 1x1
        // placeholder — the window has already been created by main.rs
        // at some initial size, and matching that avoids a frame of
        // degenerate paint before the first WM_SIZE arrives. Falls back
        // to 1x1 if the query fails, which is what the earlier
        // placeholder did anyway.
        let (initial_w, initial_h) = window.client_size();
        let dpi_scale = dpi_scale.max(0.1);
        let backend = D2dBackend::new(hwnd, initial_w, initial_h, dpi_scale)?;
        let wake = window.make_wake_fn();

        // v0.4.6: AND-compose settings.toml's `[shell_integration] enabled`
        // with `--no-shell-integration` — either mechanism can opt out.
        let integration_enabled = crate::cli::compose_integration_enabled(
            settings.shell_integration.enabled,
            cli.no_shell_integration,
        );

        // v0.4.6 (2026-09-23 revision; v0.5.0-mac.5a shared helper):
        // materialise the WSL hook files under
        // %LOCALAPPDATA%\noriba\shell-integration\ before `from_parts` can
        // spawn any WSL session that needs them. Idempotent. `None` (write
        // failure, logged by the helper) makes WSL sessions fall back to
        // the no-integration launch path (see ShellChoice::Wsl::to_pty_spec).
        let hook_dir = crate::shell_integration::install_hook_files(integration_enabled);

        // v0.5.23 (#124): host sessions on the bundled console host so terminal
        // to client OSC replies (Claude Code's OSC 7501 probe) reach the client.
        // Must run before `from_parts` spawns the first session; a failure
        // keeps the inbox conhost and only logs, and NORIBA_INBOX_CONPTY=1 is
        // the escape hatch for a machine that refuses to run OpenConsole.exe.
        let inbox_requested =
            crate::cli::inbox_conpty_requested(std::env::var_os("NORIBA_INBOX_CONPTY").as_deref());
        let conpty_dir = noriba_config::paths::data_local_dir().map(|d| {
            d.join("noriba")
                .join("conpty")
                .join(noriba_pty::conpty::HOST_VERSION)
        });
        if inbox_requested {
            tracing::info!(
                target: "noriba",
                "ConPTY: NORIBA_INBOX_CONPTY is set, using the inbox conhost"
            );
        } else {
            match conpty_dir.as_deref().map(noriba_pty::conpty::install) {
                Some(Ok(path)) => tracing::info!(
                    target: "noriba",
                    path = %path.display(),
                    "ConPTY: bundled console host"
                ),
                Some(Err(e)) => tracing::warn!(
                    target: "noriba",
                    "ConPTY: bundled console host unavailable, using the inbox conhost: {e}"
                ),
                None => tracing::warn!(
                    target: "noriba",
                    "ConPTY: no local data dir, using the inbox conhost"
                ),
            }
        }

        let mut app = Self::from_parts(AppParts {
            backend,
            window,
            wake_fn: Some(wake),
            config: config.clone(),
            dpi_scale,
            workspace,
            cli_shell,
            settings,
            cli,
            previous_crashes,
            persistence: super::boot::BootPaths::user_default().persistence(),
            hook_dir,
            // Windows shells ignore `LANG`; only login shells use it.
            lang: None,
            viewer_ipc,
            webview_data_dir: crate::viewer::webview_data_dir(),
            viewer_webview: false,
            passcode_store: Box::new(crate::passcode_store::WindowsCredentialStore),
            shell_probe: Box::new(crate::platform::windows::shell_probe::WindowsShellProbe),
            named_seams: crate::messaging::named::production_seams(),
        })?;

        // v0.4.7: baseline power probe + initial blink park decision.
        // WM_POWERBROADCAST only fires on transitions, so we sample the
        // current state here so the ambient tick interval is correct
        // even before the user unplugs / plugs in. Blink rate is
        // power-independent (see `set_power_source`'s doc), so the
        // ordering relative to `from_parts`'s own `refresh_blink_tick_awake`
        // call doesn't matter — this just keeps the probed value fresh.
        app.set_power_source(Window::query_power_source());
        app.refresh_blink_tick_awake();

        Ok(app)
    }

    /// Construct an `App` on macOS backed by `MetalBackend` and an AppKit
    /// wake callback. `persistence` comes from the caller (v0.5.0-mac.4
    /// D2): `run_app` passes the user's real files, tests pass
    /// `Persistence::Disabled` or a `TempDir`.
    /// `hook_dir` is the shell-integration directory `run_app`'s caller
    /// wrote with `shell_integration::install_hook_files` (v0.5.0-mac.5a);
    /// tests pass `None` so they never touch the real Application Support
    /// directory. `lang` is `platform::macos::locale::boot_lang()`
    /// (v0.5.0-mac.6); tests pass `None` or a fixed value. Like `App::new`, samples the power state once
    /// (v0.5.0-mac.5a spec §2-1 / §2-2): the IOKit and NSProcessInfo
    /// observers only report transitions.
    ///
    /// #332: this wires the real `MacKeychainStore`. A test must not give
    /// the app a passcode (or a marker) before swapping in a fake with
    /// `test_use_passcode_store`, or it would reach the user's keychain.
    #[cfg(target_os = "macos")]
    #[allow(clippy::too_many_arguments)]
    pub fn new_macos(
        backend: noriba_render::metal::MetalBackend,
        window: Window,
        wake_fn: noriba_pty::WakeFn,
        config: &Config,
        dpi_scale: f32,
        workspace: Option<WorkspaceState>,
        cli_shell: Option<ShellChoice>,
        settings: SettingsState,
        cli: crate::cli::Cli,
        previous_crashes: Vec<crate::crash::PreviousCrash>,
        persistence: Persistence,
        hook_dir: Option<PathBuf>,
        lang: Option<String>,
        viewer_ipc: Option<crate::viewer::ipc::IpcServer>,
    ) -> Result<Self, AppError> {
        let mut app = Self::from_parts(AppParts {
            backend,
            window,
            wake_fn: Some(wake_fn),
            config: config.clone(),
            dpi_scale,
            workspace,
            cli_shell,
            settings,
            cli,
            previous_crashes,
            persistence,
            hook_dir,
            lang,
            viewer_ipc,
            webview_data_dir: None,
            viewer_webview: true,
            passcode_store: Box::new(crate::passcode_store::MacKeychainStore::default()),
            shell_probe: Box::new(crate::shell_probe::NullProbe),
            named_seams: crate::messaging::named::production_seams(),
        })?;
        app.set_power_source(crate::platform::macos::os_state::power_source());
        app.set_window_low_power_mode(crate::platform::macos::os_state::low_power_mode());
        Ok(app)
    }

    /// Test-only: expose `SettingsState` immutably.
    #[doc(hidden)]
    pub fn settings(&self) -> &SettingsState {
        &self.settings
    }
}
