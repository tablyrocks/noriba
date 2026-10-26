#![cfg(target_os = "windows")]

use noriba_gui::state::app_state::AppState;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::project::{TerminalSpec, TerminalStatus};
use noriba_gui::state::shell_choice::ShellChoice;

fn terminal_spec(id: TerminalId) -> TerminalSpec {
    TerminalSpec {
        id,
        shell: ShellChoice::PowerShell5,
        name: String::new(),
        cwd: None,
        status: TerminalStatus::Alive,
        profile_id: None,
        command: None,
    }
}

#[test]
fn app_state_initializes_unread_bells_as_empty() {
    let state = AppState::new();
    assert!(state.unread_bells.is_empty());

    let (seeded_state, _pid) = AppState::seeded();
    assert!(seeded_state.unread_bells.is_empty());
}

#[test]
fn inserting_unread_bell_marks_it_present() {
    let mut state = AppState::new();
    let tid = TerminalId::new();

    assert!(!state.unread_bells.contains(&tid));
    assert!(state.unread_bells.insert(tid));
    assert!(state.unread_bells.contains(&tid));
    assert_eq!(state.unread_bells.len(), 1);
}

#[test]
fn switching_active_terminal_clears_unread_bell_for_activated_terminal() {
    let (mut state, _pid) = AppState::seeded();
    let tid_a = TerminalId::new();
    let tid_b = TerminalId::new();
    let tid_c = TerminalId::new();
    state.projects[0].terminals.push(terminal_spec(tid_a));
    state.projects[0].terminals.push(terminal_spec(tid_b));
    state.projects[0].terminals.push(terminal_spec(tid_c));

    state.set_active_terminal(tid_a);
    assert_eq!(state.active_terminal, Some(tid_a));

    // Mark unread bells on inactive terminals B and C.
    state.unread_bells.insert(tid_b);
    state.unread_bells.insert(tid_c);
    assert!(state.unread_bells.contains(&tid_b));
    assert!(state.unread_bells.contains(&tid_c));

    // Switching active terminal to B clears B, leaves C unread.
    state.set_active_terminal(tid_b);
    assert_eq!(state.active_terminal, Some(tid_b));
    assert!(!state.unread_bells.contains(&tid_b));
    assert!(state.unread_bells.contains(&tid_c));

    // Switching active terminal to C clears C as well.
    state.set_active_terminal(tid_c);
    assert_eq!(state.active_terminal, Some(tid_c));
    assert!(!state.unread_bells.contains(&tid_c));
    assert!(state.unread_bells.is_empty());
}

#[test]
fn closing_terminal_removes_it_from_unread_bells() {
    let (mut state, _pid) = AppState::seeded();
    let tid_a = TerminalId::new();
    let tid_b = TerminalId::new();
    state.projects[0].terminals.push(terminal_spec(tid_a));
    state.projects[0].terminals.push(terminal_spec(tid_b));

    state.set_active_terminal(tid_a);
    state.unread_bells.insert(tid_b);
    assert!(state.unread_bells.contains(&tid_b));

    // Close inactive terminal B with unread bell.
    state.close_terminal(tid_b);
    assert!(!state.unread_bells.contains(&tid_b));
    assert!(state.unread_bells.is_empty());
}
