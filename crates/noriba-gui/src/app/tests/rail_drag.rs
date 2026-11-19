//! #239: the rail drag state machine: a press arms it, a move past the
//! threshold starts it, a release drops through `move_project`.

use std::time::Duration;

use noriba_gallery::primitives::Rect;

use crate::app::App;
use crate::app::input::router::{CursorShape, InputHost, InputRouter};
use crate::shortcut::ShortcutScheme;
use crate::state::ids::ProjectId;
use crate::widget_tree::WidgetNode;
use crate::widget_tree::draw::gallery_sidebar_from_node;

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

/// Display order [a, b, c], a frame rendered so `last_tree` exists.
fn fx() -> (App, ProjectId, ProjectId, ProjectId) {
    let mut app = App::new_test_app().unwrap();
    let a = app.test_state_mut().projects[0].id;
    let b = app.test_state_mut().add_project("b".into());
    let c = app.test_state_mut().add_project("c".into());
    app.test_state_mut().set_active_project(b);
    let mut host = QuietHost;
    let mut router = InputRouter::with_scheme(ShortcutScheme::Windows);
    router.render_frame(&mut app, &mut host);
    (app, a, b, c)
}

fn order(app: &mut App) -> Vec<ProjectId> {
    app.test_state_mut().projects.iter().map(|p| p.id).collect()
}

fn sidebar_node(app: &App) -> &WidgetNode {
    app.last_tree
        .as_ref()
        .expect("a rendered frame")
        .nodes
        .iter()
        .find(|n| matches!(n, WidgetNode::Sidebar { .. }))
        .expect("a sidebar node")
}

/// The tile rect of `pid` in the last tree, in DIP.
fn tile_rect(app: &App, pid: ProjectId) -> Rect {
    match sidebar_node(app) {
        WidgetNode::Sidebar { tiles, .. } => tiles
            .iter()
            .find(|t| t.pid == pid)
            .map(|t| t.rect)
            .expect("tile in the tree"),
        _ => unreachable!(),
    }
}

fn centre(app: &App, pid: ProjectId) -> (f32, f32) {
    let r = tile_rect(app, pid);
    (r.x + r.width / 2.0, r.y + r.height / 2.0)
}

#[test]
fn a_press_and_a_small_move_is_not_a_drag() {
    let (mut app, a, b, c) = fx();
    let p = centre(&app, b);
    app.rail_drag_press(b, p);
    assert!(app.is_rail_dragging());
    assert!(!app.rail_drag_move((p.0, p.1 + 3.0)));
    assert!(app.rail_drag_view().is_none());
    app.rail_drag_release();
    assert!(!app.is_rail_dragging());
    assert_eq!(order(&mut app), vec![a, b, c]);
}

#[test]
fn a_drag_released_at_its_own_slot_changes_nothing() {
    let (mut app, a, b, c) = fx();
    let p = centre(&app, b);
    app.rail_drag_press(b, p);
    assert!(app.rail_drag_move((p.0, p.1 + 5.0)));
    app.rail_drag_release();
    assert_eq!(order(&mut app), vec![a, b, c]);
    assert!(!app.is_rail_dragging());
}

#[test]
fn dragging_b_below_c_moves_it_last_and_keeps_the_mru() {
    let (mut app, a, b, c) = fx();
    let mru = app.project_mru();
    let p = centre(&app, b);
    app.rail_drag_press(b, p);
    let below_c = centre(&app, c);
    assert!(app.rail_drag_move((p.0, below_c.1 + 2.0)));
    app.rail_drag_release();
    assert_eq!(order(&mut app), vec![a, c, b]);
    assert_eq!(app.project_mru(), mru);
    assert!(!app.is_rail_dragging());
}

#[test]
fn dragging_c_above_a_moves_it_first() {
    let (mut app, a, b, c) = fx();
    let p = centre(&app, c);
    app.rail_drag_press(c, p);
    let above_a = centre(&app, a);
    assert!(app.rail_drag_move((p.0, above_a.1 - 2.0)));
    app.rail_drag_release();
    assert_eq!(order(&mut app), vec![c, a, b]);
}

#[test]
fn a_project_added_mid_drag_does_not_derail_the_drop() {
    let (mut app, a, b, c) = fx();
    let p = centre(&app, b);
    app.rail_drag_press(b, p);
    let below_c = centre(&app, c);
    assert!(app.rail_drag_move((p.0, below_c.1 + 2.0)));
    let d = app.test_state_mut().add_project("d".into());
    app.rail_drag_release();
    // The tree still shows a, b, c; b is looked up by id and lands after c.
    assert_eq!(order(&mut app), vec![a, c, b, d]);
}

#[test]
fn cancel_after_a_start_leaves_the_order_and_ends_the_drag() {
    let (mut app, a, b, c) = fx();
    let p = centre(&app, b);
    app.rail_drag_press(b, p);
    assert!(app.rail_drag_move((p.0, p.1 + 40.0)));
    app.cancel_rail_drag();
    assert!(!app.is_rail_dragging());
    assert_eq!(order(&mut app), vec![a, b, c]);
}

#[test]
fn the_view_appears_at_the_start_with_the_source_index() {
    let (mut app, _a, b, _c) = fx();
    let p = centre(&app, b);
    app.rail_drag_press(b, p);
    assert!(app.rail_drag_view().is_none());
    app.rail_drag_move((p.0, p.1 + 6.0));
    let view = app.rail_drag_view().expect("started");
    assert_eq!(view.source, 1);
    assert_eq!(view.pointer_y, p.1 + 6.0);
    let top = tile_rect(&app, b).y;
    assert!((view.grab_dy - (p.1 - top)).abs() < 0.01);
    let drag = app.rail_drag().expect("a drag");
    assert!(drag.started());
    assert_eq!(drag.pid(), b);
    assert_eq!(drag.pointer(), (p.0, p.1 + 6.0));
    assert!((drag.grab_dy() - view.grab_dy).abs() < f32::EPSILON);
}

#[test]
fn the_helper_rail_tile_rects_equal_the_trees() {
    let (app, _a, _b, _c) = fx();
    let node = sidebar_node(&app);
    let sidebar = gallery_sidebar_from_node(node, None).expect("a sidebar");
    let WidgetNode::Sidebar { tiles, .. } = node else {
        unreachable!()
    };
    let from_tree: Vec<Rect> = tiles.iter().map(|t| t.rect).collect();
    assert_eq!(sidebar.rail.tile_rects(), from_tree);
}
