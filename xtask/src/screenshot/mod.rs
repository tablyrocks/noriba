//! `cargo xtask screenshot`: stage the README screenshot (#405). See
//! docs/superpowers/specs/2026-12-22-noriba-issue405-readme-screenshot-kit-design.md.

use std::path::{Path, PathBuf};

pub mod launch;
pub mod prepare;
pub mod profile;

/// File that marks a demo folder as made by this kit; only a folder holding it
/// may be deleted (spec §5.2).
pub const MARKER: &str = ".noriba-screenshot-kit";

/// Script under `<state>/claude` that Claude Code sources before each Bash
/// command (`CLAUDE_ENV_FILE`): `prepare` writes it, `launch` names it.
const ENV_FILE: &str = "noriba-env.sh";

/// Where the debug build puts the binaries. This is not the folder xtask itself
/// is built into (`target/xtask`).
fn debug_dir(root: &Path) -> PathBuf {
    root.join("target").join("debug")
}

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

/// The sample app `prepare` copies into the demo folder (spec §5.3).
pub fn kit_dir(root: &Path) -> PathBuf {
    root.join("xtask/screenshot-kit/todo-app")
}

/// Runs the parsed command; `root` is the workspace root.
pub fn run(root: &Path, opts: &Options) -> Result<u8, String> {
    match opts.command {
        Command::Prepare => prepare::prepare(root, &opts.dir, &opts.state, opts.force),
        Command::Launch => launch::launch(root, &opts.dir, &opts.state),
        Command::Clean => Err("screenshot clean: not implemented yet".into()),
    }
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
        // On macOS the default is under /tmp, which TMPDIR may point at.
        #[cfg(windows)]
        assert!(!d.starts_with(std::env::temp_dir()));
    }

    /// Whether `node --version` output names a Node that runs TypeScript
    /// directly (type stripping, 23.6 and later).
    fn node_supports_ts(version: &str) -> bool {
        let mut parts = version.trim().trim_start_matches('v').split('.');
        let mut next = || parts.next().and_then(|p| p.parse::<u32>().ok());
        matches!((next(), next()), (Some(major), Some(minor)) if (major, minor) >= (23, 6))
    }

    #[test]
    fn node_supports_ts_from_23_6() {
        for v in ["v23.6.0", "v23.11.1\n", "v24.0.0\r\n", "v30.1.0"] {
            assert!(node_supports_ts(v), "{v:?}");
        }
        for v in ["v23.5.0", "v22.18.0", "v18.0.0", "", "node", "v24"] {
            assert!(!node_supports_ts(v), "{v:?}");
        }
    }

    #[test]
    fn the_kit_app_tests_pass() {
        let Ok(out) = std::process::Command::new("node").arg("--version").output() else {
            eprintln!("skip: no node");
            return;
        };
        let version = String::from_utf8_lossy(&out.stdout);
        if !node_supports_ts(&version) {
            eprintln!("skip: node {} is older than 23.6", version.trim());
            return;
        }
        let out = std::process::Command::new("node")
            .arg("--test")
            .current_dir(kit_dir(&crate::repo_root()))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "node --test failed\n{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn the_kit_holds_the_plan_and_the_instructions() {
        let kit = kit_dir(&crate::repo_root());
        for file in [
            "package.json",
            ".gitignore",
            "README.md",
            "CLAUDE.md",
            "docs/plan/tags.md",
            "src/todo.ts",
            "src/store.ts",
            "src/cli.ts",
            "test/todo.test.ts",
            "test/store.test.ts",
        ] {
            assert!(kit.join(file).is_file(), "{file}");
        }
        let plan = std::fs::read_to_string(kit.join("docs/plan/tags.md")).unwrap();
        let tasks: Vec<&str> = plan
            .lines()
            .filter(|l| l.starts_with("### Task "))
            .collect();
        assert_eq!(
            tasks,
            [
                "### Task 1: Tag model",
                "### Task 2: Add and remove tags",
                "### Task 3: Filter by tag",
                "### Task 4: Show tags in list",
                "### Task 5: Update README",
            ]
        );
        let rules = std::fs::read_to_string(kit.join("CLAUDE.md")).unwrap();
        assert!(rules.contains("This is a public sample with nothing confidential: Non-Work."));
    }
}
