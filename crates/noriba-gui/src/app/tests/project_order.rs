//! #239: `App::move_project` / `App::move_active_project` reorder the rail
//! and the cycle order, never the MRU, and do nothing under a modal.

use std::time::Duration;

use crate::app::App;
use crate::app::input::router::{CursorShape, InputHost, InputRouter};
use crate::shortcut::ShortcutScheme;
use crate::state::ids::ProjectId;
use crate::state::modal::Modal;
use crate::window::{MOD_CMD, MOD_CTRL, MOD_SHIFT};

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

#[test]
fn a_project_deleted_mid_cycle_is_never_activated_by_the_next_press() {
    // #97: deleting a project while the modifier is held restarts the cycle
    // from the current order, so the next press cannot land on the deleted id.
    let mut app = App::new_test_app().unwrap();
    let a = app.test_state_mut().projects[0].id;
    let b = app.test_state_mut().add_project("b".into());
    let c = app.test_state_mut().add_project("c".into());
    app.test_state_mut().set_active_project(a);
    let mut host = QuietHost;
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    let mods = MOD_CTRL | MOD_SHIFT;

    // Ctrl+Shift+Down (Ctrl held): A -> B, cycle in progress.
    let _ = r.route_key(&mut app, &mut host, 0x28, mods, false, 1);
    assert_eq!(app.state().active_project, Some(b));

    // C is deleted with the mouse while Ctrl is still held.
    let _ = app.test_state_mut().delete_project_cascade(c);
    assert_eq!(app.project_cycle_order(), vec![a, b]);

    // Next press steps from B in the current order [A, B]: wraps to A.
    let _ = r.route_key(&mut app, &mut host, 0x28, mods, false, 1);
    assert_eq!(app.state().active_project, Some(a));
}

#[test]
fn a_project_created_mid_cycle_is_where_the_next_press_starts() {
    // #97: a project created (and activated) while the modifier is held
    // restarts the cycle, so the next press steps from the new project.
    let mut app = App::new_test_app().unwrap();
    let a = app.test_state_mut().projects[0].id;
    let b = app.test_state_mut().add_project("b".into());
    let _c = app.test_state_mut().add_project("c".into());
    app.test_state_mut().set_active_project(a);
    let mut host = QuietHost;
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    let mods = MOD_CTRL | MOD_SHIFT;

    // Ctrl+Shift+Down (Ctrl held): A -> B, cycle in progress.
    let _ = r.route_key(&mut app, &mut host, 0x28, mods, false, 1);
    assert_eq!(app.state().active_project, Some(b));

    // D is created with the mouse while Ctrl is still held; the New Project
    // modal activates it.
    let d = app.test_state_mut().add_project("d".into());
    app.test_state_mut().set_active_project(d);

    // Next press steps from D, the last row, and wraps to A (not to C, the
    // row after B in the stale snapshot).
    let _ = r.route_key(&mut app, &mut host, 0x28, mods, false, 1);
    assert_eq!(app.state().active_project, Some(a));
}

fn order(app: &mut App) -> Vec<ProjectId> {
    app.test_state_mut().projects.iter().map(|p| p.id).collect()
}

#[test]
fn move_project_menu_items_follow_the_active_projects_position() {
    use crate::app::menu::MenuCommand::{MoveProjectDown, MoveProjectUp};
    let (mut app, a, b, c) = fx();
    // Middle: both enabled.
    assert!(app.menu_item_enabled(MoveProjectUp));
    assert!(app.menu_item_enabled(MoveProjectDown));
    // First: only Down.
    app.test_state_mut().set_active_project(a);
    assert!(!app.menu_item_enabled(MoveProjectUp));
    assert!(app.menu_item_enabled(MoveProjectDown));
    // Last: only Up.
    app.test_state_mut().set_active_project(c);
    assert!(app.menu_item_enabled(MoveProjectUp));
    assert!(!app.menu_item_enabled(MoveProjectDown));
    // Under a modal: neither.
    app.test_state_mut().set_active_project(b);
    app.push_modal(Modal::exit_app(0));
    assert!(!app.menu_item_enabled(MoveProjectUp));
    assert!(!app.menu_item_enabled(MoveProjectDown));
}

#[test]
fn move_project_menu_items_are_disabled_with_a_single_project() {
    use crate::app::menu::MenuCommand::{MoveProjectDown, MoveProjectUp};
    let app = App::new_test_app().unwrap();
    assert!(!app.menu_item_enabled(MoveProjectUp));
    assert!(!app.menu_item_enabled(MoveProjectDown));
}

#[test]
fn dispatch_menu_moves_the_active_project_and_ignores_disabled_commands() {
    use crate::app::menu::MenuCommand::{MoveProjectDown, MoveProjectUp};
    let (mut app, a, b, c) = fx();
    app.dispatch_menu(MoveProjectDown);
    assert_eq!(order(&mut app), vec![a, c, b]);
    // `b` is now last: Down is disabled and does nothing.
    app.dispatch_menu(MoveProjectDown);
    assert_eq!(order(&mut app), vec![a, c, b]);
    app.dispatch_menu(MoveProjectUp);
    app.dispatch_menu(MoveProjectUp);
    assert_eq!(order(&mut app), vec![b, a, c]);
    // First now: Up is disabled and does nothing.
    app.dispatch_menu(MoveProjectUp);
    assert_eq!(order(&mut app), vec![b, a, c]);
}

#[test]
fn a_focus_loss_commits_the_cycle_and_the_next_press_starts_a_new_one() {
    // #15: a focus loss commits the cycle and drops its snapshot, so the
    // next press starts from the project active at that time.
    let mut app = App::new_test_app().unwrap();
    let a = app.test_state_mut().projects[0].id;
    let b = app.test_state_mut().add_project("b".into());
    let _c = app.test_state_mut().add_project("c".into());
    app.test_state_mut().set_active_project(a);
    let mut host = QuietHost;
    let mut r = InputRouter::with_scheme(ShortcutScheme::Mac);
    let mods = MOD_CMD;

    // Cmd+Down (Cmd held): A -> B, not committed yet.
    let _ = r.route_key(&mut app, &mut host, 0x28, mods, false, 1);
    assert_eq!(app.state().active_project, Some(b));
    assert_ne!(app.project_mru().first().copied(), Some(b));

    r.on_focus_lost(&mut app);
    assert_eq!(app.project_mru().first().copied(), Some(b), "committed");

    // A is activated while noriba is away; the next press starts from A.
    app.test_state_mut().set_active_project(a);
    let _ = r.route_key(&mut app, &mut host, 0x28, mods, false, 1);
    assert_eq!(app.state().active_project, Some(b), "a new cycle from A");
}
