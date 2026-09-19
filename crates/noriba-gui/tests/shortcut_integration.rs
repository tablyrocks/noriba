//! Integration tests spanning the shortcut layer's contract end-to-end at
//! the `AppState` level: `key_to_shortcut(vk, mods)` resolves the right
//! `ShortcutAction`, and applying the corresponding `AppState` method
//! produces the expected state mutation. Modal-opening shortcuts
//! (Ctrl+Shift+T/W/N/R/Delete) require `App::push_modal` and are covered
//! by v0.3.6 Task 20 manual QA instead.

#![cfg(target_os = "windows")]

use noriba_gallery::primitives::KeyMods;
use noriba_gui::shortcut::{ShortcutAction, key_to_shortcut};
use noriba_gui::state::app_state::{AppState, TerminalCycleDir};
use noriba_gui::state::ids::{ProjectId, TerminalId};
use noriba_gui::state::project::{TerminalSpec, TerminalStatus};
use noriba_gui::state::shell_choice::ShellChoice;

fn state_with_n_terminals(count: usize) -> (AppState, Vec<TerminalId>) {
    let (mut state, _pid) = AppState::seeded();
    let mut ids = Vec::with_capacity(count);
    for i in 0..count {
        let tid = TerminalId::new();
        state.projects[0].terminals.push(TerminalSpec {
            id: tid,
            shell: ShellChoice::PowerShell5,
            name: format!("terminal-{i}"),
            cwd: None,
            status: TerminalStatus::Alive,
        });
        ids.push(tid);
    }
    (state, ids)
}

fn state_with_two_projects_two_terminals_each() -> (AppState, [ProjectId; 2], [[TerminalId; 2]; 2])
{
    let (mut state, p1) = AppState::seeded();
    let p2 = state.add_project("B".into());

    let mut p1_ids = [TerminalId::new(); 2];
    for (i, slot) in p1_ids.iter_mut().enumerate() {
        let tid = TerminalId::new();
        state.projects[0].terminals.push(TerminalSpec {
            id: tid,
            shell: ShellChoice::PowerShell5,
            name: format!("p1-t{i}"),
            cwd: None,
            status: TerminalStatus::Alive,
        });
        *slot = tid;
    }
    let mut p2_ids = [TerminalId::new(); 2];
    for (i, slot) in p2_ids.iter_mut().enumerate() {
        let tid = TerminalId::new();
        state
            .projects
            .iter_mut()
            .find(|p| p.id == p2)
            .unwrap()
            .terminals
            .push(TerminalSpec {
                id: tid,
                shell: ShellChoice::PowerShell5,
                name: format!("p2-t{i}"),
                cwd: None,
                status: TerminalStatus::Alive,
            });
        *slot = tid;
    }

    (state, [p1, p2], [p1_ids, p2_ids])
}

fn alt_only() -> KeyMods {
    KeyMods {
        shift: false,
        ctrl: false,
        alt: true,
    }
}
fn ctrl_shift() -> KeyMods {
    KeyMods {
        shift: true,
        ctrl: true,
        alt: false,
    }
}

const VK_2: u32 = 0x32;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;

#[test]
fn alt_2_resolves_and_selects_second_terminal_of_active_project() {
    let (mut state, terms) = state_with_n_terminals(3);
    state.set_active_terminal(terms[0]);

    let action = key_to_shortcut(VK_2, alt_only()).expect("Alt+2 resolves");
    assert!(matches!(action, ShortcutAction::SelectTerminalByIndex(2)));

    if let ShortcutAction::SelectTerminalByIndex(i) = action {
        state.select_terminal_by_index(i as usize);
    }
    assert_eq!(state.active_terminal, Some(terms[1]));
}

#[test]
fn alt_right_cycles_terminals_and_wraps() {
    let (mut state, terms) = state_with_n_terminals(3);
    state.set_active_terminal(terms[0]);

    for expected in [terms[1], terms[2], terms[0]] {
        let action = key_to_shortcut(VK_RIGHT, alt_only()).expect("Alt+-> resolves");
        assert!(matches!(action, ShortcutAction::FocusNextTerminal));
        state.focus_terminal_in_active_project(TerminalCycleDir::Next);
        assert_eq!(state.active_terminal, Some(expected));
    }
}

#[test]
fn alt_left_cycles_terminals_and_wraps() {
    let (mut state, terms) = state_with_n_terminals(3);
    state.set_active_terminal(terms[0]);

    for expected in [terms[2], terms[1], terms[0]] {
        let action = key_to_shortcut(VK_LEFT, alt_only()).expect("Alt+<- resolves");
        assert!(matches!(action, ShortcutAction::FocusPrevTerminal));
        state.focus_terminal_in_active_project(TerminalCycleDir::Prev);
        assert_eq!(state.active_terminal, Some(expected));
    }
}

#[test]
fn ctrl_shift_right_cycles_projects_and_commit_moves_mru_front() {
    let (mut state, [p1, p2], _terms) = state_with_two_projects_two_terminals_each();

    assert_eq!(state.active_project, Some(p1));
    let snapshot = state.snapshot_project_ids();
    assert_eq!(snapshot, vec![p1, p2]);

    let action = key_to_shortcut(VK_RIGHT, ctrl_shift()).expect("Ctrl+Shift+-> resolves");
    assert!(matches!(action, ShortcutAction::CycleProjectNext));

    // Simulate what Runner::step_project_cycle does: step to the next
    // project without reordering MRU yet.
    state.cycle_step(p2);
    assert_eq!(state.active_project, Some(p2));
    assert_eq!(state.snapshot_project_ids(), vec![p1, p2]);

    // Simulate Ctrl release: commit (equivalent of App::commit_cycle_mru).
    state.move_project_to_front(p2);
    assert_eq!(state.snapshot_project_ids(), vec![p2, p1]);
}
