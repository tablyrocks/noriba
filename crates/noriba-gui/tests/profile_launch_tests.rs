//! Profile launch: an agent profile runs its command inside the shell and
//! exits with it; a plain-shell profile is exactly the legacy launch
//! (`launch_spec`: UTF-8 console, `-NoExit`, shell integration hook).

use std::path::PathBuf;

use noriba_config::{PersistedShellChoice, Profile};
use noriba_gui::app::App;
use noriba_gui::app::terminal_ops::agent_pty_spec;
use noriba_gui::state::persist::snapshot;
use noriba_gui::state::project::TerminalStatus;
use noriba_gui::state::shell_choice::ShellChoice;
use noriba_gui::widget_id::NewTerminalShell;
use noriba_pty::{ProcessExitStatus, PtySpec};

/// The console encoding prefix every PowerShell launch (plain or agent)
/// runs first, so UTF-8 input round-trips into the child process.
const PS_UTF8: &str = "[Console]::InputEncoding=[Console]::OutputEncoding=[Text.Encoding]::UTF8";

/// A shell this OS can run (`or_platform_default` keeps it, the picker
/// offers it): PowerShell 7 on Windows, the login shell on macOS.
fn local_shell() -> PersistedShellChoice {
    if cfg!(target_os = "windows") {
        PersistedShellChoice::PowerShell7
    } else {
        PersistedShellChoice::LoginShell
    }
}

fn args_of(spec: &PtySpec) -> Vec<String> {
    spec.args
        .iter()
        .map(|s| s.to_string_lossy().to_string())
        .collect()
}

#[test]
fn agent_on_pwsh7_runs_command_after_utf8_setup_and_exits_with_it() {
    let spec = agent_pty_spec(&ShellChoice::PowerShell7, "claude", 80, 24, None);

    assert_eq!(spec.exe, PathBuf::from("pwsh.exe"));
    assert_eq!(
        args_of(&spec),
        vec!["-NoLogo", "-Command", &format!("{PS_UTF8}; claude")]
    );
    assert_eq!(spec.cols, 80);
    assert_eq!(spec.rows, 24);
}

#[test]
fn agent_on_pwsh5_runs_command_after_utf8_setup_and_exits_with_it() {
    let spec = agent_pty_spec(&ShellChoice::PowerShell5, "claude", 80, 24, None);

    assert_eq!(spec.exe, PathBuf::from("powershell.exe"));
    assert_eq!(
        args_of(&spec),
        vec!["-NoLogo", "-Command", &format!("{PS_UTF8}; claude")]
    );
}

#[test]
fn agent_on_wsl_distro_runs_command_directly() {
    let shell = ShellChoice::Wsl {
        distribution: Some("Ubuntu".to_string()),
    };
    let spec = agent_pty_spec(&shell, "agy", 80, 24, None);

    assert_eq!(spec.exe, PathBuf::from("wsl.exe"));
    assert_eq!(args_of(&spec), vec!["-d", "Ubuntu", "--", "agy"]);
    assert_eq!(spec.cwd, None, "wsl.exe's own cwd is never set");
}

#[test]
fn agent_on_default_wsl_distro_runs_command_directly() {
    let shell = ShellChoice::Wsl { distribution: None };
    let spec = agent_pty_spec(&shell, "agy", 80, 24, None);

    assert_eq!(spec.exe, PathBuf::from("wsl.exe"));
    assert_eq!(args_of(&spec), vec!["--", "agy"]);
}

#[test]
fn agent_on_wsl_with_cwd_passes_cd_before_the_distro() {
    let shell = ShellChoice::Wsl {
        distribution: Some("Ubuntu".to_string()),
    };
    let spec = agent_pty_spec(&shell, "agy", 80, 24, Some(PathBuf::from("/home/me/proj")));

    assert_eq!(
        args_of(&spec),
        vec!["--cd", "/home/me/proj", "-d", "Ubuntu", "--", "agy"]
    );
    assert_eq!(spec.cwd, None);
}

#[test]
fn agent_on_login_shell_runs_command_in_a_login_shell() {
    let spec = agent_pty_spec(&ShellChoice::LoginShell, "claude", 80, 24, None);

    assert_eq!(
        spec.exe,
        noriba_gui::state::login_shell::current_login_shell()
    );
    assert_eq!(args_of(&spec), vec!["-l", "-c", "claude"]);
}

#[test]
fn agent_spec_preserves_cwd_and_dimensions() {
    let cwd = PathBuf::from("/test/cwd/path");
    let spec = agent_pty_spec(
        &ShellChoice::PowerShell7,
        "claude",
        120,
        42,
        Some(cwd.clone()),
    );

    assert_eq!(spec.cols, 120);
    assert_eq!(spec.rows, 42);
    assert_eq!(spec.cwd, Some(cwd));
}

