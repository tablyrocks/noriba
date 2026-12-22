//! `cargo xtask screenshot`: stage the README screenshot (#405). See
//! docs/superpowers/specs/2026-12-22-noriba-issue405-readme-screenshot-kit-design.md.

use std::path::{Component, Path, PathBuf};

use noriba_config::workspace_io::{self, WorkspacePath};
use uuid::Uuid;

pub mod clean;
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

/// Refuses `path` when it is a symlink or, on Windows, a junction or another
/// reparse point, so nothing is written or removed through a redirection. A
/// missing path is fine.
pub(crate) fn refuse_link(path: &Path) -> Result<(), String> {
    // A trailing separator would make the lookup follow the link.
    let path: PathBuf = path.components().collect();
    let meta = match std::fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    #[cfg(windows)]
    let reparse_point = {
        use std::os::windows::fs::MetadataExt;
        use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
    };
    #[cfg(not(windows))]
    let reparse_point = false;
    if meta.file_type().is_symlink() || reparse_point {
        return Err(format!("{} is a link; not using it", path.display()));
    }
    Ok(())
}

/// Refuses a demo folder that is the state folder, lies inside it or holds it,
/// so that removing or filling one never touches the other.
pub(crate) fn check_dirs(dir: &Path, state: &Path) -> Result<(), String> {
    let (d, s) = (comparable(dir)?, comparable(state)?);
    if d.starts_with(&s) || s.starts_with(&d) {
        return Err(format!(
            "the demo folder {} and the state folder {} overlap; choose another --dir",
            dir.display(),
            state.display()
        ));
    }
    Ok(())
}

/// `path` in a form [`check_dirs`] can compare: its longest existing part
/// canonicalized and the rest as spelled, in lower case where file names ignore
/// case by default.
fn comparable(path: &Path) -> Result<PathBuf, String> {
    let cannot_read = |e: std::io::Error| format!("cannot read {}: {e}", path.display());
    let absolute = std::path::absolute(path).map_err(cannot_read)?;
    let mut existing = absolute.as_path();
    while !existing.try_exists().map_err(cannot_read)? {
        match existing.parent() {
            Some(parent) => existing = parent,
            None => break,
        }
    }
    let rest = absolute.strip_prefix(existing).unwrap_or(Path::new(""));
    // `..` after a missing folder cannot be resolved, so it cannot be compared.
    if rest.components().any(|c| c == Component::ParentDir) {
        return Err(format!("{} must not contain `..`", path.display()));
    }
    let mut full = existing.canonicalize().unwrap_or_else(|_| existing.into());
    full.extend(rest.components());
    if cfg!(any(windows, target_os = "macos")) {
        full = full.to_string_lossy().to_lowercase().into();
    }
    Ok(full)
}

/// Removes the folder `dir` and everything in it; a missing one is fine.
pub(crate) fn remove_if_present(dir: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("cannot remove {}: {e}", dir.display()))
        }
        _ => Ok(()),
    }
}

/// Removes the demo folder `dir`, which the caller has checked for [`MARKER`].
/// The marker goes after everything else: when something in the folder is in
/// use, it stays, and the kit still takes the folder for its own next time.
pub(crate) fn remove_demo_dir(dir: &Path) -> Result<(), String> {
    let cannot_read = |e: std::io::Error| format!("cannot read {}: {e}", dir.display());
    for entry in std::fs::read_dir(dir).map_err(cannot_read)? {
        let entry = entry.map_err(cannot_read)?;
        if entry.file_name() == MARKER {
            continue;
        }
        let path = entry.path();
        if entry.file_type().map_err(cannot_read)?.is_dir() {
            remove_if_present(&path)?;
        } else {
            // `remove_dir` is for a Windows directory link; it removes the link only.
            std::fs::remove_file(&path)
                .or_else(|e| std::fs::remove_dir(&path).map_err(|_| e))
                .map_err(|e| format!("cannot remove {}: {e}", path.display()))?;
        }
    }
    let marker = dir.join(MARKER);
    std::fs::remove_file(&marker)
        .map_err(|e| format!("cannot remove {}: {e}", marker.display()))?;
    std::fs::remove_dir(dir).map_err(|e| format!("cannot remove {}: {e}", dir.display()))
}

