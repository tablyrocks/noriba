//! Verify `TerminalSpec::display_name` resolves a robust, non-empty display
//! name (name → cwd basename → shell display name), which repairs restored
//! terminals whose persisted `name` field is empty (e.g. a legacy v0.4.2
//! workspace.toml entry written before the plant-on-spawn path landed).

use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::project::{TerminalSpec, TerminalStatus};
use noriba_gui::state::shell_choice::ShellChoice;
use std::path::PathBuf;

fn test_cwd() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        PathBuf::from(r"C:\projects\noriba")
    }
    #[cfg(not(target_os = "windows"))]
    {
        PathBuf::from("/projects/noriba")
    }
}

#[test]
fn display_name_falls_back_to_cwd_when_name_empty() {
    let spec = TerminalSpec {
        id: TerminalId::new(),
        shell: ShellChoice::PowerShell7,
        name: String::new(),
        cwd: Some(test_cwd()),
        status: TerminalStatus::Alive,
        profile_id: None,
        command: None,
    };
    assert_eq!(spec.display_name(), "noriba");
}

#[test]
fn display_name_falls_back_to_shell_when_name_and_cwd_empty() {
    let spec = TerminalSpec {
        id: TerminalId::new(),
        shell: ShellChoice::PowerShell7,
        name: String::new(),
        cwd: None,
        status: TerminalStatus::Alive,
        profile_id: None,
        command: None,
    };
    assert_eq!(spec.display_name(), "PowerShell 7");
}

#[test]
fn display_name_prefers_nonempty_name_over_cwd() {
    let spec = TerminalSpec {
        id: TerminalId::new(),
        shell: ShellChoice::PowerShell7,
        name: "custom".to_string(),
        cwd: Some(test_cwd()),
        status: TerminalStatus::Alive,
        profile_id: None,
        command: None,
    };
    assert_eq!(spec.display_name(), "custom");
}

#[test]
fn display_name_falls_back_to_cwd_when_name_is_pathlike() {
    let spec = TerminalSpec {
        id: TerminalId::new(),
        shell: ShellChoice::PowerShell7,
        name: r"C:\Program Files\PowerShell\7\pwsh.exe".to_string(),
        cwd: Some(test_cwd()),
        status: TerminalStatus::Alive,
        profile_id: None,
        command: None,
    };
    assert_eq!(spec.display_name(), "noriba");
}

#[test]
fn display_name_falls_back_to_cwd_when_name_has_trailing_space_pathlike() {
    let spec = TerminalSpec {
        id: TerminalId::new(),
        shell: ShellChoice::PowerShell7,
        name: r"C:\WINDOWS\system32\cmd.exe ".to_string(),
        cwd: Some(test_cwd()),
        status: TerminalStatus::Alive,
        profile_id: None,
        command: None,
    };
    assert_eq!(spec.display_name(), "noriba");
}

#[test]
fn display_name_falls_back_to_shell_when_name_is_pathlike_and_cwd_none() {
    let spec = TerminalSpec {
        id: TerminalId::new(),
        shell: ShellChoice::PowerShell7,
        name: r"C:\Program Files\PowerShell\7\pwsh.exe".to_string(),
        cwd: None,
        status: TerminalStatus::Alive,
        profile_id: None,
        command: None,
    };
    assert_eq!(spec.display_name(), "PowerShell 7");
}
