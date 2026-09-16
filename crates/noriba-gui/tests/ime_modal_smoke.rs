#![cfg(target_os = "windows")]

use noriba_gallery::primitives::CompositionSnapshot;
use noriba_gui::state::app_state::AppState;
use noriba_gui::state::modal::Modal;

#[test]
fn ime_composition_reaches_modal_text_field() {
    let (mut state, _pid) = AppState::seeded();
    state.modal_stack.push(Modal::new_project());
    if let Some(m) = state.modal_stack.last_mut()
        && let Some(tf) = m.text_field_mut()
    {
        tf.on_composition_update(&CompositionSnapshot {
            text: "あ".into(),
            attrs: vec![],
            cursor_wchar: 1,
        });
        assert!(tf.ime.is_some());
        assert_eq!(tf.text, "");
    }
}

#[test]
fn ime_commit_appends_and_clears_snapshot() {
    let (mut state, _pid) = AppState::seeded();
    state.modal_stack.push(Modal::new_project());
    if let Some(m) = state.modal_stack.last_mut()
        && let Some(tf) = m.text_field_mut()
    {
        tf.on_composition_update(&CompositionSnapshot {
            text: "あ".into(),
            attrs: vec![],
            cursor_wchar: 1,
        });
        tf.on_composition_commit("あ");
        assert_eq!(tf.text, "あ");
        assert!(tf.ime.is_none());
    }
}

#[test]
fn ime_cancel_on_focus_move_discards_composition() {
    let (mut state, _pid) = AppState::seeded();
    state.modal_stack.push(Modal::new_project());
    if let Some(m) = state.modal_stack.last_mut()
        && let Some(tf) = m.text_field_mut()
    {
        tf.on_composition_update(&CompositionSnapshot {
            text: "あ".into(),
            attrs: vec![],
            cursor_wchar: 1,
        });
        tf.on_composition_cancel();
        assert!(tf.ime.is_none());
        assert_eq!(tf.text, "");
    }
}
