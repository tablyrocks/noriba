//! IPC handlers for opening and closing terminals from `noriba-cli`.

use std::path::{Path, PathBuf};

use noriba_messaging::discovery::validate_role;
use noriba_pty::PtySpec;
use noriba_viewer::protocol::{IpcRequest, IpcResponse};

use super::App;
use super::messaging::tid_and_project_of;
use super::terminal_ops::TerminalActivation;
use crate::state::ids::TerminalId;
use crate::state::project::Project;
use crate::state::shell_choice::ShellChoice;
use crate::state::shell_choice::command_spec::{
    posix_command_line, synthesize_posix_command, synthesize_powershell_command,
};

impl App {
    /// Answer a `TerminalOpen` or `TerminalClose` request from `noriba-cli`.
    pub fn answer_terminal_request(&mut self, req: IpcRequest) -> IpcResponse {
        match req {
            IpcRequest::TerminalOpen {
                terminal,
                shell,
                cwd,
                command,
                close_on_exit,
                role,
                desc,
                auto_enter,
                raw,
                share_screen,
                background,
            } => self.answer_terminal_open(
                &terminal,
                shell.as_deref(),
                cwd,
                command,
                close_on_exit,
                role,
                desc,
                auto_enter,
                raw,
                share_screen,
                background,
            ),
            IpcRequest::TerminalClose {
                terminal,
                target_id,
            } => self.answer_terminal_close(&terminal, &target_id),
            _ => IpcResponse::err("unsupported terminal request"),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn answer_terminal_open(
        &mut self,
        terminal: &str,
        shell: Option<&str>,
        cwd: Option<PathBuf>,
        command: Vec<String>,
        close_on_exit: bool,
        role: Option<String>,
        desc: Option<String>,
        auto_enter: bool,
        raw: bool,
        share_screen: bool,
        background: bool,
    ) -> IpcResponse {
        if let Some(r) = role.as_deref()
            && let Err(e) = validate_role(r)
        {
            return IpcResponse::err(format!("invalid role: {e}"));
        }
        if !share_screen && role.is_none() {
            return IpcResponse::err("--no-screen needs --role");
        }
        let Some((caller_tid, pid)) = tid_and_project_of(terminal, &self.state) else {
            return IpcResponse::err("unknown terminal");
        };

        let (terminals_count, caller_default, caller_cwd) = {
            let Some(project) = self.state.projects.iter().find(|p| p.id == pid) else {
                return IpcResponse::err("project not found");
            };
            let count = project.terminals.len();
            let caller = project.terminals.iter().find(|t| t.id == caller_tid);
            let default_shell = caller.map(|t| t.shell.clone()).unwrap_or_else(|| {
                #[cfg(target_os = "windows")]
                {
                    ShellChoice::PowerShell7
                }
                #[cfg(not(target_os = "windows"))]
                {
                    ShellChoice::LoginShell
                }
            });
            let cwd = caller.and_then(|t| t.cwd.clone());
            (count, default_shell, cwd)
        };

        if terminals_count >= 32 {
            return IpcResponse::err("terminal limit reached (maximum 32 terminals per project)");
        }

        if role.is_some()
            && let Err(reason) = self.ensure_messaging_host(pid)
        {
            return IpcResponse::err(reason);
        }

        let shell_choice = match parse_shell_choice(shell, caller_default) {
            Ok(c) => c,
            Err(e) => return IpcResponse::err(e),
        };

        let target_cwd = cwd.or(caller_cwd);

        let (cols, rows) = self
            .active_session()
            .map(|s| (s.cols(), s.rows()))
            .unwrap_or((80, 24));
        let (mut pty_spec, init) =
            self.launch_spec(&shell_choice, cols, rows, target_cwd.as_deref());

        if !command.is_empty() {
            let hook_dir = crate::shell_integration::hook_dir_if_complete(self.hook_dir.as_deref());
            apply_command_to_pty_spec(
                &mut pty_spec,
                &shell_choice,
                &command,
                close_on_exit,
                hook_dir,
            );
        }

        let activation = if background {
            TerminalActivation::Background
        } else {
            TerminalActivation::Foreground
        };
        let new_tid =
            match self.spawn_terminal_custom(pid, shell_choice, pty_spec, init, activation) {
                Ok(tid) => tid,
                Err(e) => return IpcResponse::err(format!("failed to spawn terminal: {e}")),
            };
        if !command.is_empty() {
            self.gate_terminal(new_tid, std::time::Instant::now());
        }

        if let Some(role) = role {
            if let Some(messaging) = self.messaging.get_mut(&pid) {
                if let Err(e) = messaging.join(
                    new_tid,
                    &role,
                    desc.as_deref(),
                    auto_enter,
                    raw,
                    share_screen,
                ) {
                    return IpcResponse::err(format!("failed to join messaging: {e}"));
                }
                if let Some(t) = self.state.find_terminal_mut(new_tid) {
                    t.messaging = Some(noriba_config::workspace::PersistedMessagingJoin {
                        role,
                        desc,
                        auto_enter,
                        raw,
                        share_screen,
                    });
                }
            } else {
                return IpcResponse::err(self.no_host_reason(pid));
            }
        }

        self.mark_dirty();
        self.invalidate();
        IpcResponse::ok_with_data(new_tid.to_string())
    }

    fn answer_terminal_close(&mut self, terminal: &str, target_id: &str) -> IpcResponse {
        let Some((_caller_tid, pid)) = tid_and_project_of(terminal, &self.state) else {
            return IpcResponse::err("unknown terminal");
        };
        let target_tid = {
            let Some(project) = self.state.projects.iter().find(|p| p.id == pid) else {
                return IpcResponse::err("project not found");
            };
            match resolve_target_terminal(target_id, project) {
                Ok(tid) => tid,
                Err(e) => return IpcResponse::err(e),
            }
        };

        self.close_terminal(target_tid);
        self.invalidate();
        IpcResponse::ok()
    }
}

fn parse_shell_choice(
    shell: Option<&str>,
    caller_default: ShellChoice,
) -> Result<ShellChoice, String> {
    match shell {
        None => Ok(caller_default),
        Some("pwsh") => Ok(ShellChoice::PowerShell7),
        Some("powershell") => Ok(ShellChoice::PowerShell5),
        Some("wsl") => Ok(ShellChoice::Wsl { distribution: None }),
        Some("login") => Ok(ShellChoice::LoginShell),
        Some(s) if s.starts_with("wsl:") => {
            let distro = s.strip_prefix("wsl:").unwrap();
            let distro = if distro.is_empty() {
                None
            } else {
                Some(distro.to_string())
            };
            Ok(ShellChoice::Wsl {
                distribution: distro,
            })
        }
        Some(other) => Err(format!("unknown shell: {other}")),
    }
}

/// Make the launch in `pty_spec` run `command`. `wsl_hook_dir` is the
/// shell-integration hook folder (`hook_dir_if_complete`), used to rebuild
/// the WSL wrapper around the command when the launch carries one.
fn apply_command_to_pty_spec(
    pty_spec: &mut PtySpec,
    shell_choice: &ShellChoice,
    command: &[String],
    close_on_exit: bool,
    wsl_hook_dir: Option<&Path>,
) {
    match shell_choice {
        ShellChoice::PowerShell5 | ShellChoice::PowerShell7 => {
            if close_on_exit {
                pty_spec.args.retain(|a| a != "-NoExit");
            }
            if let Some(pos) = pty_spec.args.iter().position(|a| a == "-Command") {
                if pos + 1 < pty_spec.args.len() {
                    let old = pty_spec.args[pos + 1].to_string_lossy();
                    let synthesized = synthesize_powershell_command(&old, command);
                    pty_spec.args[pos + 1] = synthesized.into();
                } else {
                    let synthesized = synthesize_powershell_command("", command);
                    pty_spec.args.push(synthesized.into());
                }
            } else {
                let synthesized = synthesize_powershell_command("", command);
                pty_spec.args.push("-Command".into());
                pty_spec.args.push(synthesized.into());
            }
        }
        ShellChoice::LoginShell => {
            pty_spec.args = vec![
                "-l".into(),
                "-c".into(),
                synthesize_posix_command(command, close_on_exit).into(),
            ];
        }
        ShellChoice::Wsl { .. } => {
            // `--exec sh -c <wrapper>` is there only when the launch has
            // shell integration; the wrapper is then rebuilt around the
            // command so its PATH export and integrated shell survive.
            let wrapped = pty_spec.args.iter().position(|a| a == "--exec");
            if let Some(pos) = wrapped {
                pty_spec.args.truncate(pos);
            }
            let body = wrapped
                .and(wsl_hook_dir)
                .and_then(|dir| {
                    crate::shell_integration::wsl_sh_c_command_wrapper(
                        dir,
                        &posix_command_line(command),
                        close_on_exit,
                    )
                })
                .unwrap_or_else(|| synthesize_posix_command(command, close_on_exit));
            pty_spec.args.push("--exec".into());
            pty_spec.args.push("sh".into());
            pty_spec.args.push("-c".into());
            pty_spec.args.push(body.into());
        }
    }
}

pub(super) fn resolve_target_terminal(
    target_id: &str,
    project: &Project,
) -> Result<TerminalId, String> {
    let target_lower = target_id.to_ascii_lowercase();
    // 1. Exact match (case-insensitive UUID string)
    if let Some(t) = project
        .terminals
        .iter()
        .find(|t| t.id.to_string().to_ascii_lowercase() == target_lower)
    {
        return Ok(t.id);
    }
    // 2. Prefix match (require at least 8 chars)
    if target_id.len() < 8 {
        return Err(format!("terminal not found: {target_id}"));
    }
    let matches: Vec<TerminalId> = project
        .terminals
        .iter()
        .filter(|t| {
            t.id.to_string()
                .to_ascii_lowercase()
                .starts_with(&target_lower)
        })
        .map(|t| t.id)
        .collect();
    match matches.len() {
        1 => Ok(matches[0]),
        0 => Err(format!("terminal not found: {target_id}")),
        _ => Err(format!(
            "ambiguous terminal prefix '{target_id}' (matches {} terminals)",
            matches.len()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::state::ids::TerminalId;
    use crate::state::project::TerminalSpec;

    #[test]
    fn answer_terminal_open_creates_terminal_and_returns_id() {
        let mut app = App::create_test();
        let caller_tid = app.active_terminal().expect("test app has active terminal");
        let req = IpcRequest::TerminalOpen {
            terminal: caller_tid.to_string(),
            shell: None,
            cwd: None,
            command: vec![],
            close_on_exit: false,
            role: None,
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: true,
            background: false,
        };
        let resp = app.answer_terminal_request(req);
        assert!(resp.ok, "error: {:?}", resp.error);
        let new_id_str = resp.data.expect("returns id in data");
        let new_tid: TerminalId = new_id_str.parse().expect("valid uuid");
        assert_ne!(new_tid, caller_tid);
        assert!(app.has_terminal(new_tid));
    }

    #[test]
    fn test_terminal_open_background_keeps_active_terminal() {
        let mut app = App::create_test();
        let caller_tid = app.active_terminal().expect("test app has active terminal");
        let req = IpcRequest::TerminalOpen {
            terminal: caller_tid.to_string(),
            shell: None,
            cwd: None,
            command: vec![],
            close_on_exit: false,
            role: None,
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: true,
            background: true,
        };
        let resp = app.answer_terminal_request(req);
        assert!(resp.ok, "error: {:?}", resp.error);
        let new_tid: TerminalId = resp.data.expect("returns id").parse().expect("valid uuid");
        assert!(app.has_terminal(new_tid));
        assert_eq!(app.active_terminal(), Some(caller_tid));
    }

    #[test]
    fn terminal_open_background_does_not_switch_to_callers_project_from_empty_one() {
        let mut app = App::create_test();
        let caller_tid = app.active_terminal().expect("test app has active terminal");
        let empty = app.state_mut().add_project("empty".into());
        app.state_mut().set_active_project(empty);
        assert_eq!(app.state().active_terminal, None);
        let req = IpcRequest::TerminalOpen {
            terminal: caller_tid.to_string(),
            shell: None,
            cwd: None,
            command: vec![],
            close_on_exit: false,
            role: None,
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: true,
            background: true,
        };
        let resp = app.answer_terminal_request(req);
        assert!(resp.ok, "error: {:?}", resp.error);
        assert_eq!(app.state().active_project, Some(empty));
        assert_eq!(app.state().active_terminal, None);
    }

    #[test]
    fn answer_terminal_open_with_unknown_caller_fails() {
        let mut app = App::create_test();
        let fake_tid = TerminalId::new();
        let req = IpcRequest::TerminalOpen {
            terminal: fake_tid.to_string(),
            shell: None,
            cwd: None,
            command: vec![],
            close_on_exit: false,
            role: None,
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: true,
            background: false,
        };
        let resp = app.answer_terminal_request(req);
        assert!(!resp.ok);
        assert_eq!(resp.error.as_deref(), Some("unknown terminal"));
    }

    #[test]
    fn answer_terminal_open_no_screen_without_role_is_refused_and_spawns_nothing() {
        let mut app = App::create_test();
        let caller_tid = app.active_terminal().unwrap();
        let pid = app.state().active_project.unwrap();
        let count = |app: &App| {
            app.state()
                .projects
                .iter()
                .find(|p| p.id == pid)
                .unwrap()
                .terminals
                .len()
        };
        let before = count(&app);
        let spawns_before = app.test_fake_spawns().len();
        let req = IpcRequest::TerminalOpen {
            terminal: caller_tid.to_string(),
            shell: None,
            cwd: None,
            command: vec![],
            close_on_exit: false,
            role: None,
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: false,
            background: false,
        };
        let resp = app.answer_terminal_request(req);
        assert!(!resp.ok);
        assert_eq!(resp.error.as_deref(), Some("--no-screen needs --role"));
        assert_eq!(count(&app), before);
        assert_eq!(app.test_fake_spawns().len(), spawns_before);
    }

    #[test]
    fn answer_terminal_open_no_screen_with_role_still_joins() {
        let mut app = App::create_test();
        let caller_tid = app.active_terminal().unwrap();
        let req = IpcRequest::TerminalOpen {
            terminal: caller_tid.to_string(),
            shell: None,
            cwd: None,
            command: vec![],
            close_on_exit: false,
            role: Some("worker".into()),
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: false,
            background: false,
        };
        let resp = app.answer_terminal_request(req);
        assert!(resp.ok, "error: {:?}", resp.error);
    }

    #[test]
    fn answer_terminal_open_unknown_shell_fails() {
        let mut app = App::create_test();
        let caller_tid = app.active_terminal().unwrap();
        let req = IpcRequest::TerminalOpen {
            terminal: caller_tid.to_string(),
            shell: Some("nonexistent_shell".into()),
            cwd: None,
            command: vec![],
            close_on_exit: false,
            role: None,
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: true,
            background: false,
        };
        let resp = app.answer_terminal_request(req);
        assert!(!resp.ok);
        assert!(
            resp.error
                .unwrap()
                .contains("unknown shell: nonexistent_shell")
        );
    }

    #[test]
    fn answer_terminal_open_runaway_guard_rejects_33rd_terminal() {
        let mut app = App::create_test();
        let caller_tid = app.active_terminal().unwrap();
        let pid = app.state().active_project.unwrap();

        // Seed project with 32 terminals
        let project = app
            .state_mut()
            .projects
            .iter_mut()
            .find(|p| p.id == pid)
            .unwrap();
        while project.terminals.len() < 32 {
            let tid = TerminalId::new();
            project.terminals.push(TerminalSpec::plant_with_id(
                tid,
                ShellChoice::PowerShell7,
                None,
            ));
        }
        assert_eq!(project.terminals.len(), 32);

        let req = IpcRequest::TerminalOpen {
            terminal: caller_tid.to_string(),
            shell: None,
            cwd: None,
            command: vec![],
            close_on_exit: false,
            role: None,
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: true,
            background: false,
        };
        let resp = app.answer_terminal_request(req);
        assert!(!resp.ok);
        assert_eq!(
            resp.error.as_deref(),
            Some("terminal limit reached (maximum 32 terminals per project)")
        );
    }

    #[test]
    fn answer_terminal_open_with_role_joins_messaging() {
        let mut app = App::create_test();
        let caller_tid = app.active_terminal().unwrap();
        let req = IpcRequest::TerminalOpen {
            terminal: caller_tid.to_string(),
            shell: None,
            cwd: None,
            command: vec![],
            close_on_exit: false,
            role: Some("worker".into()),
            desc: Some("test description".into()),
            auto_enter: true,
            raw: false,
            share_screen: true,
            background: false,
        };
        let resp = app.answer_terminal_request(req);
        assert!(resp.ok, "error: {:?}", resp.error);
        let new_tid: TerminalId = resp.data.unwrap().parse().unwrap();
        let spec = app.state().find_terminal(new_tid).unwrap();
        let join = spec.messaging.as_ref().expect("has messaging join");
        assert_eq!(join.role, "worker");
        assert_eq!(join.desc.as_deref(), Some("test description"));
    }

    #[test]
    fn answer_terminal_close_exact_id_removes_terminal() {
        let mut app = App::create_test();
        let caller_tid = app.active_terminal().unwrap();

        // First open a terminal
        let open_req = IpcRequest::TerminalOpen {
            terminal: caller_tid.to_string(),
            shell: None,
            cwd: None,
            command: vec![],
            close_on_exit: false,
            role: None,
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: true,
            background: false,
        };
        let open_resp = app.answer_terminal_request(open_req);
        let new_id_str = open_resp.data.unwrap();
        let new_tid: TerminalId = new_id_str.parse().unwrap();
        assert!(app.has_terminal(new_tid));

        // Now close it by exact UUID
        let close_req = IpcRequest::TerminalClose {
            terminal: caller_tid.to_string(),
            target_id: new_id_str,
        };
        let close_resp = app.answer_terminal_request(close_req);
        assert!(close_resp.ok, "error: {:?}", close_resp.error);
        assert!(!app.has_terminal(new_tid));
    }

    #[test]
    fn answer_terminal_close_prefix_matching() {
        let mut app = App::create_test();
        let caller_tid = app.active_terminal().unwrap();

        let open_req = IpcRequest::TerminalOpen {
            terminal: caller_tid.to_string(),
            shell: None,
            cwd: None,
            command: vec![],
            close_on_exit: false,
            role: None,
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: true,
            background: false,
        };
        let open_resp = app.answer_terminal_request(open_req);
        let new_id_str = open_resp.data.unwrap();
        let new_tid: TerminalId = new_id_str.parse().unwrap();
        assert!(app.has_terminal(new_tid));

        // Close by 8-char prefix
        let prefix = &new_id_str[..8];
        let close_req = IpcRequest::TerminalClose {
            terminal: caller_tid.to_string(),
            target_id: prefix.to_string(),
        };
        let close_resp = app.answer_terminal_request(close_req);
        assert!(close_resp.ok, "error: {:?}", close_resp.error);
        assert!(!app.has_terminal(new_tid));
    }

    #[test]
    fn answer_terminal_close_short_prefix_fails() {
        let mut app = App::create_test();
        let caller_tid = app.active_terminal().unwrap();

        let close_req = IpcRequest::TerminalClose {
            terminal: caller_tid.to_string(),
            target_id: "abc".to_string(),
        };
        let close_resp = app.answer_terminal_request(close_req);
        assert!(!close_resp.ok);
        assert!(close_resp.error.unwrap().contains("terminal not found"));
    }

    #[test]
    fn answer_terminal_close_unknown_terminal_fails() {
        let mut app = App::create_test();
        let caller_tid = app.active_terminal().unwrap();

        let close_req = IpcRequest::TerminalClose {
            terminal: caller_tid.to_string(),
            target_id: "00000000-0000-0000-0000-000000000000".to_string(),
        };
        let close_resp = app.answer_terminal_request(close_req);
        assert!(!close_resp.ok);
        assert!(close_resp.error.unwrap().contains("terminal not found"));
    }

    #[test]
    fn answer_terminal_close_ambiguous_prefix_fails() {
        let mut app = App::create_test();
        let caller_tid = app.active_terminal().unwrap();
        let pid = app.state().active_project.unwrap();

        // Seed two terminals with identical prefix
        let tid1: TerminalId = "aaaaaaaa-1111-4000-8000-000000000001".parse().unwrap();
        let tid2: TerminalId = "aaaaaaaa-2222-4000-8000-000000000002".parse().unwrap();

        let project = app
            .state_mut()
            .projects
            .iter_mut()
            .find(|p| p.id == pid)
            .unwrap();
        project.terminals.push(TerminalSpec::plant_with_id(
            tid1,
            ShellChoice::PowerShell7,
            None,
        ));
        project.terminals.push(TerminalSpec::plant_with_id(
            tid2,
            ShellChoice::PowerShell7,
            None,
        ));

        let close_req = IpcRequest::TerminalClose {
            terminal: caller_tid.to_string(),
            target_id: "aaaaaaaa".to_string(),
        };
        let close_resp = app.answer_terminal_request(close_req);
        assert!(!close_resp.ok);
        assert!(
            close_resp
                .error
                .unwrap()
                .contains("ambiguous terminal prefix 'aaaaaaaa'")
        );
    }

    #[test]
    fn answer_terminal_open_with_explicit_cwd() {
        let mut app = App::create_test();
        let caller_tid = app.active_terminal().unwrap();
        let custom_cwd = PathBuf::from(r"C:\test\custom_dir");

        let req = IpcRequest::TerminalOpen {
            terminal: caller_tid.to_string(),
            shell: Some("pwsh".into()),
            cwd: Some(custom_cwd.clone()),
            command: vec![],
            close_on_exit: false,
            role: None,
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: true,
            background: false,
        };
        let resp = app.answer_terminal_request(req);
        assert!(resp.ok);
        let new_tid: TerminalId = resp.data.unwrap().parse().unwrap();
        let spec = app.state().find_terminal(new_tid).unwrap();
        assert_eq!(spec.cwd.as_ref(), Some(&custom_cwd));
    }

    #[test]
    fn answer_terminal_open_powershell_command_synthesis() {
        let mut app = App::create_test();
        let caller_tid = app.active_terminal().unwrap();

        // When close_on_exit is false: -NoExit is kept
        let req1 = IpcRequest::TerminalOpen {
            terminal: caller_tid.to_string(),
            shell: Some("pwsh".into()),
            cwd: None,
            command: vec!["cargo".into(), "test".into()],
            close_on_exit: false,
            role: None,
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: true,
            background: false,
        };
        let resp1 = app.answer_terminal_request(req1);
        assert!(resp1.ok);
        let last_spawn = app.test_fake_spawns().last().unwrap();
        assert!(last_spawn.args.iter().any(|a| a == "-NoExit"));
        let cmd_arg = last_spawn
            .args
            .iter()
            .position(|a| a == "-Command")
            .unwrap();
        let cmd_str = last_spawn.args[cmd_arg + 1].to_str().unwrap();
        assert!(cmd_str.ends_with("& 'cargo' 'test'"));

        // When close_on_exit is true: -NoExit is removed
        let req2 = IpcRequest::TerminalOpen {
            terminal: caller_tid.to_string(),
            shell: Some("pwsh".into()),
            cwd: None,
            command: vec!["echo".into(), "done".into()],
            close_on_exit: true,
            role: None,
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: true,
            background: false,
        };
        let resp2 = app.answer_terminal_request(req2);
        assert!(resp2.ok);
        let last_spawn2 = app.test_fake_spawns().last().unwrap();
        assert!(!last_spawn2.args.iter().any(|a| a == "-NoExit"));
        let cmd_arg2 = last_spawn2
            .args
            .iter()
            .position(|a| a == "-Command")
            .unwrap();
        let cmd_str2 = last_spawn2.args[cmd_arg2 + 1].to_str().unwrap();
        assert!(cmd_str2.ends_with("& 'echo' 'done'"));
    }

    const HOOK: &str = r"C:\Users\me\AppData\Local\noriba\shell-integration";
    const BIN_EXPORT: &str =
        "export PATH=\"$PATH\":'/mnt/c/Users/me/AppData/Local/noriba/shell-integration/bin'; ";

    /// A WSL launch spec as `launch_spec` builds it, with or without the
    /// shell-integration wrapper.
    fn wsl_spec(integration: bool) -> PtySpec {
        let shell = ShellChoice::Wsl {
            distribution: Some("Ubuntu".into()),
        };
        let cwd = std::path::Path::new("/home/me");
        shell
            .to_pty_spec(
                80,
                24,
                Some(cwd),
                integration,
                Some(std::path::Path::new(HOOK)),
                None,
            )
            .0
    }

    fn wsl_body(spec: &PtySpec) -> String {
        let execs = spec.args.iter().filter(|a| *a == "--exec").count();
        assert_eq!(execs, 1, "{:?}", spec.args);
        let pos = spec.args.iter().position(|a| a == "--exec").unwrap();
        assert_eq!(spec.args[pos + 1], "sh");
        assert_eq!(spec.args[pos + 2], "-c");
        assert_eq!(spec.args.len(), pos + 4, "{:?}", spec.args);
        spec.args[pos + 3].to_str().unwrap().to_string()
    }

    /// With the integration wrapper, a command keeps the wrapper's PATH
    /// export (`noriba-cli` stays runnable) and, unless the tab closes on
    /// exit, returns to the integrated shell (OSC 133 / OSC 7 hooks) rather
    /// than a plain `exec $SHELL -l`.
    #[test]
    fn wsl_command_keeps_the_integration_wrapper() {
        let mut spec = wsl_spec(true);
        let cmd = vec![
            "claude".to_string(),
            "--model".to_string(),
            "it's".to_string(),
        ];
        apply_command_to_pty_spec(
            &mut spec,
            &ShellChoice::Wsl {
                distribution: Some("Ubuntu".into()),
            },
            &cmd,
            false,
            Some(std::path::Path::new(HOOK)),
        );
        assert_eq!(&spec.args[..4], ["--cd", "/home/me", "-d", "Ubuntu"]);
        let body = wsl_body(&spec);
        assert!(
            body.starts_with(&format!(
                "{BIN_EXPORT}( 'claude' '--model' 'it'\\''s' ) || true; "
            )),
            "{body}"
        );
        assert!(body.contains("case \"$SHELL_PATH\""), "{body}");
        assert!(body.contains("--rcfile '"), "{body}");
        assert!(!body.contains("exec $SHELL -l"), "{body}");
    }

    #[test]
    fn wsl_command_closing_on_exit_keeps_only_the_path_export() {
        let mut spec = wsl_spec(true);
        apply_command_to_pty_spec(
            &mut spec,
            &ShellChoice::Wsl {
                distribution: Some("Ubuntu".into()),
            },
            &["make".to_string()],
            true,
            Some(std::path::Path::new(HOOK)),
        );
        assert_eq!(wsl_body(&spec), format!("{BIN_EXPORT}'make'"));
    }

    /// Without the wrapper (integration off) the command runs as before.
    #[test]
    fn wsl_command_without_the_wrapper_runs_plainly() {
        let mut spec = wsl_spec(false);
        apply_command_to_pty_spec(
            &mut spec,
            &ShellChoice::Wsl {
                distribution: Some("Ubuntu".into()),
            },
            &["make".to_string()],
            false,
            Some(std::path::Path::new(HOOK)),
        );
        assert_eq!(wsl_body(&spec), "( 'make' ) || true; exec $SHELL -l");
    }
}
