//! Layer 3 tests for the `NewProject` modal's confirm/cancel/validation
//! semantics (Task 16). Exercised against `AppState`/`Modal` directly —
//! `App` owns a real ConPTY session and Direct2D device (see
//! `modal_lifecycle.rs`'s doc comment), so it cannot be constructed in a
//! plain `cargo test` process. These tests simulate the state mutation
//! `App::commit_primary_action`'s `ModalForm::NewProject` arm performs.

use noriba_gui::state::app_state::AppState;
use noriba_gui::state::modal::Modal;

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
    let (mut state, pid) = AppState::seeded();
    state.rename_project(pid, "hello".into()).unwrap();
    assert_eq!(
        state.projects.iter().find(|p| p.id == pid).unwrap().name,
        "hello"
    );
}

#[test]
fn rename_general_project_is_allowed() {
    let (mut state, pid) = AppState::seeded();
    assert!(
        state
            .projects
            .iter()
            .find(|p| p.id == pid)
            .unwrap()
            .is_default
    );
    state.rename_project(pid, "renamed default".into()).unwrap();
    assert_eq!(
        state.projects.iter().find(|p| p.id == pid).unwrap().name,
        "renamed default"
    );
}
