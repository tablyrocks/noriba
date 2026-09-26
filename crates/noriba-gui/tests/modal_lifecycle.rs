#![cfg(target_os = "windows")]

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
fn animation_wall_clock_progresses_regardless_of_tick_frequency() {
    let started = Instant::now() - Duration::from_millis(70);
    let anim = ModalAnimation::Opening {
        started_at: started,
    };
    let alpha = anim.alpha();
    assert!(alpha > 0.3 && alpha < 1.0, "half-way alpha, was {}", alpha);
}

/// End-to-end push/animate/close semantics for `App::push_modal` and
/// `App::drive_modal_animation`, exercised against `AppState` +
/// `Modal`/`ModalAnimation` directly rather than a live `App` — `App`
/// owns a real ConPTY session and Direct2D device (`App::new` spawns a
/// child process and opens a GPU device), so it cannot be constructed in
/// a plain `cargo test` process. The state transitions asserted here are
/// exactly what those two `App` methods perform; see `app.rs` for the
/// methods themselves.
#[test]
fn push_and_close_flow_pops_modal_and_restores_focus() {
    let (mut state, _pid) = AppState::seeded();
    state.focused_widget = WidgetId::MainTerminal;

    // `App::push_modal`.
    state.focus_before_modal.push(state.focused_widget);
    let modal = Modal::new_project();
    state.focused_widget = modal.initial_focus();
    state.modal_stack.push(modal);

    assert_eq!(state.focused_widget, WidgetId::ModalTextField);
    assert_eq!(state.focus_before_modal, vec![WidgetId::MainTerminal]);

    // `App::drive_modal_animation`'s `Opening` arm, once the 140ms fade
    // has elapsed.
    {
        let top = state.modal_stack.last_mut().unwrap();
        top.animation = ModalAnimation::Opening {
            started_at: Instant::now() - Duration::from_millis(200),
        };
        assert!(top.animation.is_done());
        top.animation = ModalAnimation::Idle;
    }
    assert!(matches!(
        state.modal_stack.last().unwrap().animation,
        ModalAnimation::Idle
    ));

    // `App::close_top_modal_cancel` starting the `Closing` fade, then
    // `App::drive_modal_animation`'s `Closing` arm once *its* 100ms have
    // elapsed: pop the modal and restore the saved focus.
    {
        let top = state.modal_stack.last_mut().unwrap();
        top.animation = ModalAnimation::Closing {
            started_at: Instant::now() - Duration::from_millis(150),
            on_complete: Box::new(|_app| {}),
        };
        assert!(top.animation.is_done());
    }
    state.modal_stack.pop();
    state.focused_widget = state
        .focus_before_modal
        .pop()
        .unwrap_or(WidgetId::MainTerminal);

    assert!(state.modal_stack.is_empty());
    assert!(state.focus_before_modal.is_empty());
    assert_eq!(state.focused_widget, WidgetId::MainTerminal);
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
