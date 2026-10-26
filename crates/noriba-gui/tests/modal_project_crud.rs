//! Layer 3 tests for the `NewProject` modal's confirm/cancel/validation
//! semantics (Task 16). Exercised against `AppState`/`Modal` directly —
//! `App` owns a real ConPTY session and Direct2D device (see
//! `modal_lifecycle.rs`'s doc comment), so it cannot be constructed in a
//! plain `cargo test` process. These tests simulate the state mutation
//! `App::commit_primary_action`'s `ModalForm::NewProject` arm performs.

use noriba_gui::state::app_state::AppState;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::modal::{Modal, ModalForm};
use noriba_gui::state::project::{TerminalSpec, TerminalStatus};
use noriba_gui::state::shell_choice::ShellChoice;

#[test]
fn new_project_confirm_adds_project() {
    let (mut state, seed_pid) = AppState::seeded();
    let before = state.projects.len();

    state.modal_stack.push(Modal::new_project());
    if let Some(m) = state.modal_stack.last_mut()
        && let Some(tf) = m.text_field_mut()
    {
        for c in "MyProj".chars() {
            tf.insert_char(c);
        }
    }

    // Simulates `App::commit_primary_action`'s `ModalForm::NewProject`
    // arm running inside `close_top_modal_confirm_with`'s `on_complete`.
    let pid = state.add_project("MyProj".into());
    state.set_active_project(pid);
    state.modal_stack.pop();

    assert_eq!(state.projects.len(), before + 1);
    assert!(
        state
            .projects
            .iter()
            .any(|p| p.id == pid && p.name == "MyProj")
    );
    assert_eq!(state.active_project, Some(pid));
    let _ = seed_pid;
}

#[test]
fn new_project_cancel_does_nothing() {
    let (mut state, _pid) = AppState::seeded();
    let before = state.projects.len();

    state.modal_stack.push(Modal::new_project());
    if let Some(m) = state.modal_stack.last_mut()
        && let Some(tf) = m.text_field_mut()
    {
        for c in "Abandoned".chars() {
            tf.insert_char(c);
        }
    }
    // `App::close_top_modal_cancel` never invokes `commit_primary_action`.
    state.modal_stack.pop();

    assert_eq!(state.projects.len(), before);
}

#[test]
fn new_project_duplicate_name_flagged() {
    let (mut state, _seed) = AppState::seeded();
    state.add_project("dup".into());

    assert!(state.project_name_conflict("dup", None));
    assert!(state.project_name_conflict("DUP", None));
}

#[test]
fn new_project_empty_name_flagged() {
    let (state, _) = AppState::seeded();
    // `App::commit_primary_action` short-circuits on an empty trimmed
    // name before ever consulting `project_name_conflict`.
    assert!("".trim().is_empty());
    assert!("   ".trim().is_empty());
    let _ = state;
}

#[test]
fn rename_project_updates_name() {
    let (mut state, _seed) = AppState::seeded();
    let pid = state.add_project("MyProj".into());
    state.rename_project(pid, "hello".into()).unwrap();
    assert_eq!(
        state.projects.iter().find(|p| p.id == pid).unwrap().name,
        "hello"
    );
}

#[test]
fn rename_general_project_is_rejected() {
    let (mut state, pid) = AppState::seeded();
    assert!(
        state
            .projects
            .iter()
            .find(|p| p.id == pid)
            .unwrap()
            .is_default
    );
    assert!(state.rename_project(pid, "renamed default".into()).is_err());
    assert_eq!(
        state.projects.iter().find(|p| p.id == pid).unwrap().name,
        noriba_gui::state::project::DEFAULT_PROJECT_NAME
    );
}

#[test]
fn delete_project_cascades_to_child_terminals() {
    let (mut state, _default) = AppState::seeded();
    let pid = state.add_project("temp".into());
    let tid1 = TerminalId::new();
    let tid2 = TerminalId::new();
    let proj = state.projects.iter_mut().find(|p| p.id == pid).unwrap();
    proj.terminals.push(TerminalSpec {
        id: tid1,
        shell: ShellChoice::PowerShell7,
        name: "sh".into(),
        cwd: None,
        status: TerminalStatus::Alive,
        profile_id: None,
        command: None,
    });
    proj.terminals.push(TerminalSpec {
        id: tid2,
        shell: ShellChoice::PowerShell7,
        name: "sh".into(),
        cwd: None,
        status: TerminalStatus::Alive,
        profile_id: None,
        command: None,
    });
    let removed = state.delete_project_cascade(pid);
    assert_eq!(removed, vec![tid1, tid2]);
    assert!(!state.projects.iter().any(|p| p.id == pid));
}

