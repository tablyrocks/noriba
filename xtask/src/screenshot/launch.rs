//! `cargo xtask screenshot launch`: build the debug noriba and start it in the
//! isolated capture environment (spec §4.3, §5.2).

use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::{Command, Stdio};

use super::{ENV_FILE, MARKER, check_dirs, debug_dir, refuse_link};

/// Variables of the launching noriba terminal that would tie the captured
/// `noriba-cli` to the outer noriba.
const ENV_REMOVED: [&str; 2] = ["NORIBA_TERMINAL_ID", "NORIBA_IPC"];

/// Variables with these prefixes are Claude Code's and its API client's. A
/// `launch` from a Claude Code session must not hand that session's identifiers
/// or messaging token to the demo `claude`, or make it think it runs inside
/// another session; an exported API key or endpoint would replace the isolated
/// login.
const CLAUDE_PREFIXES: [&[u8]; 2] = [b"CLAUDE", b"ANTHROPIC"];

/// Git identity variables, which would win over the demo repository's own
/// identity and put the user's name in the agents' commits.
const GIT_IDENTITY_REMOVED: [&str; 4] = [
    "GIT_AUTHOR_NAME",
    "GIT_AUTHOR_EMAIL",
    "GIT_COMMITTER_NAME",
    "GIT_COMMITTER_EMAIL",
];

/// Whether `name` starts with one of [`CLAUDE_PREFIXES`]; variable names ignore
/// case on Windows only.
fn is_claude_variable(name: &OsStr) -> bool {
    CLAUDE_PREFIXES.iter().any(|prefix| {
        name.as_encoded_bytes()
            .get(..prefix.len())
            .is_some_and(|start| {
                if cfg!(windows) {
                    start.eq_ignore_ascii_case(prefix)
                } else {
                    start == *prefix
                }
            })
    })
}

/// Host name shown in place of the real one in delivered message headers,
/// which noriba reads from `COMPUTERNAME` on Windows (spec §5.6).
const DEMO_HOST: &str = "demo-pc";

/// The build of the two binaries the scene runs, always into `<root>/target`
/// so that [`noriba_command`] finds them there.
pub fn build_command(root: &Path) -> Command {
    let mut cmd = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cmd.args(["build", "-p", "noriba-gui", "--bins", "--target-dir"])
        .arg(root.join("target"))
        .env_remove("CARGO_TARGET_DIR")
        // Either would leave `target/debug/noriba` stale, or build one that
        // ignores `NORIBA_DEV_PROFILE` and uses the installed data.
        .env_remove("CARGO_BUILD_TARGET")
        .env_remove("CARGO_PROFILE_DEV_DEBUG_ASSERTIONS")
        .current_dir(root);
    cmd
}

/// `<root>/target/debug` followed by the other entries of `current_path`.
fn demo_path(
    root: &Path,
    current_path: Option<&OsStr>,
) -> Result<OsString, std::env::JoinPathsError> {
    let debug = debug_dir(root);
    let rest = current_path
        .into_iter()
        .flat_map(std::env::split_paths)
        .filter(|entry| *entry != debug);
    std::env::join_paths(std::iter::once(debug.clone()).chain(rest))
}

