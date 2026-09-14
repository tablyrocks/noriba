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
    let mut zoom_factor: Option<f32> = None;
    let mut show_help = false;
    let mut show_version = false;
    let mut unknown_arg: Option<String> = None;

    let mut iter = args.into_iter().map(Into::into).peekable();

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => show_help = true,
            "-V" | "--version" => show_version = true,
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
            "--zoom" => zoom_factor = iter.next().and_then(|v| v.parse().ok()),
            s if s.starts_with("--zoom=") => {
                zoom_factor = s["--zoom=".len()..].parse().ok();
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
        zoom_factor,
    };

    Cli {
        overrides,
        show_help,
        show_version,
        unknown_arg,
    }
}

fn parse_shell_kind(s: &str) -> Option<ShellKind> {
    match s {
        "powershell5" => Some(ShellKind::PowerShell5),
        "powershell7" => Some(ShellKind::PowerShell7),
        "wsl" => Some(ShellKind::Wsl),
        _ => None,
    }
}

pub const HELP_TEXT: &str = "\
noriba - a Windows-native terminal focused on session and tab management.

Usage: noriba [OPTIONS]

Options:
      --shell <SHELL>          Shell to spawn on startup: powershell5 | powershell7 | wsl
                               (overrides the config file's [shell] section)
      --distribution <NAME>    WSL distribution to attach (only with --shell wsl,
                               or when config already selects WSL)
      --font <FAMILY>          Font family (overrides [font].family)
      --font-size <POINTS>     Font size in points (overrides [font].size)
      --cols <N>               Initial suggested grid columns for the first terminal.
                               After that, terminals resize to fit their container.
      --rows <N>               Initial suggested grid rows for the first terminal.
                               After that, terminals resize to fit their container.
      --zoom <FACTOR>          Display zoom multiplier (overrides [zoom].factor,
                               clamped to [0.5, 3.0])
  -h, --help                   Print this help
  -V, --version                Print version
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
    fn zoom_captured_from_space_and_equals_forms() {
        let cli_space = parse_str(&["--zoom", "1.5"]);
        assert_eq!(cli_space.overrides.zoom_factor, Some(1.5));
        let cli_eq = parse_str(&["--zoom=2.0"]);
        assert_eq!(cli_eq.overrides.zoom_factor, Some(2.0));
    }

    #[test]
    fn zoom_with_invalid_number_is_silently_ignored() {
        let cli = parse_str(&["--zoom=huge"]);
        assert!(cli.overrides.zoom_factor.is_none());
    }

    #[test]
    fn cols_with_invalid_number_is_silently_ignored() {
        let cli = parse_str(&["--cols=eighty"]);
        assert!(cli.overrides.cols.is_none());
    }
}
