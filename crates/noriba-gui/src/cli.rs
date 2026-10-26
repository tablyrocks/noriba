use noriba_config::{CliOverrides, ShellKind};

/// Minimal command-line surface for v0.1.0. Hand-rolled instead of `clap`
/// because clap's transitive `clap_lex` requires edition2024 and this
/// workspace is pinned to Rust 1.80. When the CLI grows past a handful of
/// flags this can be swapped for a proper parser.
///
/// The parser only captures user *intent*; layering onto the loaded config
/// happens later via `Config::apply_cli(&cli.overrides)`.
pub struct Cli {
    pub overrides: CliOverrides,
    pub show_help: bool,
    pub show_version: bool,
    pub unknown_arg: Option<String>,
    /// Trigger a synthetic panic right after startup, to manually verify
    /// the panic hook's `MessageBoxW` + exit(1) behavior (Manual QA
    /// finding P1). Never set outside of that manual test.
    pub panic_test: bool,
    /// v0.4.6: disable shell integration hook injection (OSC 7 + OSC 133).
    /// AND-composed with settings.toml's `[shell_integration] enabled` via
    /// `compose_integration_enabled` — either mechanism can opt out.
    pub no_shell_integration: bool,
    /// v0.4.8: list recent crash reports and exit.
    pub crash_reports_list: bool,
    /// v0.4.8: show detailed JSON for one crash report (filename, no extension).
    pub crash_reports_detail: Option<String>,
    /// v0.4.8: trigger a synthetic access violation right after startup
    /// to manually verify the SEH filter.
    pub seh_test: bool,
    /// v0.5.0-mac.5a: trigger a synthetic null-pointer write right after
    /// startup, on both OSes — an access violation caught by the SEH filter
    /// on Windows, a SIGSEGV caught by the signal handler on macOS.
    /// `--seh-test` stays as the Windows-only compatibility alias.
    pub native_crash_test: bool,
}

impl Cli {
    /// Test/harness entry point mirroring `std::env::args()`, including the
    /// program name as the first element. `main()` skips it itself before
    /// calling the `parse` free function directly; this wrapper does the
    /// same so callers (tests) can pass argv verbatim.
    pub fn parse_from<I, S>(args: I) -> Cli
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        parse(args.into_iter().skip(1))
    }
}

pub fn parse<I, S>(args: I) -> Cli
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut font_family: Option<String> = None;
    let mut font_size: Option<f32> = None;
    let mut shell_raw: Option<String> = None;
    let mut distribution: Option<String> = None;
    let mut cols: Option<u16> = None;
    let mut rows: Option<u16> = None;
    let mut show_help = false;
    let mut show_version = false;
    let mut unknown_arg: Option<String> = None;
    let mut panic_test = false;
    let mut no_shell_integration = false;
    let mut crash_reports_list = false;
    let mut crash_reports_detail: Option<String> = None;
    let mut seh_test = false;
    let mut native_crash_test = false;

    let mut iter = args.into_iter().map(Into::into).peekable();

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => show_help = true,
            "-V" | "--version" => show_version = true,
            "--panic-test" => panic_test = true,
            "--no-shell-integration" => no_shell_integration = true,
            "--crash-reports" => crash_reports_list = true,
            "--detail" => crash_reports_detail = iter.next(),
            "--seh-test" => seh_test = true,
            "--native-crash-test" => native_crash_test = true,
            "--shell" => shell_raw = iter.next(),
            s if s.starts_with("--shell=") => {
                shell_raw = Some(s["--shell=".len()..].to_string());
            }
            "--distribution" | "-d" => distribution = iter.next(),
            s if s.starts_with("--distribution=") => {
                distribution = Some(s["--distribution=".len()..].to_string());
            }
            "--font" => font_family = iter.next(),
            s if s.starts_with("--font=") => {
                font_family = Some(s["--font=".len()..].to_string());
            }
            "--font-size" => font_size = iter.next().and_then(|v| v.parse().ok()),
            s if s.starts_with("--font-size=") => {
                font_size = s["--font-size=".len()..].parse().ok();
            }
            "--cols" => cols = iter.next().and_then(|v| v.parse().ok()),
            s if s.starts_with("--cols=") => {
                cols = s["--cols=".len()..].parse().ok();
            }
            "--rows" => rows = iter.next().and_then(|v| v.parse().ok()),
            s if s.starts_with("--rows=") => {
                rows = s["--rows=".len()..].parse().ok();
            }
            other => {
                unknown_arg = Some(other.to_string());
            }
        }
    }

    // Unknown `--shell` values silently produce None so the config file's
    // shell.kind stays authoritative rather than being replaced by garbage.
    let shell_kind = shell_raw.as_deref().and_then(parse_shell_kind);

    let overrides = CliOverrides {
        font_family,
        font_size,
        shell_kind,
        distribution,
        cols,
        rows,
    };

    Cli {
        overrides,
        show_help,
        show_version,
        unknown_arg,
        panic_test,
        no_shell_integration,
        crash_reports_list,
        crash_reports_detail,
        seh_test,
        native_crash_test,
    }
}