#[test]
fn plain_shell_profile_launches_through_the_legacy_launch_spec() {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    let pid = app.state().active_project.expect("active project");
    let profile = Profile::new_plain_shell("Plain shell", local_shell());

    let tid = app
        .spawn_terminal_with_profile(pid, &profile)
        .expect("spawn plain shell profile");

    let launch = app.test_last_fake_spawn().expect("fake spawn recorded");
    let args = args_of(&launch);
    if cfg!(target_os = "windows") {
        assert_eq!(launch.exe, PathBuf::from("pwsh.exe"));
        assert!(
            args.contains(&"-NoExit".to_string()),
            "interactive shell stays open: {args:?}"
        );
        let payload = args.last().expect("-Command payload");
        assert!(
            payload.starts_with(PS_UTF8),
            "UTF-8 console setup first: {payload}"
        );
        assert_eq!(app.state().last_spawned_shell, Some(NewTerminalShell::Ps7));
    } else {
        assert_eq!(
            launch.exe,
            noriba_gui::state::login_shell::current_login_shell()
        );
        assert!(args.contains(&"-l".to_string()), "login shell: {args:?}");
        assert!(!args.contains(&"-c".to_string()), "no command: {args:?}");
        assert_eq!(
            app.state().last_spawned_shell,
            Some(NewTerminalShell::LoginShell)
        );
    }
    let spec = app.state().find_terminal(tid).expect("terminal spec");
    assert_eq!(spec.profile_id, Some(profile.id));
    assert_eq!(spec.command, None);
}

#[cfg(target_os = "windows")]
#[test]
fn plain_wsl_profile_keeps_its_distro() {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    let pid = app.state().active_project.expect("active project");
    let profile = Profile::new_plain_shell(
        "WSL: Ubuntu",
        PersistedShellChoice::Wsl {
            distro: Some("Ubuntu".to_string()),
        },
    );

    app.spawn_terminal_with_profile(pid, &profile)
        .expect("spawn plain wsl profile");

    let launch = app.test_last_fake_spawn().expect("fake spawn recorded");
    assert_eq!(launch.exe, PathBuf::from("wsl.exe"));
    let args = args_of(&launch);
    let d = args.iter().position(|a| a == "-d").expect("-d present");
    assert_eq!(args.get(d + 1).map(String::as_str), Some("Ubuntu"));
    assert!(
        !args.contains(&"--".to_string()),
        "no command separator: {args:?}"
    );
    assert_eq!(app.state().last_spawned_shell, Some(NewTerminalShell::Wsl));
}

#[test]
fn agent_profile_launch_records_last_spawned_shell_and_command() {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    let pid = app.state().active_project.expect("active project");
    let shell = if cfg!(target_os = "windows") {
        PersistedShellChoice::PowerShell5
    } else {
        PersistedShellChoice::LoginShell
    };
    let profile = Profile::new_agent("Claude Code", shell, "claude");

    app.spawn_terminal_with_profile(pid, &profile)
        .expect("spawn agent profile");

    let launch = app.test_last_fake_spawn().expect("fake spawn recorded");
    let args = args_of(&launch);
    if cfg!(target_os = "windows") {
        assert_eq!(launch.exe, PathBuf::from("powershell.exe"));
        assert!(
            !args.contains(&"-NoExit".to_string()),
            "agent exit closes the shell: {args:?}"
        );
        assert_eq!(
            args.last().map(String::as_str),
            Some(format!("{PS_UTF8}; claude").as_str())
        );
        assert_eq!(app.state().last_spawned_shell, Some(NewTerminalShell::Ps5));
    } else {
        assert_eq!(
            launch.exe,
            noriba_gui::state::login_shell::current_login_shell()
        );
        assert_eq!(args, vec!["-l", "-c", "claude"]);
        assert_eq!(
            app.state().last_spawned_shell,
            Some(NewTerminalShell::LoginShell)
        );
    }
}

