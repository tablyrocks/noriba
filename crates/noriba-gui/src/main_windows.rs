use std::fs::File;
use std::io::Write as _;
use std::sync::Mutex;

use noriba_config::Config;
use noriba_gui::app::App;
use noriba_gui::cli;
use noriba_gui::window::{self as window, Window, run_event_loop};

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
    // #399: a click on a packaged noriba's toast starts noriba again with the
    // toast's identifier as its only argument. That is not an unknown
    // argument; it is forwarded to the running instance below.
    let toast_click = noriba_gui::os_notify::toast_activation_identifier(
        &raw_args,
        noriba_gui::platform::package_family_name().is_some(),
    );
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

    if let Some(bad) = parsed
        .unknown_arg
        .as_deref()
        .filter(|_| toast_click.is_none())
    {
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
    let native_crash_test = parsed.native_crash_test;

    // v0.4.21: one main window per executable. The crash-test flags must
    // crash this process even while another noriba runs, and
    // NORIBA_NO_SINGLE_INSTANCE=1 opts out. A second launch's other
    // arguments (`--shell`, ...) are dropped: the running instance is only
    // brought forward.
    let bypass = panic_test
        || seh_test
        || native_crash_test
        || std::env::var("NORIBA_NO_SINGLE_INSTANCE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

    if let Some(profile) = noriba_config::paths::dev_profile() {
        tracing::info!(target: "noriba", path = %profile.display(), "dev profile in use (NORIBA_DEV_PROFILE)");
    }
    if let Some(id) = toast_click.as_deref() {
        // Delivered by `request_activation` when a primary is running; with
        // none (the toast outlived noriba) this is a normal launch.
        noriba_gui::platform::set_forwarded_toast_click(id);
    }
    let _single_instance_guard = if !bypass {
        match noriba_gui::platform::acquire_single_instance() {
            Ok(noriba_gui::platform::SingleInstanceStatus::Acquired(guard)) => Some(guard),
            Ok(noriba_gui::platform::SingleInstanceStatus::AlreadyRunning) => {
                // debug, not info: the console attached above must stay quiet.
                tracing::debug!("noriba is already running; asked it to come forward, exiting");
                return Ok(());
            }
            Err(e) => {
                tracing::warn!(error = %e, "Failed to acquire single instance lock; proceeding anyway");
                None
            }
        }
    } else {
        None
    };

    // v0.5.2: OS notifications (spec §4.1). Computed even when the
    // single-instance lock is bypassed. The host is thread-local: this is
    // the thread that later runs the event loop.
    let notify_key = noriba_gui::platform::this_instance_key();
    let toast_identity = noriba_gui::platform::toast_identity(
        noriba_gui::platform::package_family_name().as_deref(),
    );
    noriba_gui::window::init_os_notifications(&notify_key, &toast_identity);

    // v0.5.0: the `noriba-cli` endpoint must exist before `App::new`, because
    // boot spawns shells inside it and they read `NORIBA_IPC` at spawn time.
    let viewer_ipc = match noriba_gui::viewer::ipc::IpcServer::start(
        noriba_gui::viewer::ipc::endpoint_for_this_process(),
    ) {
        Ok(s) => Some(s),
        Err(e) => {
            tracing::warn!(error = %e, "viewer IPC server unavailable");
            None
        }
    };

    // Load user config, then let the CLI flags override any values the user
    // wanted to change for this run only. A missing file is silent; a
    // corrupt or wrong-schema file logs a warning and falls back to
    // defaults inside `load_or_default`.
    let mut config = Config::load_or_default();
    config.apply_cli(&parsed.overrides);

    // v0.5.0-mac.4 D1: loading workspace.toml / settings.toml, validating
    // --shell and the "a restored workspace wins over --shell" rule
    // (spec §6.3) are shared with macOS in `app::boot`. A missing or
    // broken file is silent/quarantined and comes back as first-run mode
    // / default settings.
    let boot = match noriba_gui::app::boot::load_boot(
        &noriba_gui::app::boot::BootPaths::user_default(),
        &parsed,
    ) {
        Ok(boot) => boot,
        Err(msg) => {
            writeln!(std::io::stderr(), "{msg}").ok();
            std::process::exit(2);
        }
    };

    // v0.4.8: second phase of the two-phase crash-diagnostics install —
    // swap the panic hook / SEH filter's runtime config from
    // `CrashConfig::early_default()` to the real settings.toml values now
    // that they've loaded.
    let crash_cfg = boot.apply_crash_settings();

    // Install the SEH top-level filter after the panic hook's runtime
    // config has been applied, since it shares the same CrashConfig.
    noriba_gui::crash::install_seh_handler();

    // Detect crash reports left behind by a previous launch that never
    // reached a clean exit, before this launch's marker overwrites theirs.
    let previous_crashes = noriba_gui::crash::detect_previous_crash(
        &crash_cfg.reports_dir,
        &noriba_gui::crash::default_launch_marker_path(),
    );

    // Restore the persisted window geometry (v0.3.4), if any; an off-screen
    // one falls back to a centred default on the primary monitor.
    let restore = window::resolve_restore(boot.settings.window.clone());

    // P3's widget-tree layout is viewport-driven, not grid-driven: the
    // window opens at a fixed friendly default and the taffy layout pass
    // fills it, rather than the fixed-grid model's "size the window to
    // cols × cell" dance.
    let window = Window::create(
        &format!("noriba v{}", env!("CARGO_PKG_VERSION")),
        window::INITIAL_CLIENT_SIZE.0,
        window::INITIAL_CLIENT_SIZE.1,
        restore,
        boot.settings
            .appearance
            .mode
            .resolve(noriba_gui::platform::os_apps_use_dark())
            == noriba_config::ConcreteThemeMode::Dark,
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
        boot.workspace,
        boot.cli_shell,
        boot.settings,
        parsed,
        previous_crashes,
        viewer_ipc,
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
    if seh_test || native_crash_test {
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

    let mut runner = noriba_gui::window::Runner::new(app);
    // Seed the wheel scroll-lines cache from the OS setting so the very
    // first wheel event honors the user's preference (Task 5 refreshes
    // this on WM_SETTINGCHANGE).
    runner
        .app_mut()
        .set_scroll_lines(window::wheel_scroll_lines());
    run_event_loop(hwnd, &mut runner);
    // spike 2026-10-06: WebView2 objects alive when `main` returns raise an
    // exception at teardown that the SEH filter records as a crash.
    noriba_gui::window::shutdown_webviews();
    noriba_gui::window::shutdown_os_notifications();
    noriba_gui::window::shutdown_status_item();
    drop(runner);
    // Dropping the runner dropped the App and its messaging hosts, whose accept-thread joins and
    // mDNS unregisters run on cleanup threads: give them a short, bounded chance to say Goodbye.
    noriba_gui::messaging::host_cleanup::wait_for_cleanups(
        noriba_gui::messaging::host_cleanup::EXIT_CLEANUP_WAIT,
    );
    Ok(())
}
