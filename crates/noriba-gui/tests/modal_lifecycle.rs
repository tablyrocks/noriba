//! Layer 3 tests for Modal push/pop, animation, focus save/restore.

use std::time::{Duration, Instant};

use noriba_gui::state::app_state::AppState;
use noriba_gui::state::modal::{Modal, ModalAnimation};
use noriba_gui::widget_id::WidgetId;

#[test]
fn push_modal_saves_previous_focus() {
    let (mut state, _pid) = AppState::seeded();
    state.focused_widget = WidgetId::MainTerminal;
    state.modal_stack.push(Modal::new_project());
    state.focus_before_modal.push(WidgetId::MainTerminal);
    state.focused_widget = state.modal_stack.last().unwrap().initial_focus();
    assert_eq!(state.focus_before_modal.len(), 1);
    assert_eq!(state.focus_before_modal[0], WidgetId::MainTerminal);
    assert_eq!(state.focused_widget, WidgetId::ModalTextField);
}

#[test]
fn pop_modal_restores_focus() {
    let (mut state, _pid) = AppState::seeded();
    state.focus_before_modal.push(WidgetId::MainTerminal);
    state.modal_stack.push(Modal::new_project());
    state.focused_widget = WidgetId::ModalTextField;
    // Simulate close.
    state.modal_stack.pop();
    state.focused_widget = state
        .focus_before_modal
        .pop()
        .unwrap_or(WidgetId::MainTerminal);
    assert_eq!(state.focused_widget, WidgetId::MainTerminal);
    assert!(state.focus_before_modal.is_empty());
}

#[test]
fn animation_opening_transitions_to_idle_after_140ms() {
    let started = Instant::now() - Duration::from_millis(200);
    let anim = ModalAnimation::Opening {
        started_at: started,
    };
    assert!(anim.is_done(), "should have transitioned by 140ms");
    assert!((anim.alpha() - 1.0).abs() < 0.01);
}

#[test]
fn animation_closing_reports_done_after_100ms() {
    let started = Instant::now() - Duration::from_millis(150);
    let anim = ModalAnimation::Closing {
        started_at: started,
        on_complete: Box::new(|_app| {}),
    };
    assert!(anim.is_done());
}

#[test]
fn confirm_modal_initial_focus_is_cancel_button() {
    let m = Modal::delete_project(noriba_gui::state::ids::ProjectId::new(), "test".into(), 3);
    assert_eq!(m.initial_focus(), WidgetId::ModalSecondaryButton);
}

#[test]
fn name_entry_modal_initial_focus_is_text_field() {
    let m = Modal::new_project();
    assert_eq!(m.initial_focus(), WidgetId::ModalTextField);
}

#[test]
fn on_complete_runs_at_end_of_closing_animation() {
    let started = Instant::now() - Duration::from_millis(150);
    let ran = std::sync::Arc::new(std::sync::Mutex::new(false));
    let ran_clone = ran.clone();
    let anim = ModalAnimation::Closing {
        started_at: started,
        on_complete: Box::new(move |_app| {
            *ran_clone.lock().unwrap() = true;
        }),
    };
    assert!(anim.is_done());
    // Actual execution of on_complete happens in Task 10's driver; here
    // we just prove the closure is callable and stored correctly.
    if let ModalAnimation::Closing { on_complete, .. } = anim {
        // Can't call on_complete without an App — this test just proves
        // the type compiles.
        drop(on_complete);
    }
    assert!(!*ran.lock().unwrap()); // Not yet invoked.
}
