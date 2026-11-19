//! #239: `App::move_project` / `App::move_active_project` reorder the rail
//! and the cycle order, never the MRU, and do nothing under a modal.

use crate::app::App;
use crate::state::ids::ProjectId;
use crate::state::modal::Modal;

/// Display order [a, b, c] with `b` active.
fn fx() -> (App, ProjectId, ProjectId, ProjectId) {
    let mut app = App::new_test_app().unwrap();
    let a = app.test_state_mut().projects[0].id;
    let b = app.test_state_mut().add_project("b".into());
    let c = app.test_state_mut().add_project("c".into());
    app.test_state_mut().set_active_project(b);
    (app, a, b, c)
}

#[test]
fn move_active_project_reorders_the_display_and_the_cycle_order() {
    let (mut app, a, b, c) = fx();
    assert!(app.move_active_project(true));
    assert_eq!(app.project_cycle_order(), vec![b, a, c]);
    let ids: Vec<_> = app.test_state_mut().projects.iter().map(|p| p.id).collect();
    assert_eq!(ids, vec![b, a, c]);
    assert!(app.move_active_project(false));
    assert!(app.move_active_project(false));
    assert_eq!(app.project_cycle_order(), vec![a, c, b]);
}

#[test]
fn a_move_leaves_the_mru_alone() {
    let (mut app, a, b, c) = fx();
    assert_eq!(app.project_mru(), vec![b, a, c]);
    assert!(app.move_project(c, 0));
    assert_eq!(app.project_cycle_order(), vec![c, a, b]);
    assert_eq!(app.project_mru(), vec![b, a, c]);
    assert!(app.move_active_project(true));
    assert_eq!(app.project_mru(), vec![b, a, c]);
}

#[test]
fn nothing_moves_under_a_modal() {
    let (mut app, a, b, c) = fx();
    app.push_modal(Modal::exit_app(0));
    assert!(!app.move_active_project(true));
    assert!(!app.move_project(c, 0));
    assert_eq!(app.project_cycle_order(), vec![a, b, c]);
}

#[test]
fn move_project_moves_a_named_project() {
    let (mut app, a, b, c) = fx();
    assert!(app.move_project(c, 0));
    assert_eq!(app.project_cycle_order(), vec![c, a, b]);
}

#[test]
fn move_active_project_is_false_at_the_ends_and_with_one_project() {
    let (mut app, a, _b, c) = fx();
    app.test_state_mut().set_active_project(a);
    assert!(!app.move_active_project(true));
    app.test_state_mut().set_active_project(c);
    assert!(!app.move_active_project(false));

    let mut single = App::new_test_app().unwrap();
    assert!(!single.move_active_project(true));
    assert!(!single.move_active_project(false));
}
