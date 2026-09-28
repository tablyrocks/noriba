//! macOS binary entry point for noriba (boot sequence: spec §4.7).

use std::fs::File;
use std::io::Write as _;
use std::sync::Mutex;

use noriba_config::Config;
use noriba_config::settings::SettingsState;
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

    let mut config = Config::load_or_default();
    config.apply_cli(&parsed.overrides);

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

    // D9: settings.toml is neither read nor written in mac.3, so the crash
    // config comes from the defaults.
    let crash_cfg =
        noriba_gui::crash::CrashConfig::from_settings(&SettingsState::default().crash_diagnostics);
    noriba_gui::crash::apply_settings(crash_cfg);

    // D9 / D21: `detect_previous_crash` writes `last_launch.txt`, so it is
    // not called on macOS; the startup crash toast is mac.5.
    let previous_crashes = Vec::new();

    run_app(BootArgs {
        config,
        cli_shell,
        cli: parsed,
        previous_crashes,
    })
}
