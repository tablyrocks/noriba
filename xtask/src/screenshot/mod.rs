//! `cargo xtask screenshot`: stage the README screenshot (#405). See
//! docs/superpowers/specs/2026-12-22-noriba-issue405-readme-screenshot-kit-design.md.

use std::path::{Path, PathBuf};

/// File that marks a demo folder as made by this kit; only a folder holding it
/// may be deleted (spec §5.2).
pub const MARKER: &str = ".noriba-screenshot-kit";

/// The `screenshot` subcommands (spec §5.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Prepare,
    Launch,
    Clean,
}

/// Parsed command line of `cargo xtask screenshot`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub command: Command,
    /// Parent of the sample repository; its path shows up on screen.
    pub dir: PathBuf,
    /// Per-user folder for the noriba dev profile and the Claude Code config.
    pub state: PathBuf,
    /// `prepare` only: recreate a non-empty demo folder.
    pub force: bool,
    /// `clean` only: remove the whole state folder too.
    pub all: bool,
}

/// Parses the arguments after `screenshot`.
pub fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut it = args.iter();
    let command = match it.next().map(String::as_str) {
        Some("prepare") => Command::Prepare,
        Some("launch") => Command::Launch,
        Some("clean") => Command::Clean,
        Some(other) => return Err(format!("unknown screenshot command `{other}`")),
        None => return Err("screenshot needs a command".into()),
    };
    let mut dir = None;
    let mut force = false;
    let mut all = false;
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--dir" => {
                let path = PathBuf::from(it.next().ok_or("--dir needs a path")?);
                if !path.is_absolute() {
                    return Err("--dir needs an absolute path".into());
                }
                dir = Some(path);
            }
            "--force" if command == Command::Prepare => force = true,
            "--all" if command == Command::Clean => all = true,
            other => return Err(format!("unknown option `{other}`")),
        }
    }
    Ok(Options {
        command,
        dir: dir.unwrap_or_else(default_demo_dir),
        state: default_state_dir().ok_or("no per-user data folder on this system")?,
        force,
        all,
    })
}

/// The default demo folder; it must not contain the user name (spec §5.2).
pub fn default_demo_dir() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\noriba-demo")
    } else {
        PathBuf::from("/tmp/noriba-demo")
    }
}

/// The default state folder, per user because it holds the Claude Code login
/// (spec §4). `None` when the platform folder is unknown.
pub fn default_state_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("noriba-screenshot"))
}

/// Runs the parsed command; `root` is the workspace root.
pub fn run(_root: &Path, opts: &Options) -> Result<u8, String> {
    let name = match opts.command {
        Command::Prepare => "prepare",
        Command::Launch => "launch",
        Command::Clean => "clean",
    };
    Err(format!("screenshot {name}: not implemented yet"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    const ABS: &str = r"C:\x\demo";
    #[cfg(not(windows))]
    const ABS: &str = "/x/demo";

    fn s(args: &[&str]) -> Vec<String> {
        args.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn parses_each_command_and_flags() {
        let o = parse_options(&s(&["prepare", "--dir", ABS, "--force"])).unwrap();
        assert_eq!(o.command, Command::Prepare);
        assert!(o.force);
        assert!(!o.all);
        assert_eq!(o.dir, PathBuf::from(ABS));
        assert_eq!(Some(o.state), default_state_dir());

        let o = parse_options(&s(&["clean", "--all"])).unwrap();
        assert_eq!(o.command, Command::Clean);
        assert!(o.all);
        assert_eq!(o.dir, default_demo_dir());

        let o = parse_options(&s(&["launch"])).unwrap();
        assert_eq!(o.command, Command::Launch);
    }

    #[test]
    fn refuses_a_relative_dir_and_unknown_input() {
        for args in [
            &[] as &[&str],
            &["prepare", "--dir", "demo"],
            &["prepare", "--dir"],
            &["prepare", "--bogus"],
            &["shoot"],
            // --all is for clean only, --force for prepare only
            &["launch", "--all"],
            &["prepare", "--all"],
            &["clean", "--force"],
            &["launch", "--force"],
        ] {
            assert!(parse_options(&s(args)).is_err(), "{args:?}");
        }
    }

    #[test]
    fn the_default_demo_dir_holds_no_user_name() {
        let d = default_demo_dir();
        assert!(d.is_absolute());
        if let Some(home) = dirs::home_dir() {
            assert!(!d.starts_with(&home));
        }
        assert!(!d.starts_with(std::env::temp_dir()));
    }
}
