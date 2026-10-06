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
    /// noriba executable (where `noriba-cli` lives next to it).
    pub fn for_this_process(endpoint: &str) -> Self {
        Self {
            ipc_endpoint: endpoint.to_string(),
            exe_dir: std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(std::path::Path::to_path_buf)),
        }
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
        let mut parts: Vec<String> = current_wslenv
            .map(|w| {
                w.to_string_lossy()
                    .split(':')
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        for k in ["NORIBA_TERMINAL_ID", "NORIBA_IPC"] {
            if !parts.iter().any(|p| p.split('/').next() == Some(k)) {
                parts.push(k.to_string());
            }
        }
        spec.env.push(("WSLENV".into(), parts.join(":")));
    }
}

/// The one entry every launch path calls: `apply_session_env` with this
/// process's `PATH` / `WSLENV` and the WSL decision taken from `shell`.
/// Does nothing without a base (no IPC server).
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
            std::env::var_os("PATH").as_deref(),
            std::env::var_os("WSLENV").as_deref(),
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
            Some("FOO/u:NORIBA_TERMINAL_ID:NORIBA_IPC")
        );
        let mut s = spec();
        apply_session_env(&mut s, TerminalId::new(), &base(), true, None, None);
        assert_eq!(get(&s, "WSLENV"), Some("NORIBA_TERMINAL_ID:NORIBA_IPC"));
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
}