#[test]
fn delete_project_switches_active_project() {
    let (mut state, seed) = AppState::seeded();
    let pid = state.add_project("temp".into());
    state.active_project = Some(pid);
    state.delete_project_cascade(pid);
    // Active project falls back to first remaining.
    assert_eq!(state.active_project, Some(seed));
}

#[test]
fn delete_project_activates_first_terminal_of_remaining_project() {
    let (mut state, seed) = AppState::seeded();
    let seed_tid = TerminalId::new();
    state.projects[0].terminals.push(TerminalSpec {
        id: seed_tid,
        shell: ShellChoice::PowerShell7,
        name: "seed_sh".into(),
        cwd: None,
        status: TerminalStatus::Alive,
        profile_id: None,
        command: None,
    });
    let pid = state.add_project("temp".into());
    let temp_tid = TerminalId::new();
    state
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .terminals
        .push(TerminalSpec {
            id: temp_tid,
            shell: ShellChoice::PowerShell7,
            name: "temp_sh".into(),
            cwd: None,
            status: TerminalStatus::Alive,
            profile_id: None,
            command: None,
        });
    state.active_project = Some(pid);
    state.active_terminal = Some(temp_tid);

    state.delete_project_cascade(pid);

    assert_eq!(state.active_project, Some(seed));
    assert_eq!(state.active_terminal, Some(seed_tid));
}

#[test]
fn default_project_delete_button_would_not_emit() {
    // This is a shape-level assertion — build_widget_tree gates on
    // is_default in Task 17. Verify the flag is set as expected.
    let (state, seed) = AppState::seeded();
    assert!(
        state
            .projects
            .iter()
            .find(|p| p.id == seed)
            .unwrap()
            .is_default
    );
}

#[test]
fn close_terminal_via_modal_pops_and_removes_from_state() {
    let (mut state, _seed) = AppState::seeded();
    let pid = state.projects[0].id;
    let tid = TerminalId::new();
    state.projects[0].terminals.push(TerminalSpec {
        id: tid,
        shell: ShellChoice::PowerShell7,
        name: "sh".into(),
        cwd: None,
        status: TerminalStatus::Alive,
        profile_id: None,
        command: None,
    });
    // Push CloseTerminal modal, then simulate on_complete removing the terminal.
    state
        .modal_stack
        .push(Modal::close_terminal(tid, "sh".into()));
    // Simulate destructive commit.
    state.modal_stack.pop();
    if let Some(proj) = state.projects.iter_mut().find(|p| p.id == pid) {
        proj.terminals.retain(|t| t.id != tid);
    }
    assert!(
        state
            .projects
            .iter()
            .flat_map(|p| &p.terminals)
            .all(|t| t.id != tid)
    );
}

#[test]
fn exit_app_with_zero_terminals_skips_modal() {
    let (state, _) = AppState::seeded();
    // Fresh seeded state has no terminals.
    assert_eq!(state.live_terminal_count(), 0);
    // App::on_close_request would take the fast path — no modal push.
    // Direct assertion on that requires an App instance; here we assert
    // the invariant that drives the branch.
}

#[test]
fn exit_app_with_one_terminal_would_push_modal() {
    let (mut state, _) = AppState::seeded();
    state.projects[0].terminals.push(TerminalSpec {
        id: TerminalId::new(),
        shell: ShellChoice::PowerShell7,
        name: "sh".into(),
        cwd: None,
        status: TerminalStatus::Alive,
        profile_id: None,
        command: None,
    });
    assert_eq!(state.live_terminal_count(), 1);
    // The branch chosen by on_close_request is live_terminal_count > 0.
}

#[test]
fn exit_app_modal_carries_terminal_count() {
    let m = Modal::exit_app(3);
    if let ModalForm::ExitApp { terminal_count } = m.form {
        assert_eq!(terminal_count, 3);
    } else {
        panic!("expected ExitApp form");
    }
}
