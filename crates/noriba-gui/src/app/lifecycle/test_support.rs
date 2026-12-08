//! Headless test constructors and `test_*` helpers for `App`, split out of
//! `lifecycle.rs` in v0.5.0-mac.5b.

use crate::state::project::ProjectPasscode;
use std::time::{Duration, Instant};

use noriba_config::Config;
use noriba_config::settings::SettingsState;
use noriba_gallery::primitives::Rect;
use noriba_render::Bounds;
#[cfg(target_os = "macos")]
use noriba_render::RenderBackend;
#[cfg(target_os = "windows")]
use noriba_render::d2d::D2dBackend;

use crate::platform::Window;
use crate::state::app_state::AppState;
use crate::state::ids::TerminalId;
use crate::state::project::TerminalSpec;
use crate::state::shell_choice::ShellChoice;
use crate::widget_tree::build::build_widget_tree_at;

use super::super::badges::apply_session_badges;
use super::super::render::{draw_scene, viewport_rect_for};
use super::super::{App, AppError};
use super::boot_spawn::seeded_test_workspace;
use super::{AppParts, Persistence};

/// BGRA pixels, physical size and median draw time of one offscreen modal
/// window render (`App::test_render_modal_window_offscreen`).
pub type ModalWindowSnapshot = (Vec<u8>, (u32, u32), Duration);

/// What a test boot of the real window stack hands `App` (v0.4.18 C2):
/// never the user's paths, never a saved workspace, never a shell.
#[cfg(target_os = "macos")]
#[doc(hidden)]
pub struct TestBoot {
    pub settings: SettingsState,
    pub persistence: Persistence,
    pub previous_crashes: Vec<crate::crash::PreviousCrash>,
    /// v0.5.0 plan 3: create the real viewer WKWebView (default `false`).
    pub viewer_webview: bool,
}

#[cfg(target_os = "macos")]
impl TestBoot {
    /// Default settings with both mouse-clipboard features off (as
    /// `new_test_app`), saving into `dir`.
    pub fn in_dir(dir: &std::path::Path) -> Self {
        let mut settings = SettingsState::default();
        settings.clipboard = noriba_config::settings::ClipboardSettings {
            copy_on_select: false,
            right_click_paste: false,
        };
        Self::with_settings(dir, settings)
    }

    pub fn with_settings(dir: &std::path::Path, settings: SettingsState) -> Self {
        Self {
            settings,
            persistence: Persistence::Enabled {
                workspace: dir.join("workspace.toml"),
                settings: dir.join("settings.toml"),
            },
            previous_crashes: Vec::new(),
            viewer_webview: false,
        }
    }
}

impl App {
    /// Test helper (v0.4.18): `App` on a real `TerminalView`'s `Window` and
    /// Metal layer, booted the hermetic way: `seeded_test_workspace()` (the
    /// saved workspace is never read, so nothing restores a shell),
    /// FakePty spawns, `hook_dir = None`, saves into `boot.persistence`.
    #[cfg(target_os = "macos")]
    #[doc(hidden)]
    pub fn new_test_app_on_macos(
        backend: noriba_render::metal::MetalBackend,
        window: Window,
        dpi_scale: f32,
        boot: TestBoot,
    ) -> Result<Self, AppError> {
        let mut app = Self::from_parts(AppParts {
            backend,
            window,
            wake_fn: None,
            config: Config::default(),
            dpi_scale,
            workspace: Some(seeded_test_workspace()),
            cli_shell: None,
            settings: boot.settings,
            cli: crate::cli::Cli::parse_from(["noriba"]),
            previous_crashes: boot.previous_crashes,
            persistence: boot.persistence,
            hook_dir: None,
            lang: None,
            viewer_ipc: None,
            webview_data_dir: None,
            viewer_webview: boot.viewer_webview,
            passcode_store: Box::new(crate::passcode_store::FakeStore::new()),
            shell_probe: Box::new(crate::shell_probe::FakeProbe::available()),
        })?;
        app.messaging_mdns = false;
        app.messaging_sync_start = true;
        // The same boot-time probes as `App::new_macos`, so a test's
        // `os_state` overrides apply before the first frame.
        app.set_power_source(crate::platform::macos::os_state::power_source());
        app.set_window_low_power_mode(crate::platform::macos::os_state::low_power_mode());
        // Safe after `from_parts` only because `seeded_test_workspace()`
        // has no terminals, so the boot spawned nothing before the seam.
        app.enable_fake_spawn_for_test();
        Ok(app)
    }

