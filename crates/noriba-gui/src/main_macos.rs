//! macOS binary entry point for noriba (boot sequence: spec §4.7).

use std::fs::File;
use std::io::Write as _;
use std::sync::Mutex;

use noriba_config::Config;
use noriba_gui::app::boot::{BootPaths, load_boot};
use noriba_gui::cli;
use noriba_gui::platform::macos::event_loop::{BootArgs, run_app};

pub(crate) fn main() -> anyhow::Result<()> {
    // NORIBA_TRACE_LOG=<path> redirects tracing output to a file (useful
    // when launched from Finder or a `.app` bundle, where stderr is lost).
    if let Ok(path) = std::env::var("NORIBA_TRACE_LOG") {
        let file = File::create(&path).expect("failed to create NORIBA_TRACE_LOG file");
        tracing_subscriber::fmt()
            .with_writer(Mutex::new(file))
            .with_ansi(false)
            .init();
    } else {
        tracing_subscriber::fmt().init();
    }

    // Early-phase panic hook against `CrashConfig::early_default()`; the
    // real config is applied below (two-phase install, see `crash::mod`).
    noriba_gui::crash::install_panic_hook_early();

    let parsed = cli::parse(std::env::args().skip(1));

    if parsed.show_help {
        let _ = write!(std::io::stdout(), "{}", cli::HELP_TEXT);
        return Ok(());
    }
    if parsed.show_version {
        let _ = writeln!(std::io::stdout(), "noriba {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    // `--crash-reports [--detail <name>]` must run before the `unknown_arg`
    // check, otherwise `--detail`'s value would be flagged as unknown.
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
        let _ = writeln!(
            std::io::stderr(),
            "noriba: unknown argument `{bad}`\n\n{}",
            cli::HELP_TEXT
        );
        std::process::exit(2);
    }

    // v0.4.21: one main window per executable. The crash-test flags must
    // crash this process even while another noriba runs, and
    // NORIBA_NO_SINGLE_INSTANCE=1 opts out. A second launch's other
    // arguments are dropped: the running instance is only brought forward.
    let bypass = parsed.panic_test
        || parsed.native_crash_test
        || parsed.seh_test
        || std::env::var("NORIBA_NO_SINGLE_INSTANCE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

    // `run_app` never returns (AppKit ends the process), so the guard holds
    // the lock until exit.
    if let Some(profile) = noriba_config::paths::dev_profile() {
        tracing::info!(target: "noriba", path = %profile.display(), "dev profile in use (NORIBA_DEV_PROFILE)");
    }
    let _single_instance_guard = if !bypass {
        match noriba_gui::platform::acquire_single_instance() {
            Ok(noriba_gui::platform::SingleInstanceStatus::Acquired(guard)) => Some(guard),
            Ok(noriba_gui::platform::SingleInstanceStatus::AlreadyRunning) => {
                // debug, not info: a launch from a shell must stay quiet.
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

    // v0.5.2: OS notifications (spec §5.3): the instance key in every
    // notification's identifier and `userInfo`. Computed even when the
    // single-instance lock is bypassed, exactly as on Windows.
    let notify_key = std::env::current_exe()
        .map(|exe| noriba_gui::platform::instance_key_for_exe(&exe))
        .unwrap_or_else(|_| "unknown".to_string());
    noriba_gui::window::init_os_notifications(&notify_key);

    // v0.5.0: the `noriba-cli` endpoint must exist before the App boots.
    let viewer_ipc = match noriba_gui::viewer::ipc::IpcServer::start(
        noriba_gui::viewer::ipc::endpoint_for_this_process(),
    ) {
        Ok(s) => Some(s),
        Err(e) => {
            tracing::warn!(error = %e, "viewer IPC server unavailable");
            None
        }
    };

    let mut config = Config::load_or_default();
    config.apply_cli(&parsed.overrides);

    // v0.5.0-mac.4 D2: the same startup loading as Windows (`app::boot`),
    // reading and later writing ~/Library/Application Support/noriba/.
    let paths = BootPaths::user_default();
    let boot = match load_boot(&paths, &parsed) {
        Ok(boot) => boot,
        Err(msg) => {
            writeln!(std::io::stderr(), "{msg}").ok();
            std::process::exit(2);
        }
    };
    let crash_cfg = boot.apply_crash_settings();
    // v0.5.0-mac.5a (spec §3-1): install the fatal-signal handler after the
    // real crash config is in place — `apply_settings` just built its
    // PreparedCrashContext — mirroring the Windows SEH filter's position.
    noriba_gui::crash::install_signal_handler();

    // v0.5.0-mac.5a: write the shell-integration hook files before any
    // session spawns (spec §1-2); `None` (integration off / write failure,
    // logged) makes every spawn use the plain `-l` launch.
    let hook_dir =
        noriba_gui::shell_integration::install_hook_files(cli::compose_integration_enabled(
            boot.settings.shell_integration.enabled,
            parsed.no_shell_integration,
        ));

    // v0.5.0-mac.6 (spec §2): a Finder / Dock launch has no locale
    // variable at all; give login shells the user's region as UTF-8.
    let lang = noriba_gui::platform::macos::locale::boot_lang();

    // v0.5.0-mac.5a (spec §3-4): surface crashes left by a previous launch
    // as a startup OS notification and advance `last_launch.txt`, exactly as Windows
    // does. mac.4 made persistence real, so the D21 conflict (a per-launch
    // write while persistence was disabled) no longer exists.
    let previous_crashes = noriba_gui::crash::detect_previous_crash(
        &crash_cfg.reports_dir,
        &noriba_gui::crash::default_launch_marker_path(),
    );
    // The signal handler cannot rotate (async-signal-safety), so enforce
    // `retention_count` here, after detection has seen every report.
    noriba_gui::crash::rotate_reports_on_startup(&crash_cfg);

    run_app(BootArgs {
        config,
        workspace: boot.workspace,
        cli_shell: boot.cli_shell,
        settings: boot.settings,
        cli: parsed,
        previous_crashes,
        persistence: paths.persistence(),
        hook_dir,
        lang,
        viewer_ipc,
    })
}