/// The id of the dev profile's project with a passcode, which names its
/// credential; `None` without a readable workspace.
fn todo_project_id(state: &Path) -> Option<Uuid> {
    let file = profile::config_dir(state).join("workspace.toml");
    let workspace = workspace_io::load(&WorkspacePath { file })?;
    let project = workspace
        .projects
        .iter()
        .find(|p| p.name == profile::PROJECT)?;
    Some(project.id)
}

/// How to get rid of the stored passcode of project `id`. The kit itself never
/// deletes a credential (spec §5.2).
fn credential_hint(id: Uuid, windows: bool) -> String {
    if windows {
        let name = format!("noriba-dev/passcode/{id}");
        format!("Credential Manager may still hold {name}; remove it with: cmdkey /delete:{name}")
    } else {
        "The dev keychain item `noriba-dev` holds every dev profile's passcodes and is left alone."
            .into()
    }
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
    noriba_dirs::data_local_dir().map(|d| d.join("noriba-screenshot"))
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
        Command::Clean => clean::clean(&opts.dir, &opts.state, opts.all),
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::path::Path;

    /// Makes a directory symlink; `false` (with a message) when the OS refuses.
    pub(crate) fn symlink_dir(target: &Path, link: &Path) -> bool {
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(target, link);
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_dir(target, link);
        if let Err(e) = &linked {
            eprintln!("skip: cannot create a symlink: {e}");
        }
        linked.is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_dirs_refuses_overlapping_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let outer = tmp.path().join("outer");
        let inner = outer.join("inner");
        // Once with neither folder there, once with both.
        for create in [false, true] {
            if create {
                std::fs::create_dir_all(&inner).unwrap();
            }
            for (dir, state) in [(&outer, &outer), (&inner, &outer), (&outer, &inner)] {
                assert!(check_dirs(dir, state).is_err(), "{dir:?} {state:?}");
            }
        }
    }

    #[test]
    fn check_dirs_sees_through_spelling() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        std::fs::create_dir(&state).unwrap();
        // One folder exists and the other does not yet.
        assert!(check_dirs(&state.join(".").join("demo"), &state).is_err());
        if cfg!(any(windows, target_os = "macos")) {
            assert!(check_dirs(&tmp.path().join("NEW"), &tmp.path().join("new")).is_err());
        }
    }

    #[test]
    fn check_dirs_accepts_separate_folders() {
        let tmp = tempfile::tempdir().unwrap();
        // A shared name prefix is not containment.
        let (dir, state) = (tmp.path().join("demo-state"), tmp.path().join("demo"));
        assert_eq!(check_dirs(&dir, &state), Ok(()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::create_dir(&state).unwrap();
        assert_eq!(check_dirs(&dir, &state), Ok(()));
    }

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
        if let Some(home) = noriba_dirs::home_dir() {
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
    fn the_todo_project_id_comes_from_the_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        profile::write_profile(&state, &tmp.path().join("demo")).unwrap();
        let workspace =
            std::fs::read_to_string(profile::config_dir(&state).join("workspace.toml")).unwrap();
        let id = todo_project_id(&state).unwrap();
        assert!(workspace.contains(&id.to_string()));
        assert_eq!(todo_project_id(&tmp.path().join("none")), None);
    }

    #[test]
    fn the_hint_names_the_credential_and_no_passcode() {
        let id = Uuid::new_v4();
        let windows = credential_hint(id, true);
        assert!(
            windows.contains(&format!("cmdkey /delete:noriba-dev/passcode/{id}")),
            "{windows}"
        );
        let mac = credential_hint(id, false);
        assert!(
            mac.contains("noriba-dev") && !mac.contains("cmdkey"),
            "{mac}"
        );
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