    /// Test-only (#140): pin the motion clock so a frame at origin draws phase 0.
    #[doc(hidden)]
    pub fn test_set_motion_origin(&mut self, origin: Instant) {
        self.animations.motion_origin = origin;
    }

    /// Test-only (#177): enable or disable sidebar motion in tests.
    #[doc(hidden)]
    pub fn test_set_sidebar_motion(&mut self, on: bool) {
        self.animations.sidebar_motion = on;
    }

    /// Test-only: push the current workspace and settings snapshots and
    /// write both files now instead of after the 500 ms debounce.
    #[doc(hidden)]
    pub fn test_flush_saves(&self) {
        self.mark_dirty();
        self.mark_settings_dirty();
        if let Some(save) = self.save.as_ref() {
            save.flush_sync();
        }
        if let Some(save) = self.settings_save.as_ref() {
            save.flush_sync();
        }
    }

    /// Test-only (v0.4.18 final review I1): flush and join both save
    /// threads, so no debounced save can land after the test's temp dir
    /// is removed (or in a dir the next test boots from). The handles are
    /// taken, so later `mark_dirty` calls are no-ops, as after a close.
    #[doc(hidden)]
    pub fn test_shutdown_saves(&mut self) {
        if let Some(save) = self.save.take() {
            save.flush_and_join();
        }
        if let Some(save) = self.settings_save.take() {
            save.flush_and_join();
        }
    }

    /// Test apps never announce on mDNS, the way test windows keep an
    /// in-memory clipboard: a `noriba-cli msg` request in a test registers
    /// nothing on the LAN.
    fn test_without_mdns(mut self) -> Self {
        self.messaging_mdns = false;
        self.messaging_sync_start = true;
        self
    }

    /// Test seam: build hosts on a worker thread, as production does.
    #[doc(hidden)]
    pub fn test_set_messaging_async_start(&mut self) {
        self.messaging_sync_start = false;
    }

    /// Test seam: every host creation from now on fails with `reason`, the
    /// way a daemon or listener that cannot start would, so the reply a
    /// `noriba-cli msg` request gets for it can be checked.
    #[doc(hidden)]
    pub fn test_fail_messaging_host(&mut self, reason: &str) {
        self.messaging_test_failure = Some(reason.to_string());
    }

    /// Test helper: construct an `App` with a fake spawn seam and a seeded active terminal in
    /// a default project configured with a passcode for messaging tests.
    #[doc(hidden)]
    pub fn create_test() -> Self {
        let mut app = Self::new_test_app().expect("App::new_test_app");
        app.enable_fake_spawn_for_test();
        let pid = app.state.active_project.expect("active project");
        if let Some(p) = app.state.projects.iter_mut().find(|p| p.id == pid) {
            p.passcode = ProjectPasscode::set_in_store("test-passcode");
        }
        app.test_seed_active_terminal();
        app
    }

    /// Test helper: construct an `App` with a hidden window, headless Direct2D/DirectWrite on Windows,
    /// or headless MetalBackend on macOS, and no child processes, for integration testing shortcut and modal dispatch.
    #[doc(hidden)]
    pub fn new_test_app() -> Result<Self, AppError> {
        // v0.4.15: the mouse clipboard features stay off in the default test
        // app so mouse tests never read or overwrite the real Windows
        // clipboard; a test opts in with `set_clipboard_settings`.
        let mut settings = SettingsState::default();
        settings.clipboard = noriba_config::settings::ClipboardSettings {
            copy_on_select: false,
            right_click_paste: false,
        };
        Self::new_test_app_with_settings(settings)
    }

    /// Test helper: construct an `App` with pre-populated settings state on
    /// Windows. Goes through `from_parts` via the `restore_from_workspace`
    /// path (`seeded_test_workspace()`) rather than `first_run`, so it
    /// never spawns a real shell process.
    #[cfg(target_os = "windows")]
    #[doc(hidden)]
    pub fn new_test_app_with_settings(settings: SettingsState) -> Result<Self, AppError> {
        let window = Window::create_test()
            .map_err(|e| AppError::Render(noriba_render::RenderError::Hr(e.to_string())))?;
        let hwnd = window.hwnd();
        let dpi_scale = 1.0;
        let backend = D2dBackend::new(hwnd, 800, 600, dpi_scale)?;

        Self::from_parts(AppParts {
            backend,
            window,
            wake_fn: None,
            config: Config::default(),
            dpi_scale,
            workspace: Some(seeded_test_workspace()),
            cli_shell: None,
            settings,
            cli: crate::cli::Cli::parse_from(["noriba"]),
            previous_crashes: Vec::new(),
            persistence: Persistence::Disabled,
            hook_dir: None,
            lang: None,
            viewer_ipc: None,
            webview_data_dir: None,
            viewer_webview: false,
            passcode_store: Box::new(crate::passcode_store::FakeStore::new()),
            shell_probe: Box::new(crate::shell_probe::FakeProbe::available()),
        })
        .map(Self::test_without_mdns)
    }