#[test]
fn test_profile_launch_exit_code_zero_closes_terminal() {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    let pid = app.state().active_project.expect("active project");
    let profile = Profile::new_agent("Claude Code", PersistedShellChoice::PowerShell7, "claude");

    let tid = app
        .spawn_terminal_with_profile(pid, &profile)
        .expect("spawn terminal with profile");

    assert!(app.has_terminal(tid));
    let spec = app.state().find_terminal(tid).expect("found terminal spec");
    assert_eq!(spec.name, "Claude Code");
    assert_eq!(spec.profile_id, Some(profile.id));
    assert_eq!(spec.command, Some("claude".to_string()));

    let spawns = app.test_fake_spawns();
    assert_eq!(spawns.len(), 1);
    let fake = spawns[0].pty.clone();

    // Simulate child process completing successfully (code 0)
    fake.lock().unwrap().kill();
    fake.lock()
        .unwrap()
        .set_exit_status(Some(ProcessExitStatus {
            code: Some(0),
            success: true,
            signal: None,
        }));

    // Reap exited sessions: clean exit should automatically close the terminal
    app.reap_exited_sessions();

    assert!(
        !app.has_terminal(tid),
        "terminal with exit code 0 should be closed automatically"
    );
    assert!(app.toasts().is_empty(), "no crash toast on exit 0");
}

#[test]
fn test_profile_launch_abnormal_exit_keeps_dead_terminal() {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    let pid = app.state().active_project.expect("active project");
    let profile = Profile::new_agent("Claude Code", PersistedShellChoice::PowerShell7, "claude");

    let tid = app
        .spawn_terminal_with_profile(pid, &profile)
        .expect("spawn terminal with profile");

    let spawns = app.test_fake_spawns();
    assert_eq!(spawns.len(), 1);
    let fake = spawns[0].pty.clone();

    // Simulate child process exiting abnormally (code 1)
    fake.lock().unwrap().kill();
    fake.lock()
        .unwrap()
        .set_exit_status(Some(ProcessExitStatus {
            code: Some(1),
            success: false,
            signal: None,
        }));

    app.reap_exited_sessions();

    assert!(
        app.has_terminal(tid),
        "terminal with non-zero exit code should remain open"
    );
    assert_eq!(
        app.terminal_status(tid),
        Some(TerminalStatus::Dead {
            exit_code: Some(1),
            signal: None,
        })
    );
}

#[test]
fn test_persisted_terminal_spec_roundtrip_profile_fields() {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    let pid = app.state().active_project.expect("active project");
    let profile = Profile::new_agent("Agent Profile", PersistedShellChoice::PowerShell7, "claude");

    let tid = app
        .spawn_terminal_with_profile(pid, &profile)
        .expect("spawn");

    // Snapshot state
    let ws = snapshot(app.state());
    let proj = ws
        .projects
        .iter()
        .find(|p| p.id == pid.into_uuid())
        .expect("project");
    let persisted = proj
        .terminals
        .iter()
        .find(|t| t.id == tid.into_uuid())
        .expect("persisted terminal");

    assert_eq!(persisted.profile_id, Some(profile.id));
    assert_eq!(persisted.command, Some("claude".to_string()));

    // Restore state from workspace
    let restored_state = noriba_gui::state::app_state::AppState::from_workspace(&ws);
    let restored_term = restored_state
        .find_terminal(tid)
        .expect("restored terminal");

    assert_eq!(restored_term.profile_id, Some(profile.id));
    assert_eq!(restored_term.command, Some("claude".to_string()));
    assert_eq!(restored_term.name, "Agent Profile");
}

#[test]
fn an_agent_terminal_is_restored_by_relaunching_its_command() {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    let pid = app.state().active_project.expect("active project");
    let profile = Profile::new_agent("Claude Code", local_shell(), "claude");
    let tid = app
        .spawn_terminal_with_profile(pid, &profile)
        .expect("spawn");

    let ws = snapshot(app.state());
    let (restored, specs) = App::test_restore_specs(&ws, None);
    let terminals: Vec<_> = restored
        .projects
        .iter()
        .flat_map(|p| &p.terminals)
        .collect();
    let (idx, term) = terminals
        .iter()
        .enumerate()
        .find(|(_, t)| t.id == tid)
        .expect("the agent terminal is restored");
    assert_eq!(term.command.as_deref(), Some("claude"));
    assert_eq!(term.name, "Claude Code");

    let launch = &specs[idx];
    let args = args_of(launch);
    if cfg!(target_os = "windows") {
        assert_eq!(launch.exe, PathBuf::from("pwsh.exe"));
        assert!(
            !args.contains(&"-NoExit".to_string()),
            "relaunched as an agent: {args:?}"
        );
        assert_eq!(
            args.last().map(String::as_str),
            Some(format!("{PS_UTF8}; claude").as_str())
        );
    } else {
        assert_eq!(
            launch.exe,
            noriba_gui::state::login_shell::current_login_shell()
        );
        assert_eq!(args, vec!["-l", "-c", "claude"]);
    }
}