/// The debug noriba in its capture environment, started in `dir` without a
/// shell; its terminals and agents inherit these variables (spec §4.3):
///
/// - `NORIBA_DEV_PROFILE` keeps config, data and passcodes apart from the
///   installed noriba. Only a debug build reads it, and only as an absolute
///   path, so `state` must be absolute.
/// - Of the `inherited` variable names (those of this process), every
///   `CLAUDE*` and `ANTHROPIC*` one is removed, as are the outer noriba's two.
/// - The `GIT_AUTHOR_*` and `GIT_COMMITTER_*` name and e-mail variables are
///   removed.
/// - `CLAUDE_CONFIG_DIR` gives Claude Code its own settings and login, so the
///   user's `~/.claude` is neither used nor shown.
/// - `CLAUDE_ENV_FILE` names the script `prepare` wrote; Claude Code sources it
///   before each Bash tool command, which is what gives the demo agents the
///   `noriba-cli` of this build.
/// - `CLAUDE_CODE_USE_POWERSHELL_TOOL=0` (Windows) leaves only the Bash tool:
///   the PowerShell tool would not get the `PATH` of that script.
/// - `PATH` starts with `target/debug`, which reaches the shells on macOS. On
///   Windows portable-pty rebuilds a shell's `PATH` from the registry, so this
///   alone does not reach them.
/// - `COMPUTERNAME` (Windows) hides the host name.
///
/// The same rebuild brings a `CLAUDE*` or `ANTHROPIC*` variable stored as a
/// Windows user or machine variable back into the shells; `launch` only refuses
/// a stored user `CLAUDE_CONFIG_DIR`.
pub fn noriba_command(
    root: &Path,
    dir: &Path,
    state: &Path,
    current_path: Option<&OsStr>,
    inherited: impl IntoIterator<Item = OsString>,
) -> Command {
    let exe = format!("noriba{}", std::env::consts::EXE_SUFFIX);
    let mut cmd = Command::new(debug_dir(root).join(exe));
    for name in ENV_REMOVED.into_iter().chain(GIT_IDENTITY_REMOVED) {
        cmd.env_remove(name);
    }
    // Before the `env` calls below, so that `CLAUDE_CONFIG_DIR` ends up set.
    for name in inherited {
        if is_claude_variable(&name) {
            cmd.env_remove(name);
        }
    }
    cmd.current_dir(dir)
        .env("NORIBA_DEV_PROFILE", state.join("profile"))
        .env("CLAUDE_CONFIG_DIR", state.join("claude"))
        .env("CLAUDE_ENV_FILE", state.join("claude").join(ENV_FILE))
        .env(
            "PATH",
            // `launch` has refused a root that cannot be a PATH entry.
            demo_path(root, current_path).expect("target/debug cannot be a PATH entry"),
        );
    if cfg!(windows) {
        cmd.env("COMPUTERNAME", DEMO_HOST)
            .env("CLAUDE_CODE_USE_POWERSHELL_TOOL", "0");
    }
    cmd
}

/// Whether `launch` may go on, given whether the registry query for a stored
/// `CLAUDE_CONFIG_DIR` succeeded.
fn check_stored_config_dir(query_succeeded: bool) -> Result<(), String> {
    if query_succeeded {
        return Err(
            "CLAUDE_CONFIG_DIR is stored as a Windows user variable, which would replace \
             the screenshot's own folder in noriba's shells; remove it and launch again"
                .into(),
        );
    }
    Ok(())
}