    /// Test helper (v0.4.17): an `App` on a window the caller made (e.g.
    /// `Window::create_test_with_real_proc`, whose `wnd_proc` then drives a
    /// `Runner` around this App), with `previous_crashes` fed to the
    /// startup-crash notification path. The backend matches the window's client size.
    #[cfg(target_os = "windows")]
    #[doc(hidden)]
    pub fn new_test_app_on(
        window: Window,
        settings: SettingsState,
        previous_crashes: Vec<crate::crash::PreviousCrash>,
    ) -> Result<Self, AppError> {
        let hwnd = window.hwnd();
        let (w, h) = match window.client_size() {
            (0, _) | (_, 0) => (800, 600),
            size => size,
        };
        let dpi_scale = 1.0;
        let backend = D2dBackend::new(hwnd, w, h, dpi_scale)?;
        Self::from_parts(AppParts {
            backend,
            window,
            wake_fn: None,
            config: Config::default(),
            dpi_scale,
            workspace: Some(seeded_test_workspace()),
            cli_shell: None,
            settings,
            cli: crate::cli::Cli::parse_from(["noriba"]),
            previous_crashes,
            persistence: Persistence::Disabled,
            hook_dir: None,
            lang: None,
            viewer_ipc: None,
            webview_data_dir: None,
            viewer_webview: false,
            passcode_store: Box::new(crate::passcode_store::FakeStore::new()),
            shell_probe: Box::new(crate::shell_probe::FakeProbe::available()),
        })
        .map(Self::test_without_mdns)
    }

    /// Test helper: construct an `App` with pre-populated settings state on
    /// macOS. Same `seeded_test_workspace()` / `Persistence::Disabled`
    /// shape as the Windows variant above.
    #[cfg(target_os = "macos")]
    #[doc(hidden)]
    pub fn new_test_app_with_settings(settings: SettingsState) -> Result<Self, AppError> {
        let layer = objc2_quartz_core::CAMetalLayer::new();
        let mut backend = noriba_render::metal::MetalBackend::new(layer)?;
        backend.resize(800, 600)?;

        Self::from_parts(AppParts {
            backend,
            window: Window::headless(),
            wake_fn: None,
            config: Config::default(),
            dpi_scale: 1.0,
            workspace: Some(seeded_test_workspace()),
            cli_shell: None,
            settings,
            cli: crate::cli::Cli::parse_from(["noriba"]),
            previous_crashes: Vec::new(),
            persistence: Persistence::Disabled,
            hook_dir: None,
            lang: None,
            viewer_ipc: None,
            webview_data_dir: None,
            viewer_webview: false,
            passcode_store: Box::new(crate::passcode_store::FakeStore::new()),
            shell_probe: Box::new(crate::shell_probe::FakeProbe::available()),
        })
        .map(Self::test_without_mdns)
    }

    /// Test helper (v0.5.0): `new_test_app` whose shells get the viewer
    /// environment for IPC endpoint `ep` (no executable folder on `PATH`).
    #[doc(hidden)]
    pub fn new_test_app_with_viewer_env(ep: &str) -> Result<Self, AppError> {
        let mut app = Self::new_test_app()?;
        app.enable_fake_spawn_for_test();
        app.viewer_env = Some(crate::viewer::session_env::SessionEnvBase {
            ipc_endpoint: ep.into(),
            exe_dir: None,
        });
        Ok(app)
    }

    /// Test-only: the `PtySpec` of the last launch the fake spawn seam
    /// intercepted (`None` when none, or the seam is off).
    #[doc(hidden)]
    pub fn test_last_fake_spawn(&self) -> Option<noriba_pty::PtySpec> {
        let f = self.test_fake_spawns().last()?;
        Some(noriba_pty::PtySpec {
            exe: f.exe.clone(),
            args: f.args.clone(),
            cols: 80,
            rows: 24,
            cwd: f.cwd.clone(),
            env: f.env.clone(),
        })
    }

