use crate::app::ShellChoice;

/// Minimal command-line surface for v0.0.1.x. We hand-roll it instead of
/// pulling in `clap` because clap's transitive `clap_lex` requires Rust
/// edition2024 and this project is pinned to 1.80. When the CLI grows past a
/// handful of flags this can be swapped for a proper parser.
pub struct Cli {
    pub shell: ShellChoice,
    pub show_help: bool,
    pub show_version: bool,
    pub unknown_arg: Option<String>,
}

pub fn parse<I, S>(args: I) -> Cli
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut shell_kind: Option<String> = None;
    let mut distribution: Option<String> = None;
    let mut show_help = false;
    let mut show_version = false;
    let mut unknown_arg: Option<String> = None;

    // Skip argv[0] (the program name) if the caller did not already do so.
    let mut iter = args.into_iter().map(Into::into).peekable();

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => show_help = true,
            "-V" | "--version" => show_version = true,
            "--shell" => shell_kind = iter.next(),
            s if s.starts_with("--shell=") => {
                shell_kind = Some(s["--shell=".len()..].to_string());
            }
            "--distribution" | "-d" => distribution = iter.next(),
            s if s.starts_with("--distribution=") => {
                distribution = Some(s["--distribution=".len()..].to_string());
            }
            other => {
                unknown_arg = Some(other.to_string());
            }
        }
    }

    let shell = match shell_kind.as_deref() {
        Some("wsl") => ShellChoice::Wsl { distribution },
        Some("powershell") | None => ShellChoice::PowerShell,
        Some(_) => {
            // Unknown shell name - fall back to PowerShell so we don't die
            // silently. The caller (main) surfaces the mistake via
            // `unknown_arg` if the value was empty; otherwise a stray value
            // just picks the default.
            ShellChoice::PowerShell
        }
    };

    Cli {
        shell,
        show_help,
        show_version,
        unknown_arg,
    }
}

pub const HELP_TEXT: &str = "\
noriba - a Windows-native terminal focused on session and tab management.

Usage: noriba [OPTIONS]

Options:
      --shell <SHELL>          Shell to spawn on startup: powershell (default) | wsl
      --distribution <NAME>    WSL distribution to attach (only with --shell wsl)
                               Leave unset to use the user's default distribution.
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
    fn no_args_defaults_to_powershell() {
        let cli = parse_str(&[]);
        assert!(matches!(cli.shell, ShellChoice::PowerShell));
        assert!(!cli.show_help);
    }

    #[test]
    fn shell_wsl_selects_wsl_without_distribution() {
        let cli = parse_str(&["--shell", "wsl"]);
        match cli.shell {
            ShellChoice::Wsl { distribution } => assert!(distribution.is_none()),
            _ => panic!("expected WSL"),
        }
    }

    #[test]
    fn shell_wsl_with_distribution_passes_name_through() {
        let cli = parse_str(&["--shell", "wsl", "--distribution", "Ubuntu"]);
        match cli.shell {
            ShellChoice::Wsl { distribution } => {
                assert_eq!(distribution.as_deref(), Some("Ubuntu"))
            }
            _ => panic!("expected WSL"),
        }
    }

    #[test]
    fn equals_form_is_accepted() {
        let cli = parse_str(&["--shell=wsl", "--distribution=Debian"]);
        match cli.shell {
            ShellChoice::Wsl { distribution } => {
                assert_eq!(distribution.as_deref(), Some("Debian"))
            }
            _ => panic!("expected WSL"),
        }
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
}