/// Whether the Windows user environment in the registry holds
/// `CLAUDE_CONFIG_DIR`: `reg query` succeeds only when the value exists.
fn query_stored_config_dir() -> Result<bool, String> {
    Command::new("reg")
        .args(["query", r"HKCU\Environment", "/v", "CLAUDE_CONFIG_DIR"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .map_err(|e| format!("cannot look up a stored CLAUDE_CONFIG_DIR: {e}"))
}

/// Builds noriba, starts it on the folders `prepare` made and waits until it is
/// closed. `root` is the workspace root.
pub fn launch(root: &Path, dir: &Path, state: &Path) -> Result<u8, String> {
    if !state.is_absolute() {
        return Err(format!(
            "the state folder {} must be an absolute path",
            state.display()
        ));
    }
    check_dirs(dir, state)?;
    refuse_link(dir)?;
    refuse_link(state)?;
    // A linked folder could run the demo on the user's own Claude Code config.
    refuse_link(&state.join("claude"))?;
    if !dir.join(MARKER).is_file()
        || !state.join("profile").is_dir()
        || !state.join("claude").join(ENV_FILE).is_file()
    {
        return Err("run `cargo xtask screenshot prepare` first".into());
    }
    if cfg!(windows) {
        check_stored_config_dir(query_stored_config_dir()?)?;
    }
    let current_path = std::env::var_os("PATH");
    demo_path(root, current_path.as_deref())
        .map_err(|e| format!("cannot put {} on PATH: {e}", debug_dir(root).display()))?;

    let status = build_command(root)
        .status()
        .map_err(|e| format!("cannot run cargo build: {e}"))?;
    if !status.success() {
        return Err(format!("cargo build failed: {status}"));
    }
    noriba_command(
        root,
        dir,
        state,
        current_path.as_deref(),
        std::env::vars_os().map(|(name, _)| name),
    )
    .spawn()
    .and_then(|mut noriba| noriba.wait())
    .map_err(|e| format!("cannot run noriba: {e}"))?;
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::super::testing::symlink_dir;
    use super::*;

    /// What `cmd` sets (`Some`) or removes (`None`) for `name`.
    fn env(cmd: &Command, name: &str) -> Option<Option<OsString>> {
        cmd.get_envs()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| v.map(OsStr::to_os_string))
    }

    #[test]
    fn noriba_gets_the_isolated_environment() {
        let tmp = tempfile::tempdir().unwrap();
        let (root, dir, state) = (
            tmp.path().join("root"),
            tmp.path().join("demo"),
            tmp.path().join("state"),
        );
        let debug = root.join("target").join("debug");
        let (first, second) = (tmp.path().join("a"), tmp.path().join("b"));
        // The debug folder is already on the inherited PATH: it must move to the front.
        let current = std::env::join_paths([&first, &debug, &second]).unwrap();

        let cmd = noriba_command(
            &root,
            &dir,
            &state,
            Some(&current),
            ["CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT"].map(OsString::from),
        );

        let exe = format!("noriba{}", std::env::consts::EXE_SUFFIX);
        assert_eq!(cmd.get_program(), debug.join(exe).as_os_str());
        assert_eq!(cmd.get_args().count(), 0);
        assert_eq!(cmd.get_current_dir(), Some(dir.as_path()));
        for (name, folder) in [
            ("NORIBA_DEV_PROFILE", "profile"),
            ("CLAUDE_CONFIG_DIR", "claude"),
        ] {
            let value = env(&cmd, name).flatten().unwrap();
            assert!(Path::new(&value).is_absolute(), "{name}");
            assert_eq!(value, state.join(folder).into_os_string(), "{name}");
        }
        let path = env(&cmd, "PATH").flatten().unwrap();
        let entries: Vec<_> = std::env::split_paths(&path).collect();
        assert_eq!(entries, [debug, first, second]);
        for name in [
            "NORIBA_TERMINAL_ID",
            "NORIBA_IPC",
            "CLAUDECODE",
            "CLAUDE_CODE_ENTRYPOINT",
        ] {
            assert_eq!(env(&cmd, name), Some(None), "{name}");
        }
        assert_eq!(
            env(&cmd, "CLAUDE_ENV_FILE"),
            Some(Some(
                state.join("claude").join("noriba-env.sh").into_os_string()
            ))
        );
        let powershell_off = cfg!(windows).then(|| Some(OsString::from("0")));
        assert_eq!(env(&cmd, "CLAUDE_CODE_USE_POWERSHELL_TOOL"), powershell_off);
        let host = cfg!(windows).then(|| Some(OsString::from("demo-pc")));
        assert_eq!(env(&cmd, "COMPUTERNAME"), host);
    }

    #[test]
    fn noriba_inherits_no_claude_variable() {
        let root = std::env::temp_dir().join("root");
        let claude = [
            "CLAUDE_CODE_SESSION_ID",
            "CLAUDE_PID",
            "CLAUDECODE",
            "CLAUDE_CONFIG_DIR",
            "CLAUDE_ENV_FILE",
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_BASE_URL",
        ];
        let others = ["PATHEXT", "MY_CLAUDE", "CLAUD", "ANTHROPI", "MY_ANTHROPIC"];
        let inherited = claude
            .iter()
            .chain(&others)
            .chain(&["claude_effort", "anthropic_model"])
            .map(OsString::from);

        let cmd = noriba_command(&root, &root, &root, None, inherited);

        let set = ["CLAUDE_CONFIG_DIR", "CLAUDE_ENV_FILE"];
        for name in claude.iter().filter(|n| !set.contains(n)) {
            assert_eq!(env(&cmd, name), Some(None), "{name}");
        }
        assert_eq!(
            env(&cmd, "CLAUDE_CONFIG_DIR"),
            Some(Some(root.join("claude").into_os_string()))
        );
        assert!(env(&cmd, "CLAUDE_ENV_FILE").flatten().is_some());
        for name in others {
            assert_eq!(env(&cmd, name), None, "{name}");
        }
        // Variable names ignore case on Windows only.
        for name in ["claude_effort", "anthropic_model"] {
            assert_eq!(env(&cmd, name), cfg!(windows).then_some(None), "{name}");
        }
    }

    #[test]
    fn noriba_inherits_no_git_identity() {
        let root = std::env::temp_dir().join("root");
        let cmd = noriba_command(&root, &root, &root, None, []);
        for name in [
            "GIT_AUTHOR_NAME",
            "GIT_AUTHOR_EMAIL",
            "GIT_COMMITTER_NAME",
            "GIT_COMMITTER_EMAIL",
        ] {
            assert_eq!(env(&cmd, name), Some(None), "{name}");
        }
    }

    #[test]
    fn noriba_gets_a_path_without_an_inherited_one() {
        let root = std::env::temp_dir().join("root");
        let cmd = noriba_command(&root, &root, &root, None, []);
        let path = env(&cmd, "PATH").flatten().unwrap();
        assert_eq!(path, root.join("target").join("debug").into_os_string());
    }

    #[test]
    fn the_build_names_both_bins_and_the_default_target_dir() {
        let root = std::env::temp_dir().join("root");
        let cmd = build_command(&root);
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        assert_eq!(cmd.get_program(), cargo);
        let args: Vec<_> = cmd.get_args().collect();
        let target = root.join("target");
        assert_eq!(
            args,
            [
                OsStr::new("build"),
                OsStr::new("-p"),
                OsStr::new("noriba-gui"),
                OsStr::new("--bins"),
                OsStr::new("--target-dir"),
                target.as_os_str(),
            ]
        );
        for name in [
            "CARGO_TARGET_DIR",
            "CARGO_BUILD_TARGET",
            "CARGO_PROFILE_DEV_DEBUG_ASSERTIONS",
        ] {
            assert_eq!(env(&cmd, name), Some(None), "{name}");
        }
        assert_eq!(cmd.get_current_dir(), Some(root.as_path()));
    }

    #[test]
    fn launch_refuses_before_prepare() {
        // `root` is empty: reaching the build would fail with another message.
        let tmp = tempfile::tempdir().unwrap();
        let (root, dir, state) = (
            tmp.path().join("root"),
            tmp.path().join("demo"),
            tmp.path().join("state"),
        );
        std::fs::create_dir_all(&root).unwrap();
        let refused = || {
            let err = launch(&root, &dir, &state).unwrap_err();
            assert!(err.contains("cargo xtask screenshot prepare"), "{err}");
        };
        refused();
        // Only the profile.
        std::fs::create_dir_all(state.join("profile")).unwrap();
        refused();
        // Only the marker.
        std::fs::remove_dir(state.join("profile")).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(MARKER), "").unwrap();
        refused();
        // Marker and profile, but no env script.
        std::fs::create_dir_all(state.join("profile")).unwrap();
        refused();
    }

    #[test]
    fn launch_refuses_a_linked_dir_or_state() {
        for linked_state in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let target = tmp.path().join("elsewhere");
            std::fs::create_dir(&target).unwrap();
            let (dir, state) = (tmp.path().join("demo"), tmp.path().join("state"));
            if !symlink_dir(&target, if linked_state { &state } else { &dir }) {
                return;
            }
            let err = launch(tmp.path(), &dir, &state).unwrap_err();
            assert!(err.contains("link"), "{err}");
        }
    }

    #[test]
    fn launch_refuses_a_linked_claude_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("elsewhere");
        std::fs::create_dir(&target).unwrap();
        let (dir, state) = (tmp.path().join("demo"), tmp.path().join("state"));
        std::fs::create_dir(&state).unwrap();
        if !symlink_dir(&target, &state.join("claude")) {
            return;
        }
        let err = launch(tmp.path(), &dir, &state).unwrap_err();
        assert!(err.contains("link"), "{err}");
    }

    #[test]
    fn launch_refuses_overlapping_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let err = launch(tmp.path(), &state.join("demo"), &state).unwrap_err();
        assert!(err.contains("overlap"), "{err}");
    }

    #[test]
    fn a_stored_config_dir_stops_the_launch() {
        // `reg query` succeeds only when the value exists.
        let err = check_stored_config_dir(true).unwrap_err();
        assert!(err.contains("CLAUDE_CONFIG_DIR"), "{err}");
        assert_eq!(check_stored_config_dir(false), Ok(()));
    }

    #[test]
    fn launch_refuses_a_relative_state_folder() {
        // noriba ignores a relative NORIBA_DEV_PROFILE and would use the installed data.
        let tmp = tempfile::tempdir().unwrap();
        let err = launch(tmp.path(), tmp.path(), Path::new("state")).unwrap_err();
        assert!(err.contains("absolute"), "{err}");
    }
}