/// v0.4.6: AND-compose settings.toml's `[shell_integration] enabled` with
/// the CLI's `--no-shell-integration` flag. A user can opt out via either
/// mechanism; neither one can force integration back on if the other
/// disabled it.
pub fn compose_integration_enabled(settings_enabled: bool, cli_no: bool) -> bool {
    settings_enabled && !cli_no
}

/// v0.5.23 (#124): `NORIBA_INBOX_CONPTY=1` (or `true`, any case) keeps the
/// Windows sessions on the inbox conhost instead of the bundled console
/// host, the escape hatch for a machine where `OpenConsole.exe` under
/// `%LOCALAPPDATA%` cannot start (AppLocker, antivirus). Same spelling as
/// `NORIBA_NO_SINGLE_INSTANCE`.
pub fn inbox_conpty_requested(value: Option<&std::ffi::OsStr>) -> bool {
    value
        .and_then(|v| v.to_str())
        .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

/// Reject a `--shell` choice this OS cannot run. Unlike config / persisted
/// values (which silently fall back), an explicit CLI flag is a direct
/// request, so it errors out instead of launching something else. The
/// error echoes the CLI token itself (`kind.cli_name()`, e.g. `login`)
/// rather than a human display name, so the message matches what the
/// user actually typed after `--shell`.
pub fn validate_cli_shell(
    kind: ShellKind,
    distribution: Option<String>,
) -> Result<crate::state::shell_choice::ShellChoice, String> {
    let choice = crate::state::shell_choice::ShellChoice::from_kind(kind, distribution);
    if choice.is_available() {
        Ok(choice)
    } else {
        Err(format!(
            "noriba: --shell {} is not available on this platform",
            kind.cli_name()
        ))
    }
}

fn parse_shell_kind(s: &str) -> Option<ShellKind> {
    match s {
        "powershell5" => Some(ShellKind::PowerShell5),
        "powershell7" => Some(ShellKind::PowerShell7),
        "wsl" => Some(ShellKind::Wsl),
        "login" => Some(ShellKind::Login),
        _ => None,
    }
}

pub const HELP_TEXT: &str = "\
noriba - a Windows-native terminal focused on session and tab management.

Usage: noriba [OPTIONS]

Options:
      --shell <SHELL>          Shell to spawn on startup: powershell5 | powershell7 | wsl | login
                               (overrides the config file's [shell] section)
      --distribution <NAME>    WSL distribution to attach (only with --shell wsl,
                               or when config already selects WSL)
      --font <FAMILY>          Font family (overrides [font].family)
      --font-size <POINTS>     Font size in points (overrides [font].size)
      --cols <N>               Initial suggested grid columns for the first terminal.
                               After that, terminals resize to fit their container.
      --rows <N>               Initial suggested grid rows for the first terminal.
                               After that, terminals resize to fit their container.
  -h, --help                   Print this help
  -V, --version                Print version
      --panic-test             Trigger a synthetic panic on startup to
                               manually verify the panic hook's message box
      --no-shell-integration   Disable shell integration hook injection
                               (OSC 7 + OSC 133), overriding settings.toml's
                               [shell_integration] enabled when set
      --crash-reports          List recent crash reports and exit
      --detail <FILE>          With --crash-reports, show one report's JSON
      --native-crash-test      Trigger a synthetic native crash (null-pointer
                               write) right after startup to manually verify
                               the SEH filter (Windows) / signal handler (macOS)
      --seh-test               Windows-only alias of --native-crash-test
";

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_str(argv: &[&str]) -> Cli {
        parse(argv.iter().map(|s| s.to_string()))
    }

    #[test]
    fn no_args_leaves_every_override_as_none() {
        let cli = parse_str(&[]);
        assert!(cli.overrides.font_family.is_none());
        assert!(cli.overrides.font_size.is_none());
        assert!(cli.overrides.shell_kind.is_none());
        assert!(cli.overrides.distribution.is_none());
        assert!(!cli.show_help);
        assert!(!cli.panic_test);
    }

    #[test]
    fn panic_test_flag_is_captured() {
        let cli = parse_str(&["--panic-test"]);
        assert!(cli.panic_test);
    }

    #[test]
    fn shell_wsl_records_a_wsl_override_without_distribution() {
        let cli = parse_str(&["--shell", "wsl"]);
        assert_eq!(cli.overrides.shell_kind, Some(ShellKind::Wsl));
        assert!(cli.overrides.distribution.is_none());
    }

    #[test]
    fn shell_wsl_with_distribution_captures_both() {
        let cli = parse_str(&["--shell", "wsl", "--distribution", "Ubuntu"]);
        assert_eq!(cli.overrides.shell_kind, Some(ShellKind::Wsl));
        assert_eq!(cli.overrides.distribution.as_deref(), Some("Ubuntu"));
    }

    #[test]
    fn equals_form_is_accepted_for_shell_and_distribution() {
        let cli = parse_str(&["--shell=wsl", "--distribution=Debian"]);
        assert_eq!(cli.overrides.shell_kind, Some(ShellKind::Wsl));
        assert_eq!(cli.overrides.distribution.as_deref(), Some("Debian"));
    }

    #[test]
    fn font_family_and_size_captured_from_space_form() {
        let cli = parse_str(&["--font", "JetBrains Mono", "--font-size", "16"]);
        assert_eq!(cli.overrides.font_family.as_deref(), Some("JetBrains Mono"));
        assert_eq!(cli.overrides.font_size, Some(16.0));
    }

    #[test]
    fn font_size_accepts_fractional_points() {
        let cli = parse_str(&["--font-size=13.5"]);
        assert_eq!(cli.overrides.font_size, Some(13.5));
    }

    #[test]
    fn font_size_with_invalid_number_is_silently_ignored() {
        let cli = parse_str(&["--font-size=huge"]);
        assert!(cli.overrides.font_size.is_none());
    }

    #[test]
    fn unknown_shell_name_produces_no_override_so_config_wins() {
        let cli = parse_str(&["--shell", "fish"]);
        assert!(cli.overrides.shell_kind.is_none());
    }

    #[test]
    fn shell_powershell5_captured() {
        let cli = parse_str(&["--shell", "powershell5"]);
        assert_eq!(cli.overrides.shell_kind, Some(ShellKind::PowerShell5));
    }

    #[test]
    fn shell_powershell7_captured() {
        let cli = parse_str(&["--shell=powershell7"]);
        assert_eq!(cli.overrides.shell_kind, Some(ShellKind::PowerShell7));
    }

    #[test]
    fn parse_shell_kind_accepts_login() {
        let cli = Cli::parse_from(["noriba", "--shell", "login"]);
        assert_eq!(cli.overrides.shell_kind, Some(ShellKind::Login));
    }

    #[test]
    fn shell_legacy_powershell_value_is_unknown() {
        // Hard cutover — bare "powershell" no longer maps to any ShellKind.
        // The config file's [shell] section stays authoritative, mirroring
        // how any unknown --shell value is treated.
        let cli = parse_str(&["--shell", "powershell"]);
        assert!(cli.overrides.shell_kind.is_none());
    }

    #[test]
    fn help_flag_sets_show_help() {
        let cli = parse_str(&["--help"]);
        assert!(cli.show_help);
    }

    #[test]
    fn unknown_arg_is_captured_for_main_to_report() {
        let cli = parse_str(&["--bogus"]);
        assert_eq!(cli.unknown_arg.as_deref(), Some("--bogus"));
    }

    #[test]
    fn cols_and_rows_captured_from_space_form() {
        let cli = parse_str(&["--cols", "120", "--rows", "40"]);
        assert_eq!(cli.overrides.cols, Some(120));
        assert_eq!(cli.overrides.rows, Some(40));
    }

    #[test]
    fn cols_and_rows_captured_from_equals_form() {
        let cli = parse_str(&["--cols=100", "--rows=30"]);
        assert_eq!(cli.overrides.cols, Some(100));
        assert_eq!(cli.overrides.rows, Some(30));
    }

    #[test]
    fn cols_with_invalid_number_is_silently_ignored() {
        let cli = parse_str(&["--cols=eighty"]);
        assert!(cli.overrides.cols.is_none());
    }

    #[test]
    fn no_shell_integration_flag_is_captured() {
        let cli = parse_str(&["--no-shell-integration"]);
        assert!(cli.no_shell_integration);
    }

    #[test]
    fn parses_crash_reports_flag() {
        let cli = Cli::parse_from(["noriba", "--crash-reports"]);
        assert!(cli.crash_reports_list);
        assert!(cli.crash_reports_detail.is_none());
        assert!(!cli.seh_test);
    }

    #[test]
    fn parses_detail_flag() {
        let cli = Cli::parse_from(["noriba", "--detail", "crash-2026-09-24T14-32-11-048Z"]);
        assert_eq!(
            cli.crash_reports_detail.as_deref(),
            Some("crash-2026-09-24T14-32-11-048Z")
        );
    }

    #[test]
    fn parses_crash_reports_with_detail() {
        let cli = Cli::parse_from(["noriba", "--crash-reports", "--detail", "crash-x"]);
        assert!(cli.crash_reports_list);
        assert_eq!(cli.crash_reports_detail.as_deref(), Some("crash-x"));
    }

    #[test]
    fn parses_native_crash_test_flag() {
        let cli = Cli::parse_from(["noriba", "--native-crash-test"]);
        assert!(cli.native_crash_test);
        assert!(!cli.seh_test);
        assert!(cli.unknown_arg.is_none());
    }

    #[test]
    fn native_crash_test_defaults_to_false_and_is_documented() {
        assert!(!Cli::parse_from(["noriba"]).native_crash_test);
        assert!(HELP_TEXT.contains("--native-crash-test"));
    }

    #[test]
    fn parses_seh_test_flag() {
        let cli = Cli::parse_from(["noriba", "--seh-test"]);
        assert!(cli.seh_test);
    }

    #[test]
    fn default_crash_flags_are_false_and_none() {
        let cli = Cli::parse_from(["noriba"]);
        assert!(!cli.crash_reports_list);
        assert!(cli.crash_reports_detail.is_none());
        assert!(!cli.seh_test);
    }

    /// Review Focus #5: `--shell login` on Windows is an explicit error.
    #[cfg(target_os = "windows")]
    #[test]
    fn validate_cli_shell_rejects_login_on_windows() {
        let err = validate_cli_shell(ShellKind::Login, None).unwrap_err();
        assert!(err.contains("--shell login is not available"), "got: {err}");
        assert!(validate_cli_shell(ShellKind::PowerShell7, None).is_ok());
    }

    #[test]
    fn unknown_shell_value_is_still_ignored() {
        let cli = Cli::parse_from(["noriba", "--shell", "fish"]);
        assert_eq!(cli.overrides.shell_kind, None);
    }
}

#[cfg(test)]
mod v0_4_6_tests {
    use super::*;

    #[test]
    fn parses_no_shell_integration_flag() {
        let cli = Cli::parse_from(["noriba", "--no-shell-integration"]);
        assert!(cli.no_shell_integration);
    }

    #[test]
    fn default_no_shell_integration_is_false() {
        let cli = Cli::parse_from(["noriba"]);
        assert!(!cli.no_shell_integration);
    }

    #[test]
    fn no_shell_integration_composes_with_settings_enabled_via_and() {
        // Settings enabled + CLI not set → enabled
        assert!(compose_integration_enabled(true, false));
        // Settings enabled + CLI --no-shell-integration → disabled (CLI overrides)
        assert!(!compose_integration_enabled(true, true));
        // Settings disabled + CLI not set → disabled
        assert!(!compose_integration_enabled(false, false));
        // Settings disabled + CLI --no-shell-integration → disabled
        assert!(!compose_integration_enabled(false, true));
    }

    #[test]
    fn inbox_conpty_is_requested_by_1_or_true_only() {
        use std::ffi::OsStr;
        assert!(inbox_conpty_requested(Some(OsStr::new("1"))));
        assert!(inbox_conpty_requested(Some(OsStr::new("true"))));
        assert!(inbox_conpty_requested(Some(OsStr::new("TRUE"))));
        assert!(!inbox_conpty_requested(Some(OsStr::new("0"))));
        assert!(!inbox_conpty_requested(Some(OsStr::new("yes"))));
        assert!(!inbox_conpty_requested(Some(OsStr::new(""))));
        assert!(!inbox_conpty_requested(None));
    }
}
