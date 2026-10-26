use std::path::PathBuf;

use noriba_config::{PersistedShellChoice, Profile};
use noriba_gui::app::App;
use noriba_gui::app::terminal_ops::build_pty_spec_for_profile;
use noriba_gui::state::persist::snapshot;
use noriba_gui::state::project::TerminalStatus;
use noriba_pty::ProcessExitStatus;

#[test]
fn test_build_pty_spec_for_pwsh7_with_command() {
    let profile = Profile::new_agent(
        "Claude Code (PowerShell 7)",
        PersistedShellChoice::PowerShell7,
        "claude",
    );
    let spec = build_pty_spec_for_profile(&profile, 80, 24, None);

    assert_eq!(spec.exe, PathBuf::from("pwsh.exe"));
    let args: Vec<String> = spec
        .args
        .iter()
        .map(|s| s.to_string_lossy().to_string())
        .collect();
    assert_eq!(args, vec!["-NoLogo", "-Command", "claude"]);
    assert_eq!(spec.cols, 80);
    assert_eq!(spec.rows, 24);
}

#[test]
fn test_build_pty_spec_for_pwsh7_without_command() {
    let profile = Profile::new_plain_shell("PowerShell 7", PersistedShellChoice::PowerShell7);
    let spec = build_pty_spec_for_profile(&profile, 100, 30, None);

    assert_eq!(spec.exe, PathBuf::from("pwsh.exe"));
    let args: Vec<String> = spec
        .args
        .iter()
        .map(|s| s.to_string_lossy().to_string())
        .collect();
    assert_eq!(args, vec!["-NoLogo"]);
    assert_eq!(spec.cols, 100);
    assert_eq!(spec.rows, 30);
}

#[test]
fn test_build_pty_spec_for_pwsh5_with_command() {
    let profile = Profile::new_agent(
        "Claude Code (PowerShell 5)",
        PersistedShellChoice::PowerShell5,
        "claude",
    );
    let spec = build_pty_spec_for_profile(&profile, 80, 24, None);

    assert_eq!(spec.exe, PathBuf::from("powershell.exe"));
    let args: Vec<String> = spec
        .args
        .iter()
        .map(|s| s.to_string_lossy().to_string())
        .collect();
    assert_eq!(args, vec!["-NoLogo", "-Command", "claude"]);
}

#[test]
fn test_build_pty_spec_for_pwsh5_without_command() {
    let profile = Profile::new_plain_shell("PowerShell 5", PersistedShellChoice::PowerShell5);
    let spec = build_pty_spec_for_profile(&profile, 80, 24, None);

    assert_eq!(spec.exe, PathBuf::from("powershell.exe"));
    let args: Vec<String> = spec
        .args
        .iter()
        .map(|s| s.to_string_lossy().to_string())
        .collect();
    assert_eq!(args, vec!["-NoLogo"]);
}

#[test]
fn test_build_pty_spec_for_wsl_with_command() {
    let profile = Profile::new_agent(
        "Antigravity CLI (WSL: Ubuntu)",
        PersistedShellChoice::Wsl {
            distro: Some("Ubuntu".to_string()),
        },
        "agy",
    );
    let spec = build_pty_spec_for_profile(&profile, 80, 24, None);

    assert_eq!(spec.exe, PathBuf::from("wsl.exe"));
    let args: Vec<String> = spec
        .args
        .iter()
        .map(|s| s.to_string_lossy().to_string())
        .collect();
    assert_eq!(args, vec!["-d", "Ubuntu", "--", "agy"]);
}

#[test]
fn test_build_pty_spec_for_wsl_without_command() {
    let profile = Profile::new_plain_shell(
        "Ubuntu",
        PersistedShellChoice::Wsl {
            distro: Some("Ubuntu".to_string()),
        },
    );
    let spec = build_pty_spec_for_profile(&profile, 80, 24, None);

    assert_eq!(spec.exe, PathBuf::from("wsl.exe"));
    let args: Vec<String> = spec
        .args
        .iter()
        .map(|s| s.to_string_lossy().to_string())
        .collect();
    assert_eq!(args, vec!["-d", "Ubuntu"]);
}

#[test]
fn test_build_pty_spec_for_wsl_default_distro_with_command() {
    let profile = Profile::new_agent(
        "AGY (Default WSL)",
        PersistedShellChoice::Wsl { distro: None },
        "agy",
    );
    let spec = build_pty_spec_for_profile(&profile, 80, 24, None);

    assert_eq!(spec.exe, PathBuf::from("wsl.exe"));
    let args: Vec<String> = spec
        .args
        .iter()
        .map(|s| s.to_string_lossy().to_string())
        .collect();
    assert_eq!(args, vec!["--", "agy"]);
}

#[test]
fn test_build_pty_spec_for_wsl_default_distro_without_command() {
    let profile =
        Profile::new_plain_shell("Default WSL", PersistedShellChoice::Wsl { distro: None });
    let spec = build_pty_spec_for_profile(&profile, 80, 24, None);

    assert_eq!(spec.exe, PathBuf::from("wsl.exe"));
    let args: Vec<String> = spec
        .args
        .iter()
        .map(|s| s.to_string_lossy().to_string())
        .collect();
    assert!(args.is_empty());
}

#[test]
fn test_build_pty_spec_for_macos_with_command() {
    let profile = Profile::new_agent(
        "Claude Code (macOS)",
        PersistedShellChoice::LoginShell,
        "claude",
    );
    let spec = build_pty_spec_for_profile(&profile, 80, 24, None);

    let expected_exe = std::env::var_os("SHELL")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/bin/zsh"));
    assert_eq!(spec.exe, expected_exe);
    let args: Vec<String> = spec
        .args
        .iter()
        .map(|s| s.to_string_lossy().to_string())
        .collect();
    assert_eq!(args, vec!["-l", "-c", "claude"]);
}

#[test]
fn test_build_pty_spec_for_macos_without_command() {
    let profile = Profile::new_plain_shell("macOS Login Shell", PersistedShellChoice::LoginShell);
    let spec = build_pty_spec_for_profile(&profile, 80, 24, None);

    let expected_exe = std::env::var_os("SHELL")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/bin/zsh"));
    assert_eq!(spec.exe, expected_exe);
    let args: Vec<String> = spec
        .args
        .iter()
        .map(|s| s.to_string_lossy().to_string())
        .collect();
    assert_eq!(args, vec!["-l"]);
}

#[test]
fn test_build_pty_spec_preserves_cwd_and_dimensions() {
    let profile = Profile::new_agent("Agent", PersistedShellChoice::PowerShell7, "claude");
    let cwd = PathBuf::from("/test/cwd/path");
    let spec = build_pty_spec_for_profile(&profile, 120, 42, Some(cwd.clone()));

    assert_eq!(spec.cols, 120);
    assert_eq!(spec.rows, 42);
    assert_eq!(spec.cwd, Some(cwd));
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
