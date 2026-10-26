//! Verify that CloseTerminal modal text falls back to shell_display_name
//! when TerminalSpec.name is empty (spec §5.4).

use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::modal::{Modal, ModalForm};
use noriba_gui::state::project::{TerminalSpec, TerminalStatus};
use noriba_gui::state::shell_choice::{ShellChoice, shell_display_name};

fn resolve_close_name(spec: &TerminalSpec) -> String {
    // Mirror the logic that Task 7 introduces into request_close_terminal.
    if spec.name.is_empty() {
        shell_display_name(&spec.shell)
    } else {
        spec.name.clone()
    }
}

#[test]
fn empty_name_falls_back_to_shell_display_name_powershell7() {
    let spec = TerminalSpec {
        id: TerminalId::new(),
        shell: ShellChoice::PowerShell7,
        name: String::new(),
        cwd: None,
        status: TerminalStatus::Alive,
        profile_id: None,
        command: None,
    };
    assert_eq!(resolve_close_name(&spec), "PowerShell 7");
}

#[test]
fn nonempty_name_wins_over_shell_fallback() {
    let spec = TerminalSpec {
        id: TerminalId::new(),
        shell: ShellChoice::PowerShell7,
        name: "my-task".to_string(),
        cwd: None,
        status: TerminalStatus::Alive,
        profile_id: None,
        command: None,
    };
    assert_eq!(resolve_close_name(&spec), "my-task");
}

#[test]
fn empty_name_falls_back_to_wsl_distribution_name() {
    let spec = TerminalSpec {
        id: TerminalId::new(),
        shell: ShellChoice::Wsl {
            distribution: Some("Kali".into()),
        },
        name: String::new(),
        cwd: None,
        status: TerminalStatus::Alive,
        profile_id: None,
        command: None,
    };
    assert_eq!(resolve_close_name(&spec), "WSL (Kali)");
}

#[test]
fn modal_close_terminal_carries_resolved_name() {
    let spec = TerminalSpec {
        id: TerminalId::new(),
        shell: ShellChoice::PowerShell7,
        name: String::new(),
        cwd: None,
        status: TerminalStatus::Alive,
        profile_id: None,
        command: None,
    };
    let name = resolve_close_name(&spec);
    let m = Modal::close_terminal(spec.id, name.clone());
    // Verify that Modal::close_terminal stores the passed name correctly.
    if let ModalForm::CloseTerminal {
        tid: _,
        terminal_name,
    } = &m.form
    {
        assert_eq!(terminal_name, &name);
    } else {
        panic!("Expected ModalForm::CloseTerminal");
    }
}
