//! `cargo xtask screenshot launch`: build the debug noriba and start it in the
//! isolated capture environment (spec §4.3, §5.2).

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::MARKER;

/// Variables of the launching terminal that must not reach the captured one.
/// Launched from inside noriba or Claude Code, the first two would tie
/// `noriba-cli` to the outer noriba, and the last two would make the demo
/// `claude` think it runs inside another session.
const ENV_REMOVED: [&str; 4] = [
    "NORIBA_TERMINAL_ID",
    "NORIBA_IPC",
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
];

/// Host name shown in place of the real one in delivered message headers,
/// which noriba reads from `COMPUTERNAME` on Windows (spec §5.6).
const DEMO_HOST: &str = "demo-pc";

/// Where the debug build puts the binaries. This is not the folder xtask itself
/// is built into (`target/xtask`).
fn debug_dir(root: &Path) -> PathBuf {
    root.join("target").join("debug")
}

/// The build of the two binaries the scene runs, always into `<root>/target`
/// so that [`noriba_command`] finds them there.
pub fn build_command(root: &Path) -> Command {
    let mut cmd = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cmd.args(["build", "-p", "noriba-gui", "--bins", "--target-dir"])
        .arg(root.join("target"))
        .env_remove("CARGO_TARGET_DIR")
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
/// - `CLAUDE_CONFIG_DIR` gives Claude Code its own settings and login, so the
///   user's `~/.claude` is neither used nor shown.
/// - `PATH` starts with `target/debug`: the agents must call the `noriba-cli`
///   of this build, and noriba only appends its own folder to a shell's `PATH`,
///   behind an installed one.
/// - `COMPUTERNAME` (Windows) hides the host name.
pub fn noriba_command(
    root: &Path,
    dir: &Path,
    state: &Path,
    current_path: Option<&OsStr>,
) -> Command {
    let exe = format!("noriba{}", std::env::consts::EXE_SUFFIX);
    let mut cmd = Command::new(debug_dir(root).join(exe));
    for name in ENV_REMOVED {
        cmd.env_remove(name);
    }
    cmd.current_dir(dir)
        .env("NORIBA_DEV_PROFILE", state.join("profile"))
        .env("CLAUDE_CONFIG_DIR", state.join("claude"))
        .env(
            "PATH",
            // `launch` has refused a root that cannot be a PATH entry.
            demo_path(root, current_path).expect("target/debug cannot be a PATH entry"),
        );
    if cfg!(windows) {
        cmd.env("COMPUTERNAME", DEMO_HOST);
    }
    cmd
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
    if !dir.join(MARKER).is_file() || !state.join("profile").is_dir() {
        return Err("run `cargo xtask screenshot prepare` first".into());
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
    noriba_command(root, dir, state, current_path.as_deref())
        .spawn()
        .and_then(|mut noriba| noriba.wait())
        .map_err(|e| format!("cannot run noriba: {e}"))?;
    Ok(0)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::*;
    use crate::screenshot::MARKER;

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

        let cmd = noriba_command(&root, &dir, &state, Some(&current));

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
        let host = cfg!(windows).then(|| Some(OsString::from("demo-pc")));
        assert_eq!(env(&cmd, "COMPUTERNAME"), host);
    }

    #[test]
    fn noriba_gets_a_path_without_an_inherited_one() {
        let root = std::env::temp_dir().join("root");
        let cmd = noriba_command(&root, &root, &root, None);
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
        assert_eq!(env(&cmd, "CARGO_TARGET_DIR"), Some(None));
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
    }

    #[test]
    fn launch_refuses_a_relative_state_folder() {
        // noriba ignores a relative NORIBA_DEV_PROFILE and would use the installed data.
        let tmp = tempfile::tempdir().unwrap();
        let err = launch(tmp.path(), tmp.path(), Path::new("state")).unwrap_err();
        assert!(err.contains("absolute"), "{err}");
    }
}
