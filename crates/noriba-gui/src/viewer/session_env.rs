//! Environment every noriba shell gets (spec §6.2): who it is
//! (NORIBA_TERMINAL_ID), where noriba listens (NORIBA_IPC), `noriba-cli`
//! reachable at the end of PATH, and for WSL the WSLENV entries that carry
//! both across the Windows / Linux boundary.

use std::ffi::OsStr;
use std::path::PathBuf;

use noriba_pty::PtySpec;

use crate::state::ids::TerminalId;
use crate::state::shell_choice::ShellChoice;

/// What is the same for every shell of this noriba process.
#[derive(Debug, Clone)]
pub struct SessionEnvBase {
    pub ipc_endpoint: String,
    pub exe_dir: Option<PathBuf>,
}

impl SessionEnvBase {
    /// The base for the running process: `endpoint` plus the folder of the
    /// noriba executable (where `noriba-cli` lives next to it). A packaged
    /// (MSIX) noriba lives under WindowsApps, which WSL cannot execute from,
    /// so there the folder is the execution-alias one that holds the
    /// package's `noriba-cli.exe` alias (#399).
    pub fn for_this_process(endpoint: &str) -> Self {
        let exe_parent = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(std::path::Path::to_path_buf));
        #[cfg(windows)]
        let packaged = crate::platform::package_family_name().is_some();
        #[cfg(not(windows))]
        let packaged = false;
        Self {
            ipc_endpoint: endpoint.to_string(),
            exe_dir: cli_dir(
                exe_parent,
                packaged,
                std::env::var_os("LOCALAPPDATA").as_deref(),
            ),
        }
    }
}

/// The folder `noriba-cli` is reached from: the executable's own folder, or
/// when packaged `<LOCALAPPDATA>\Microsoft\WindowsApps` (the execution
/// aliases); without `LOCALAPPDATA` the executable's folder as a fallback.
fn cli_dir(
    exe_parent: Option<PathBuf>,
    packaged: bool,
    local_app_data: Option<&OsStr>,
) -> Option<PathBuf> {
    match (packaged, local_app_data) {
        (true, Some(lad)) => Some(PathBuf::from(lad).join("Microsoft").join("WindowsApps")),
        _ => exe_parent,
    }
}

