use std::fs::File;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use noriba_config::Config;
use noriba_gui::app::{App, CursorShape, InputHost, InputRouter};
use noriba_gui::cli;
use noriba_gui::window::{
    self as window, MouseButton, Window, WindowHandler, arm_sync_watchdog, cancel_sync_watchdog,
    run_event_loop,
};
use windows::Win32::UI::WindowsAndMessaging::{IDC_ARROW, IDC_SIZEWE, LoadCursorW, SetCursor};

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
        }
    }
    fn double_click_interval(&self) -> Duration {
        os_double_click_interval()
    }
    fn double_click_slop(&self) -> (i32, i32) {
        os_double_click_slop()
    }
    fn live_modifiers(&self) -> u32 {
        window::modifiers()
    }
    fn arm_sync_watchdog(&mut self) {
        arm_sync_watchdog(self.hwnd);
    }
    fn cancel_sync_watchdog(&mut self) {
        cancel_sync_watchdog(self.hwnd);
    }
}

/// Bundles `App` with the shared `InputRouter` (spec §2.7) and its Win32
/// `InputHost`. Input handlers delegate to the router; only the
/// Windows-specific handlers (IMM32 composition, DPI, drag-and-drop,
/// power, wheel-settings refresh) talk to `App` directly.
struct Runner {
    app: App,
    router: InputRouter,
    host: WinInputHost,
}

impl WindowHandler for Runner {
    fn on_paint(&mut self) {
        self.router.render_frame(&mut self.app, &mut self.host);
    }
    fn on_key_down(&mut self, vk: u32, mods: u32) {
        self.router
            .route_key(&mut self.app, &mut self.host, vk, mods, false);
    }
    fn on_sys_key_down(&mut self, vk: u32, mods: u32) {
        self.router
            .route_key(&mut self.app, &mut self.host, vk, mods, true);
    }
    fn on_key_up(&mut self, vk: u32) {
        self.router.on_key_up(&mut self.app, vk);
    }
    fn on_char(&mut self, ch: u16) {
        self.router.on_char(&mut self.app, ch);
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
        self.router.on_blink_tick(&mut self.app);
    }
    fn on_anim_tick(&mut self) {
        self.router.on_anim_tick(&mut self.app);
    }
    fn on_wheel(&mut self, delta_raw: i32, x: i32, y: i32, mods: u32) {
        self.router.on_wheel(&mut self.app, delta_raw, x, y, mods);
    }
    fn on_settings_wheel_changed(&mut self) {
        // The user changed "Roll the mouse wheel to scroll" in Settings;
        // refresh App's cached lines-per-notch so the next wheel event
        // honors the new value (no restart required).
        self.app.set_scroll_lines(window::wheel_scroll_lines());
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
        use noriba_gui::window::Window;
        self.app.set_power_source(Window::query_power_source());
    }
}

impl Runner {
    /// Shared helper for the handlers that don't render directly. Marks the
    /// client area dirty so Windows schedules a WM_PAINT.
    fn invalidate(&self) {
        self.app.window().invalidate();
    }
}

pub(crate) fn main() -> anyhow::Result<()> {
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
    let cli_shell = match parsed
        .overrides
        .shell_kind
        .map(|kind| cli::validate_cli_shell(kind, parsed.overrides.distribution.clone()))
        .transpose()
    {
        Ok(c) => c,
        Err(msg) => {
            writeln!(std::io::stderr(), "{msg}").ok();
            std::process::exit(2);
        }
    };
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
        router: InputRouter::new(),
        host: WinInputHost { hwnd },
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