    /// Test-only: the launches a first run would make, without spawning.
    #[doc(hidden)]
    pub fn test_first_run_specs(
        base: Option<&crate::viewer::session_env::SessionEnvBase>,
    ) -> (AppState, Vec<noriba_pty::PtySpec>) {
        super::boot_spawn::first_run_specs_for_test(base)
    }

    /// Test-only: the launches restoring `ws` would make, without spawning.
    #[doc(hidden)]
    pub fn test_restore_specs(
        ws: &noriba_config::workspace::WorkspaceState,
        base: Option<&crate::viewer::session_env::SessionEnvBase>,
    ) -> (AppState, Vec<noriba_pty::PtySpec>) {
        super::boot_spawn::restore_specs_for_test(ws, base)
    }

    /// Test-only: how many sessions (live or dead) the app holds.
    #[doc(hidden)]
    pub fn test_session_count(&self) -> usize {
        self.sessions.len()
    }

    /// Test-only: lay out an 1600x900 frame and keep it as `last_tree`
    /// (what `render` does), so geometry accessors work without a render.
    #[doc(hidden)]
    pub fn test_layout_frame(&mut self) {
        let viewport = viewport_rect_for((1600, 900), 1.0);
        self.refresh_modal_presentation();
        let tree = build_widget_tree_at(
            &mut self.state,
            viewport,
            self.painter.cell_size(),
            Instant::now(),
            self.home_dir.as_deref(),
        );
        self.last_tree = Some(tree);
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
            let fed = session.pump().bytes_fed > 0;
            self.frame_policy.note_changes(fed, false);
        }
    }

    /// Test-only (v0.4.23): the widget tree `render` would draw at
    /// 800×600, scale 1, after the session-badge pass.
    #[doc(hidden)]
    pub fn test_build_widget_tree(&mut self) -> crate::widget_tree::WidgetTree {
        let viewport = viewport_rect_for((800, 600), 1.0);
        self.refresh_modal_presentation();
        self.sync_previews_hidden();
        let mut tree = build_widget_tree_at(
            &mut self.state,
            viewport,
            self.painter.cell_size(),
            Instant::now(),
            self.home_dir.as_deref(),
        );
        apply_session_badges(
            &mut tree,
            &self.state,
            &self.sessions,
            &self.state.attention,
            &self.messaging,
            &self.state.remote,
        );
        tree
    }

    /// Test-only: build the widget tree for a `width_px × height_px`
    /// surface at `scale` and draw it offscreen through `draw_scene`,
    /// returning BGRA pixels and the median BeginDraw..EndDraw time of 20
    /// runs. The painter's snapping DPI is switched to `scale` for the
    /// duration and restored afterwards; the device context's target and
    /// DPI are restored to the swap chain's by `D2dBackend::render_offscreen`
    /// (Windows); `MetalBackend::render_offscreen` (macOS) never touches the
    /// layer, the retained frame or the DPI.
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
        self.refresh_modal_presentation();
        let mut tree = build_widget_tree_at(
            &mut self.state,
            viewport,
            self.painter.cell_size(),
            now,
            self.home_dir.as_deref(),
        );
        apply_session_badges(
            &mut tree,
            &self.state,
            &self.sessions,
            &self.state.attention,
            &self.messaging,
            &self.state.remote,
        );
        self.resize_all_project_sessions_to_layout(&tree);
        self.plan_preview_cards(&tree, now);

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

    /// Test-only: draw the top modal offscreen as its native modal window
    /// shows it (v0.4.19; `draw_modal_window` over the modal's own client
    /// area at `scale`), for the pixel gate. Returns the BGRA pixels, the
    /// physical size, and the median draw time.
    #[doc(hidden)]
    pub fn test_render_modal_window_offscreen(
        &mut self,
        scale: f32,
    ) -> Result<ModalWindowSnapshot, AppError> {
        let modal = self
            .state
            .modal_stack
            .last_mut()
            .expect("test_render_modal_window_offscreen: no modal");
        let (w, h) = modal.desired_size();
        let form_view = modal.build_form_view(&self.state.projects, Rect::new(0.0, 0.0, w, h));
        let size_px = (
            ((w * scale).round() as u32).max(1),
            ((h * scale).round() as u32).max(1),
        );
        let (fonts, palette) = (&self.fonts, &self.palette);
        let (bgra, median) =
            self.backend
                .render_offscreen(size_px.0, size_px.1, scale, |canvas| {
                    let mut hits = crate::hit_test::HitTestMap::new();
                    crate::widget_tree::draw::draw_modal_window(
                        canvas,
                        fonts,
                        palette,
                        &form_view,
                        (w, h),
                        &mut hits,
                    );
                })?;
        Ok((bgra, size_px, median))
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

    /// Test-only: whether the process-wide animation tick thread is awake
    /// (the last value `refresh_anim_tick_awake` wrote).
    #[doc(hidden)]
    pub fn test_anim_tick_awake(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            crate::platform::macos::timer::anim_tick_is_awake()
        }
        #[cfg(target_os = "windows")]
        {
            crate::window::anim_tick_is_awake()
        }
    }

    /// Test-only: how many quit requests the test window received
    /// (`Window::post_quit`).
    #[doc(hidden)]
    pub fn test_quit_requests(&self) -> u32 {
        self.window().test_quit_requests()
    }

    /// Test-only: flip `cursor_blinking` without touching a `Session`.
    #[doc(hidden)]
    pub fn test_set_cursor_blinking(&mut self, blinking: bool) {
        self.cursor_blinking = blinking;
    }

    /// Test-only (v0.5.2): send `bytes` to a session exactly as the keyboard
    /// path does after encoding (typing prep, send, attention input note).
    #[doc(hidden)]
    pub fn test_send_user_input(&mut self, tid: TerminalId, bytes: &[u8]) {
        let Some(session) = self.sessions.get_mut(&tid) else {
            return;
        };
        session.prepare_for_typing();
        let _ = session.send(bytes);
        self.note_user_input(tid);
    }

    /// Test-only: completion notifications queued for `os_notify` and not
    /// yet drained by a frame.
    #[doc(hidden)]
    pub fn test_pending_completion_count(&self) -> usize {
        self.pending_completions.len()
    }

    /// Test-only (v0.4.23): run Phase A's notification syncs (shell
    /// integration, attention, bells) exactly as `render` does.
    #[doc(hidden)]
    pub fn test_run_notification_syncs(&mut self) {
        self.run_notification_syncs();
    }

    /// Test-only (v0.4.23): feed `bytes` straight into a session's
    /// terminal, bypassing its PTY (works for a Dead session too).
    #[doc(hidden)]
    pub fn test_push_session_bytes(&mut self, tid: TerminalId, bytes: &[u8]) {
        if let Some(session) = self.sessions.get_mut(&tid) {
            session.terminal_mut().feed(bytes);
        }
    }

    /// Test-only (v0.4.23): the paste path (`Ctrl+Shift+V` / `⌘V`, right
    /// click, D&D) without the OS clipboard.
    #[doc(hidden)]
    pub fn test_send_as_paste(&mut self, text: &str) {
        self.send_as_paste(text);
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

    /// Test-only (#359): let the top modal's closing animation finish (backdate
    /// its start by 1 s) and drive it, so its `on_complete` runs.
    #[doc(hidden)]
    pub fn test_finish_modal_close(&mut self) {
        if let Some(crate::state::modal::ModalAnimation::Closing { started_at, .. }) =
            self.state.modal_stack.last_mut().map(|m| &mut m.animation)
        {
            *started_at = std::time::Instant::now() - std::time::Duration::from_secs(1);
        }
        self.drive_modal_animation();
    }

    /// Test-only (#359): how many Notices wait for the modal stack to empty.
    #[doc(hidden)]
    pub fn test_pending_notice_count(&self) -> usize {
        self.pending_notices.len()
    }

    /// Test-only: pop the top modal.
    #[doc(hidden)]
    pub fn test_pop_modal(&mut self) {
        self.state.modal_stack.pop();
        self.pop_modal_surface();
    }

    /// Test-only: draw modals over the main window even where native
    /// surfaces exist (the Windows window, the macOS sheet), as the creation
    /// fallback does, so OS-neutral tests of the inline modal (scrim
    /// included) run on both OSes.
    #[doc(hidden)]
    pub fn test_force_inline_modals(&mut self) {
        self.force_inline_modals = true;
        self.sync_modal_surfaces();
    }

    /// Test-only: paint every native modal now, as their paint callbacks
    /// would (tests have no run loop), so `hit_test_at` answers from the
    /// top modal. A headless macOS window has no sheet to draw into: its
    /// top modal's hit map comes from an offscreen draw of the same
    /// `draw_modal_window`. A no-op where modals are inline.
    #[doc(hidden)]
    pub fn test_render_modal_surfaces(&mut self) {
        for index in 0..self.state.modal_stack.len() {
            self.render_modal_surface(index);
        }
        #[cfg(target_os = "macos")]
        if self.modal_is_native() && self.window().modal_surface_count() == 0 {
            self.test_paint_top_modal_hits_offscreen();
        }
    }

    /// Test-only (macOS headless): make a headless window present modals
    /// natively, then re-declare the current stack.
    #[cfg(target_os = "macos")]
    #[doc(hidden)]
    pub fn test_headless_native_modals(&mut self) {
        self.window().test_set_headless_native_modals(true);
        self.sync_modal_surfaces();
    }

    /// Build the top modal's hit map from an offscreen Metal draw of its
    /// native surface (`test_render_modal_surfaces` on a headless window).
    #[cfg(target_os = "macos")]
    fn test_paint_top_modal_hits_offscreen(&mut self) {
        let scale = self.input_scale();
        let Some(modal) = self.state.modal_stack.last_mut() else {
            return;
        };
        let (w, h) = modal.desired_size();
        let form_view = modal.build_form_view(&self.state.projects, Rect::new(0.0, 0.0, w, h));
        let size_px = (
            ((w * scale).round() as u32).max(1),
            ((h * scale).round() as u32).max(1),
        );
        let (fonts, palette) = (&self.fonts, &self.palette);
        let mut hits = crate::hit_test::HitTestMap::new();
        let drawn = self
            .backend
            .render_offscreen(size_px.0, size_px.1, scale, |canvas| {
                // `render_offscreen` runs the closure several times; keep
                // the last run's map.
                hits = crate::hit_test::HitTestMap::new();
                crate::widget_tree::draw::draw_modal_window(
                    canvas,
                    fonts,
                    palette,
                    &form_view,
                    (w, h),
                    &mut hits,
                );
            });
        if let Err(err) = drawn {
            tracing::error!(%err, "offscreen modal hit map failed");
            return;
        }
        self.modal_hits = hits;
        self.refresh_ime_windows();
    }

    /// Test-only: expose the backend's Present counter.
    #[doc(hidden)]
    pub fn test_present_count(&self) -> u64 {
        self.backend.present_count()
    }

    /// Test-only: cached layers (preview card grids) the D2D backend has
    /// baked so far.
    #[cfg(target_os = "windows")]
    #[doc(hidden)]
    pub fn test_layer_bake_count(&self) -> u64 {
        self.backend.layer_bake_count()
    }

    /// Test-only: the layer request the last planned frame gave `tid`'s
    /// preview card (`None` when it had no card).
    #[doc(hidden)]
    pub fn test_preview_layer_request(
        &self,
        tid: TerminalId,
    ) -> Option<noriba_render::LayerRequest> {
        self.preview_layers.get(&tid).copied()
    }

    /// Test-only: frames the backend presented through the partial path.
    #[cfg(target_os = "macos")]
    #[doc(hidden)]
    pub fn test_partial_frame_count(&self) -> u64 {
        self.backend.partial_frame_count()
    }

    /// Test-only: the backend's `CAMetalLayer`. Detaching its device
    /// (`setDevice(None)`) makes `nextDrawable` return nil, which is how
    /// the partial-redraw tests make one frame fail without a
    /// production-code fault-injection hook.
    #[cfg(target_os = "macos")]
    #[doc(hidden)]
    pub fn test_metal_layer(&self) -> objc2::rc::Retained<objc2_quartz_core::CAMetalLayer> {
        self.backend.layer.clone()
    }

    /// Test-only: BGRA8 read-back (row 0 = top) of the last presented
    /// frame as `(pixels, width_px, height_px)`, or `None` before the
    /// first presented frame. Reads the backend's retained drawable
    /// texture through `noriba_render::metal::test_support`.
    #[cfg(target_os = "macos")]
    #[doc(hidden)]
    pub fn test_read_last_frame_bgra(&self) -> Option<(Vec<u8>, u32, u32)> {
        let (w, h) = self.backend.last_presented.as_ref()?.size_px;
        let bgra = noriba_render::metal::test_support::read_texture_bgra(&self.backend)?;
        Some((bgra, w, h))
    }

    /// Test-only: whether `tid` is waiting for its exit status (a grace
    /// period started by `reap_exited_sessions`, see `exit_reap`).
    #[doc(hidden)]
    pub fn test_exit_pending(&self, tid: TerminalId) -> bool {
        self.exit_pending_since.contains_key(&tid)
    }

    /// Test-only: the blink dirty rect `invalidate_for_blink` would use.
    #[doc(hidden)]
    pub fn test_blink_dirty_rect(&self) -> Option<noriba_gallery::primitives::Rect> {
        self.blink_dirty_rect()
    }

    /// Test-only: expose the render backend's own DPI (as opposed to
    /// `present_scale()`, which reads `App`'s cached copy) — verifies
    /// `from_parts` actually retargeted the backend via `set_dpi` rather
    /// than just recording the requested scale (Rev.2 C4).
    #[doc(hidden)]
    pub fn test_backend_dpi_scale(&self) -> f32 {
        self.backend.dpi_scale()
    }

    /// Test-only (#140): when the next sidebar motion frame is due, if armed.
    #[doc(hidden)]
    pub fn test_motion_deadline(&self) -> Option<Instant> {
        self.frame_deadlines
            .deadline_of(crate::app::frame_deadlines::DeadlineKind::SidebarMotion)
    }

    /// Test-only (#158): when the next bounce frame is due, if armed.
    #[doc(hidden)]
    pub fn test_bounce_deadline(&self) -> Option<Instant> {
        self.frame_deadlines
            .deadline_of(crate::app::frame_deadlines::DeadlineKind::Bounce)
    }

    /// Test-only (#148): make the deadline of `kind` due now, as if its time had come.
    #[doc(hidden)]
    pub fn test_force_deadline_due(&mut self, kind: crate::app::frame_deadlines::DeadlineKind) {
        let now = Instant::now();
        self.frame_deadlines.disarm(kind);
        self.frame_deadlines.arm(kind, now, now);
    }

    /// Test-only (#140): whether the next frame must be drawn in full.
    #[doc(hidden)]
    pub fn test_frame_policy_must_be_full(&self) -> bool {
        self.frame_policy.must_be_full()
    }

    /// Test-only (v0.5.10): frames presented (full or partial) so far.
    #[doc(hidden)]
    pub fn test_presented_frames(&self) -> u64 {
        self.frame_stats.presented_total()
    }

    /// Test-only: seed a Session backed by a `FakePty` pre-loaded with
    /// `pending`, insert it, and mark it active. `session.pump()` (Phase A
    /// of `App::render`) will drain `pending` into the session's `Terminal`.
    #[doc(hidden)]
    pub fn test_seed_fake_session_with_pending_bytes(
        &mut self,
        pending: &[u8],
    ) -> crate::state::ids::TerminalId {
        let (tid, fake) = self.test_seed_fake_session();
        fake.lock().expect("fake pty lock").push_incoming(pending);
        tid
    }

    /// Test-only: seed an active Session backed by a fresh `FakePty` and
    /// hand back the shared `FakePty` so the test can feed it bytes and
    /// inspect what the app wrote to it (`FakePty::outgoing`).
    #[doc(hidden)]
    pub fn test_seed_fake_session(
        &mut self,
    ) -> (
        crate::state::ids::TerminalId,
        std::sync::Arc<std::sync::Mutex<noriba_pty::FakePty>>,
    ) {
        let tid = self.test_seed_active_terminal();
        let (session, fake) = crate::session::session_with_fake(80, 24);
        self.sessions.insert(tid, session);
        (tid, fake)
    }

    /// Test-only: seed an INACTIVE Session backed by a fresh `FakePty` —
    /// added to the currently active project's terminal list, like
    /// `test_seed_active_terminal`, but WITHOUT touching
    /// `state.active_terminal` — and hand back the shared `FakePty` so
    /// the test can feed it bytes and inspect what the app wrote to it.
    /// Used by D19 regression tests (`tests/host_response_drain.rs`) to
    /// exercise the host-response write-back path for a background
    /// session that never becomes the active terminal.
    #[doc(hidden)]
    pub fn test_seed_fake_session_inactive(
        &mut self,
    ) -> (
        crate::state::ids::TerminalId,
        std::sync::Arc<std::sync::Mutex<noriba_pty::FakePty>>,
    ) {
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
        let (session, fake) = crate::session::session_with_fake(80, 24);
        self.sessions.insert(tid, session);
        (tid, fake)
    }

    /// Test-only (v0.4.23): a new non-default project holding one FakePty
    /// terminal. `AppState::add_project` leaves the active project /
    /// terminal alone.
    #[doc(hidden)]
    pub fn test_add_project_with_fake_terminal(
        &mut self,
    ) -> (
        crate::state::ids::ProjectId,
        TerminalId,
        std::sync::Arc<std::sync::Mutex<noriba_pty::FakePty>>,
    ) {
        let pid = self.state.add_project("other".to_string());
        let tid = TerminalId::new();
        if let Some(project) = self.state.projects.iter_mut().find(|p| p.id == pid) {
            let mut spec = TerminalSpec::plant(ShellChoice::from_config(&Config::default()), None);
            spec.id = tid;
            project.terminals.push(spec);
        }
        let (session, fake) = crate::session::session_with_fake(80, 24);
        self.sessions.insert(tid, session);
        (pid, tid, fake)
    }

    /// Test-only: the text the user is looking at (honours the scrolled
    /// viewport, unlike `test_session_visible_text`), one row per line.
    #[doc(hidden)]
    pub fn test_session_displayed_text(&self, tid: crate::state::ids::TerminalId) -> String {
        let session = self
            .sessions
            .get(&tid)
            .expect("test_session_displayed_text: tid");
        let terminal = session.terminal();
        let mut out = String::new();
        for row in 0..terminal.viewport_rows() {
            if let Some(r) = terminal.visible_row(row) {
                out.extend(r.cells.iter().map(|c| c.ch));
            }
            out.push('\n');
        }
        out
    }

    /// Test-only: the session's grid size as `(cols, rows)`.
    #[doc(hidden)]
    pub fn test_session_dims(&self, tid: crate::state::ids::TerminalId) -> (u16, u16) {
        let session = self.sessions.get(&tid).expect("test_session_dims: tid");
        (session.cols(), session.rows())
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

    /// Test-only (#87): a remote terminal of project `pid` (peer "penkichi-2860",
    /// macOS, named "claude (mac)") showing `bytes` fed to a `cols` x `lines`
    /// screen, with a visible cursor; made the active terminal. Enters the hub
    /// directly, so no messaging host or passcode is needed.
    #[doc(hidden)]
    pub fn test_seed_remote_terminal(
        &mut self,
        pid: crate::state::ids::ProjectId,
        cols: u16,
        lines: u16,
        bytes: &[u8],
    ) -> TerminalId {
        use crate::messaging::mirror_watch::PeerKey;
        use crate::state::remote::{LinkState, RemotePeer, RemoteTerminal};
        use noriba_messaging::mirror::{HostOs, WireCursor, WireStatus};

        let mut terminal = noriba_terminal::Terminal::new(cols, lines);
        terminal.feed(bytes);
        let rows = (0..lines)
            .filter_map(|r| terminal.visible_row(r).cloned())
            .collect();
        let (col, row) = terminal.viewport_cursor().unwrap_or((0, 0));
        let peer = PeerKey { instance: [7; 16] };
        let now = Instant::now();
        let remote = &mut self.state.remote;
        remote.upsert_peer(
            &peer,
            RemotePeer {
                project: pid,
                host: "penkichi-2860".into(),
                os: HostOs::MacOs,
                app_version: "0.5.17".into(),
                link: LinkState::Live,
                lost_at: None,
            },
        );
        let tid = remote.id_for(&peer, [9; 16]);
        remote.insert(RemoteTerminal {
            id: tid,
            remote_id: [9; 16],
            project: pid,
            peer,
            host: "penkichi-2860".into(),
            os: HostOs::MacOs,
            role: String::new(),
            name: "claude (mac)".into(),
            cols,
            lines,
            status: WireStatus::Idle,
            waiting_since: None,
            wait_epoch: None,
            wait_kind: None,
            wait_text: None,
            shares_screen: true,
            rows,
            cursor: WireCursor {
                col,
                row,
                visible: true,
                style: 0,
            },
            generation: 1,
            last_frame: now,
            link: LinkState::Live,
        });
        // Activate through `AppState` only: `App::set_active_terminal` starts a
        // wall-clock gradient transition, which would make the pixel scene
        // depend on when it was rendered.
        self.state.set_active_terminal(tid);
        tid
    }
}