/// Add the viewer environment to `spec`. Entries are appended, so they win
/// over earlier duplicates; `PATH` / `WSLENV` are only set when they change.
pub fn apply_session_env(
    spec: &mut PtySpec,
    tid: TerminalId,
    base: &SessionEnvBase,
    is_wsl: bool,
    current_path: Option<&OsStr>,
    current_wslenv: Option<&OsStr>,
) {
    spec.env
        .push(("NORIBA_TERMINAL_ID".into(), tid.into_uuid().to_string()));
    spec.env
        .push(("NORIBA_IPC".into(), base.ipc_endpoint.clone()));
    if !spec.env.iter().any(|(k, _)| k == "AGY_CLI_OSC7501") {
        spec.env.push(("AGY_CLI_OSC7501".into(), "on".into()));
    }
    if let Some(dir) = &base.exe_dir {
        let current: Vec<PathBuf> = current_path
            .map(|p| std::env::split_paths(p).collect())
            .unwrap_or_default();
        if !current.iter().any(|p| p == dir) {
            let mut all = current;
            all.push(dir.clone());
            if let Ok(joined) = std::env::join_paths(all) {
                spec.env
                    .push(("PATH".into(), joined.to_string_lossy().into_owned()));
            }
        }
    }
    if is_wsl {
        // WSL with `appendWindowsPath=false` sees no Windows PATH, so the
        // hook's `noriba-cli()` needs the exe's own path (the alias folder when
        // packaged, see `cli_dir`); `/p` in WSLENV
        // translates it to `/mnt/<drive>/...`.
        let cli = base.exe_dir.as_ref().map(|d| d.join("noriba-cli.exe"));
        if let Some(cli) = &cli {
            spec.env
                .push(("NORIBA_CLI".into(), cli.to_string_lossy().into_owned()));
        }
        let mut parts: Vec<String> = current_wslenv
            .map(|w| {
                w.to_string_lossy()
                    .split(':')
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let entries = ["NORIBA_TERMINAL_ID", "NORIBA_IPC", "AGY_CLI_OSC7501"]
            .into_iter()
            .chain(cli.is_some().then_some("NORIBA_CLI/p"));
        for entry in entries {
            let name = entry.split('/').next();
            if !parts.iter().any(|p| p.split('/').next() == name) {
                parts.push(entry.to_string());
            }
        }
        spec.env.push(("WSLENV".into(), parts.join(":")));
    }
}

/// The one entry every launch path calls: `apply_session_env` with the
/// `PATH` / `WSLENV` the child would start from and the WSL decision taken
/// from `shell`. Does nothing without a base (no IPC server).
///
/// The child's, not this process's: on Windows portable-pty rebuilds the
/// child environment from the registry, so a folder only on noriba's own
/// PATH (`cargo run` adds `target\debug`) would otherwise be judged
/// present and never passed on.
pub fn apply_for_shell(
    spec: &mut PtySpec,
    tid: TerminalId,
    shell: &ShellChoice,
    base: Option<&SessionEnvBase>,
) {
    if let Some(base) = base {
        apply_session_env(
            spec,
            tid,
            base,
            matches!(shell, ShellChoice::Wsl { .. }),
            noriba_pty::child_base_env("PATH").as_deref(),
            noriba_pty::child_base_env("WSLENV").as_deref(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    fn spec() -> PtySpec {
        PtySpec {
            exe: "sh".into(),
            args: vec![],
            cols: 80,
            rows: 24,
            cwd: None,
            env: vec![("TERM".into(), "xterm".into())],
        }
    }

    fn base() -> SessionEnvBase {
        SessionEnvBase {
            ipc_endpoint: "EP".into(),
            exe_dir: Some(PathBuf::from("/opt/noriba")),
        }
    }

    /// A packaged noriba's own folder sits under WindowsApps, which WSL cannot
    /// execute from; the execution-alias folder next to it can be run.
    #[test]
    fn cli_dir_is_the_alias_folder_only_when_packaged() {
        let parent = Some(PathBuf::from("/pkg/WindowsApps/noriba"));
        assert_eq!(
            cli_dir(parent.clone(), false, Some(OsStr::new("/lad"))),
            parent
        );
        assert_eq!(
            cli_dir(parent.clone(), true, Some(OsStr::new("/lad"))),
            Some(PathBuf::from("/lad").join("Microsoft").join("WindowsApps"))
        );
        assert_eq!(cli_dir(parent.clone(), true, None), parent);
        assert_eq!(cli_dir(None, false, None), None);
    }

    fn get<'a>(s: &'a PtySpec, k: &str) -> Option<&'a str> {
        s.env
            .iter()
            .rev()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.as_str())
    }

    #[test]
    fn terminal_id_and_endpoint_are_added_and_existing_env_is_kept() {
        let mut s = spec();
        let tid = TerminalId::new();
        apply_session_env(
            &mut s,
            tid,
            &base(),
            false,
            Some(OsStr::new("/usr/bin")),
            None,
        );
        assert_eq!(get(&s, "TERM"), Some("xterm"));
        assert_eq!(
            get(&s, "NORIBA_TERMINAL_ID"),
            Some(tid.into_uuid().to_string().as_str())
        );
        assert_eq!(get(&s, "NORIBA_IPC"), Some("EP"));
    }

    #[test]
    fn agy_cli_osc7501_is_added_by_default() {
        let mut s = spec();
        apply_session_env(&mut s, TerminalId::new(), &base(), false, None, None);
        assert_eq!(get(&s, "AGY_CLI_OSC7501"), Some("on"));
    }

    #[test]
    fn agy_cli_osc7501_preserves_existing_value() {
        let mut s = spec();
        s.env.push(("AGY_CLI_OSC7501".into(), "off".into()));
        apply_session_env(&mut s, TerminalId::new(), &base(), false, None, None);
        assert_eq!(get(&s, "AGY_CLI_OSC7501"), Some("off"));
    }

    #[test]
    fn exe_dir_is_appended_to_path_once() {
        let sep = if cfg!(windows) { ";" } else { ":" };
        let mut s = spec();
        apply_session_env(
            &mut s,
            TerminalId::new(),
            &base(),
            false,
            Some(OsStr::new("/usr/bin")),
            None,
        );
        assert_eq!(
            get(&s, "PATH"),
            Some(format!("/usr/bin{sep}/opt/noriba").as_str())
        );
        let mut s = spec();
        let already = format!("/opt/noriba{sep}/usr/bin");
        apply_session_env(
            &mut s,
            TerminalId::new(),
            &base(),
            false,
            Some(OsStr::new(&already)),
            None,
        );
        assert_eq!(get(&s, "PATH"), None, "unchanged PATH is not re-set");
    }

    #[test]
    fn wsl_sessions_extend_wslenv_keeping_the_users_entries() {
        let mut s = spec();
        apply_session_env(
            &mut s,
            TerminalId::new(),
            &base(),
            true,
            None,
            Some(OsStr::new("FOO/u")),
        );
        assert_eq!(
            get(&s, "WSLENV"),
            Some("FOO/u:NORIBA_TERMINAL_ID:NORIBA_IPC:AGY_CLI_OSC7501:NORIBA_CLI/p")
        );
        let mut s = spec();
        apply_session_env(&mut s, TerminalId::new(), &base(), true, None, None);
        assert_eq!(
            get(&s, "WSLENV"),
            Some("NORIBA_TERMINAL_ID:NORIBA_IPC:AGY_CLI_OSC7501:NORIBA_CLI/p")
        );
        let mut s = spec();
        apply_session_env(
            &mut s,
            TerminalId::new(),
            &base(),
            false,
            None,
            Some(OsStr::new("FOO")),
        );
        assert_eq!(
            get(&s, "WSLENV"),
            None,
            "non-WSL sessions leave WSLENV alone"
        );
    }

    /// WSL with `appendWindowsPath=false` sees no Windows PATH, so the hook
    /// cannot find `noriba-cli.exe` there: the exe's own path is passed as
    /// NORIBA_CLI, translated to `/mnt/<drive>/...` by WSLENV's `/p` flag.
    #[test]
    fn wsl_sessions_get_the_cli_path_translated_through_wslenv() {
        let mut s = spec();
        apply_session_env(&mut s, TerminalId::new(), &base(), true, None, None);
        let want = PathBuf::from("/opt/noriba").join("noriba-cli.exe");
        assert_eq!(get(&s, "NORIBA_CLI"), Some(want.to_str().unwrap()));
        let wslenv = get(&s, "WSLENV").unwrap();
        assert!(wslenv.split(':').any(|p| p == "NORIBA_CLI/p"), "{wslenv}");

        // A user WSLENV entry for the same name is not duplicated.
        let mut s = spec();
        apply_session_env(
            &mut s,
            TerminalId::new(),
            &base(),
            true,
            None,
            Some(OsStr::new("NORIBA_CLI/p")),
        );
        let wslenv = get(&s, "WSLENV").unwrap();
        assert_eq!(wslenv.matches("NORIBA_CLI").count(), 1, "{wslenv}");

        // Not WSL, or no exe folder: no NORIBA_CLI.
        let mut s = spec();
        apply_session_env(&mut s, TerminalId::new(), &base(), false, None, None);
        assert_eq!(get(&s, "NORIBA_CLI"), None);
        let no_dir = SessionEnvBase {
            ipc_endpoint: "EP".into(),
            exe_dir: None,
        };
        let mut s = spec();
        apply_session_env(&mut s, TerminalId::new(), &no_dir, true, None, None);
        assert_eq!(get(&s, "NORIBA_CLI"), None);
        assert_eq!(
            get(&s, "WSLENV"),
            Some("NORIBA_TERMINAL_ID:NORIBA_IPC:AGY_CLI_OSC7501"),
            "nothing to translate without an exe folder"
        );
    }

    /// On Windows portable-pty rebuilds a child's environment from the
    /// registry, so a folder on noriba's own PATH (e.g. the one `cargo run`
    /// adds) is not on the child's: the PATH handed to the child must be
    /// the child's base PATH plus the exe folder, not noriba's own PATH.
    /// (Under `cargo test` the test binary's folder is on noriba's own PATH
    /// but not on the registry's, which is exactly the `cargo run` case.)
    #[cfg(windows)]
    #[test]
    fn exe_dir_is_appended_when_only_noribas_own_path_has_it() {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let child: Vec<PathBuf> = noriba_pty::child_base_env("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        assert!(
            !child.iter().any(|p| p == &dir),
            "precondition: {} is not on the registry PATH",
            dir.display()
        );
        let base = SessionEnvBase {
            ipc_endpoint: "EP".into(),
            exe_dir: Some(dir.clone()),
        };
        let mut s = spec();
        apply_for_shell(
            &mut s,
            TerminalId::new(),
            &ShellChoice::PowerShell7,
            Some(&base),
        );
        let path = get(&s, "PATH").expect("PATH is passed to the child");
        let mut want = child;
        want.push(dir);
        assert_eq!(
            std::env::split_paths(path).collect::<Vec<_>>(),
            want,
            "the child's base PATH with the exe folder at the end"
        );
    }
}
