//! #239: `App::move_project` / `App::move_active_project` reorder the rail
//! and the cycle order, never the MRU, and do nothing under a modal.

use std::time::Duration;

use crate::app::App;
use crate::app::input::router::{CursorShape, InputHost, InputRouter};
use crate::shortcut::ShortcutScheme;
use crate::state::ids::ProjectId;
use crate::state::modal::Modal;
use crate::window::{MOD_CTRL, MOD_SHIFT};

struct QuietHost;

impl InputHost for QuietHost {
    fn set_cursor(&mut self, _shape: CursorShape) {}
    fn double_click_interval(&self) -> Duration {
        Duration::from_millis(500)
    }
    fn double_click_slop(&self) -> (i32, i32) {
        (4, 4)
    }
    fn live_modifiers(&self) -> u32 {
        0
    }
    fn arm_sync_watchdog(&mut self) {}
    fn cancel_sync_watchdog(&mut self) {}
}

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

#[test]
fn a_reorder_mid_cycle_restarts_the_cycle_from_the_new_order() {
    let mut app = App::new_test_app().unwrap();
    let a = app.test_state_mut().projects[0].id;
    let b = app.test_state_mut().add_project("b".into());
    let c = app.test_state_mut().add_project("c".into());
    app.test_state_mut().set_active_project(a);
    let mut host = QuietHost;
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    let mods = MOD_CTRL | MOD_SHIFT;
    let mru = app.project_mru();

    // Ctrl+Shift+Down (Ctrl held): A -> B, cycle in progress, MRU untouched.
    let _ = r.route_key(&mut app, &mut host, 0x28, mods, false, 1);
    assert_eq!(app.state().active_project, Some(b));
    assert_eq!(app.project_mru(), mru, "not committed yet");

    // Move B down: order becomes A, C, B.
    assert!(app.move_active_project(false));
    assert_eq!(app.project_cycle_order(), vec![a, c, b]);

    // Next press follows the new order from B (wraps to A, not C); the
    // first cycle was committed when the order changed.
    let _ = r.route_key(&mut app, &mut host, 0x28, mods, false, 1);
    assert_eq!(app.state().active_project, Some(a));
    assert_eq!(app.project_mru().first().copied(), Some(b));

    // Ctrl release commits the restarted cycle as before.
    r.on_key_up(&mut app, 0x11 /* VK_CONTROL */);
    assert_eq!(app.project_mru().first().copied(), Some(a));
}
