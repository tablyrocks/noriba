//! #239: the rail drag state machine: a press arms it, a move past the
//! threshold starts it, a release drops through `move_project`.

use std::time::Duration;

use noriba_gallery::primitives::Rect;
use noriba_gallery::widgets::{ProjectRail, RailDragView};

use crate::app::App;
use crate::app::input::rail_drag::RailDrag;
use crate::app::input::router::{CursorShape, InputHost, InputRouter};
use crate::shortcut::ShortcutScheme;
use crate::state::ids::ProjectId;
use crate::state::modal::Modal;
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

/// Renders one more frame so `last_tree` reflects the current drag.
fn frame(app: &mut App) {
    let mut host = QuietHost;
    let mut router = InputRouter::with_scheme(ShortcutScheme::Windows);
    router.render_frame(app, &mut host);
}

/// The `drag` of the last tree's Sidebar node.
fn tree_drag(app: &App) -> Option<RailDragView> {
    match sidebar_node(app) {
        WidgetNode::Sidebar { drag, .. } => *drag,
        _ => unreachable!(),
    }
}

fn order(app: &mut App) -> Vec<ProjectId> {
    app.test_state_mut().projects.iter().map(|p| p.id).collect()
}

fn sidebar_node(app: &App) -> &WidgetNode {
    app.last_sidebar_node().expect("a sidebar node")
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

/// A started drag of `b` whose release would move it below `c`.
fn started_drag_below_c(app: &mut App, b: ProjectId, c: ProjectId) {
    let p = centre(app, b);
    app.rail_drag_press(b, p);
    let below_c = centre(app, c);
    assert!(app.rail_drag_move((p.0, below_c.1 + 2.0)));
    assert!(app.rail_drag().is_some_and(RailDrag::started));
}

#[test]
fn focus_loss_cancels_a_started_drag_and_a_release_moves_nothing() {
    let (mut app, a, b, c) = fx();
    started_drag_below_c(&mut app, b, c);
    app.set_window_focus(false);
    assert!(!app.is_rail_dragging());
    app.rail_drag_release();
    assert_eq!(order(&mut app), vec![a, b, c]);
}

#[test]
fn a_modal_cancels_a_started_drag_and_a_release_moves_nothing() {
    let (mut app, a, b, c) = fx();
    started_drag_below_c(&mut app, b, c);
    app.push_modal(Modal::exit_app(0));
    assert!(!app.is_rail_dragging());
    // Release after the modal closes: `move_project` refuses under an open
    // modal, so only a drag that survived the push could reorder now.
    let _ = app.pop_modal();
    app.rail_drag_release();
    assert_eq!(order(&mut app), vec![a, b, c]);
}

#[test]
fn a_sidebar_toggle_cancels_a_started_drag_and_a_release_moves_nothing() {
    let (mut app, a, b, c) = fx();
    started_drag_below_c(&mut app, b, c);
    app.toggle_sidebar();
    assert!(!app.is_rail_dragging());
    app.rail_drag_release();
    assert_eq!(order(&mut app), vec![a, b, c]);
}

/// Full-window invalidations so far (Windows test windows count them).
#[cfg(target_os = "windows")]
fn invalidations(app: &App) -> Option<u32> {
    Some(app.window().test_invalidation_counts().0)
}

#[cfg(not(target_os = "windows"))]
fn invalidations(_app: &App) -> Option<u32> {
    None
}

#[test]
fn a_cancel_drops_any_press_and_repaints_only_a_started_drag() {
    let (mut app, _a, b, _c) = fx();
    let p = centre(&app, b);

    // No drag: nothing to drop, nothing to repaint.
    let before = invalidations(&app);
    app.cancel_rail_drag();
    assert!(!app.is_rail_dragging());
    assert_eq!(invalidations(&app), before);

    // A press that never passed the threshold is dropped too, silently.
    app.rail_drag_press(b, p);
    assert!(app.is_rail_dragging());
    let before = invalidations(&app);
    app.cancel_rail_drag();
    assert!(!app.is_rail_dragging(), "an unstarted press is dropped");
    assert_eq!(invalidations(&app), before);

    // A started drag has a floating tile: exactly one repaint removes it.
    app.rail_drag_press(b, p);
    assert!(app.rail_drag_move((p.0, p.1 + 40.0)));
    let before = invalidations(&app);
    app.cancel_rail_drag();
    assert!(!app.is_rail_dragging());
    assert_eq!(invalidations(&app), before.map(|n| n + 1));
}

#[test]
fn the_cancelling_calls_without_a_drag_change_nothing() {
    let (mut app, a, b, c) = fx();
    app.set_window_focus(false);
    app.set_window_focus(true);
    app.toggle_sidebar();
    app.toggle_sidebar();
    app.push_modal(Modal::exit_app(0));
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
fn the_tree_carries_the_drag_only_while_it_is_started() {
    let (mut app, _a, b, _c) = fx();
    assert_eq!(tree_drag(&app), None);
    let p = centre(&app, b);
    app.rail_drag_press(b, p);
    app.rail_drag_move((p.0, p.1 + 2.0));
    frame(&mut app);
    assert_eq!(tree_drag(&app), None, "under the threshold");
    app.rail_drag_move((p.0, p.1 + 6.0));
    frame(&mut app);
    let view = tree_drag(&app).expect("started");
    assert_eq!(view.source, 1);
    assert_eq!(view.pointer_y, p.1 + 6.0);
    app.rail_drag_release();
    frame(&mut app);
    assert_eq!(tree_drag(&app), None, "after the release");
}

#[test]
fn a_cancelled_drag_leaves_the_tree_on_the_next_frame() {
    let (mut app, _a, b, _c) = fx();
    let p = centre(&app, b);
    app.rail_drag_press(b, p);
    app.rail_drag_move((p.0, p.1 + 6.0));
    frame(&mut app);
    assert!(tree_drag(&app).is_some());
    app.cancel_rail_drag();
    frame(&mut app);
    assert_eq!(tree_drag(&app), None);
}

#[test]
fn the_release_takes_the_source_from_the_tree_not_the_state() {
    let (mut app, a, b, c) = fx();
    let p = centre(&app, b);
    app.rail_drag_press(b, p);
    // Between b and c: b's own slot, so the drop moves nothing.
    assert!(app.rail_drag_move((p.0, p.1 + 5.0)));
    // `a` disappears after the last frame; the tree still shows a, b, c.
    app.test_state_mut().remove_project(a);
    app.rail_drag_release();
    assert_eq!(order(&mut app), vec![b, c]);
}

#[test]
fn without_a_tree_the_grip_falls_back_to_the_tile_middle() {
    let mut app = App::new_test_app().unwrap();
    assert!(app.last_tree.is_none());
    let pid = app.test_state_mut().projects[0].id;
    app.rail_drag_press(pid, (20.0, 20.0));
    assert!(app.rail_drag_move((20.0, 40.0)));
    let drag = app.rail_drag().expect("a drag");
    assert!((drag.grab_dy() - ProjectRail::CELL_PX / 2.0).abs() < f32::EPSILON);
}

#[test]
fn a_release_without_a_tree_moves_nothing() {
    let mut app = App::new_test_app().unwrap();
    let a = app.test_state_mut().projects[0].id;
    let b = app.test_state_mut().add_project("b".into());
    assert!(app.last_tree.is_none());
    app.rail_drag_press(a, (20.0, 20.0));
    assert!(app.rail_drag_move((20.0, 400.0)));
    app.rail_drag_release();
    assert!(!app.is_rail_dragging());
    assert_eq!(order(&mut app), vec![a, b]);
}

#[test]
fn the_helper_rail_tile_rects_equal_the_trees() {
    let (app, _a, _b, _c) = fx();
    let node = sidebar_node(&app);
    let sidebar = gallery_sidebar_from_node(node, None, None).expect("a sidebar");
    let WidgetNode::Sidebar { tiles, .. } = node else {
        unreachable!()
    };
    let from_tree: Vec<Rect> = tiles.iter().map(|t| t.rect).collect();
    assert_eq!(sidebar.rail.tile_rects(), from_tree);
}

// ---- Router level (Task 9): presses, moves, releases and Esc ----

mod routed {
    use std::path::PathBuf;
    use std::time::Duration;

    use crate::app::App;
    use crate::app::input::router::{CursorShape, InputHost, InputRouter, KeyRouted};
    use crate::shortcut::ShortcutScheme;
    use crate::state::ids::{ProjectId, TerminalId};
    use crate::viewer::mouse::ViewerMouse;
    use crate::widget_id::WidgetId;
    use crate::window::{MB_LEFT, MouseButton};

    #[derive(Default)]
    struct Rec {
        page: bool,
        sent: Vec<ViewerMouse>,
    }

    impl InputHost for Rec {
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
        fn forward_viewer_mouse(&mut self, ev: ViewerMouse) {
            self.sent.push(ev);
        }
        fn viewer_page_shown(&self) -> bool {
            self.page
        }
    }

    type Fake = std::sync::Arc<std::sync::Mutex<noriba_pty::FakePty>>;

    struct Fx {
        app: App,
        router: InputRouter,
        host: Rec,
        fake: Fake,
        tid: TerminalId,
        a: ProjectId,
        b: ProjectId,
        c: ProjectId,
    }

    /// Display order [a, b, c], a active (its terminal has the fake PTY).
    fn fx() -> Fx {
        let mut app = App::new_test_app().unwrap();
        app.test_disable_viewer_watch();
        let (tid, fake) = app.test_seed_fake_session();
        let a = app.test_state_mut().projects[0].id;
        let b = app.test_state_mut().add_project("b".into());
        let c = app.test_state_mut().add_project("c".into());
        app.test_state_mut().set_active_project(a);
        let mut host = Rec::default();
        let mut router = InputRouter::with_scheme(ShortcutScheme::Windows);
        router.render_frame(&mut app, &mut host);
        Fx {
            app,
            router,
            host,
            fake,
            tid,
            a,
            b,
            c,
        }
    }

    impl Fx {
        fn centre(&self, pid: ProjectId) -> (i32, i32) {
            let (l, t, r, b) = self
                .app
                .test_widget_rect_px(&WidgetId::SidebarProject(pid))
                .expect("tile laid out");
            ((l + r) / 2, (t + b) / 2)
        }
        fn down(&mut self, button: MouseButton, p: (i32, i32)) {
            self.router
                .on_mouse_down(&mut self.app, &mut self.host, button, p.0, p.1, 0);
        }
        fn mv(&mut self, p: (i32, i32)) {
            self.router
                .on_mouse_move(&mut self.app, &mut self.host, p.0, p.1, MB_LEFT, 0);
        }
        fn up(&mut self, p: (i32, i32)) {
            self.router
                .on_mouse_up(&mut self.app, &mut self.host, MouseButton::Left, p.0, p.1);
        }
        /// Moves in steps from `from` to `to`, rendering a frame at the end.
        fn drag_to(&mut self, from: (i32, i32), to: (i32, i32)) {
            for i in 1..=6 {
                let f = i as f32 / 6.0;
                self.mv((
                    from.0 + ((to.0 - from.0) as f32 * f) as i32,
                    from.1 + ((to.1 - from.1) as f32 * f) as i32,
                ));
            }
            self.router.render_frame(&mut self.app, &mut self.host);
        }
        fn order(&mut self) -> Vec<ProjectId> {
            self.app
                .test_state_mut()
                .projects
                .iter()
                .map(|p| p.id)
                .collect()
        }
        fn active(&mut self) -> Option<ProjectId> {
            self.app.test_state_mut().active_project
        }
    }

    #[test]
    fn a_press_activates_at_once_and_a_release_without_moving_keeps_the_order() {
        let mut f = fx();
        let pb = f.centre(f.b);
        f.down(MouseButton::Left, pb);
        assert_eq!(f.active(), Some(f.b), "activates on press");
        f.up(pb);
        assert_eq!(f.order(), vec![f.a, f.b, f.c]);
        assert!(!f.app.is_rail_dragging());
    }

    #[test]
    fn dragging_b_below_c_reorders_and_keeps_b_active_and_the_mru() {
        let mut f = fx();
        let (pb, pc) = (f.centre(f.b), f.centre(f.c));
        f.down(MouseButton::Left, pb);
        let mru = f.app.project_mru();
        assert_eq!(mru[0], f.b);
        f.drag_to(pb, (pc.0, pc.1 + 30));
        assert!(f.app.rail_drag().is_some_and(|d| d.started()));
        f.up((pc.0, pc.1 + 30));
        assert_eq!(f.order(), vec![f.a, f.c, f.b]);
        assert_eq!(f.active(), Some(f.b));
        assert_eq!(
            f.app.project_mru(),
            mru,
            "the reorder did not reseed the MRU"
        );
        assert!(!f.app.is_rail_dragging());
    }

    #[test]
    fn a_press_after_a_lost_release_drops_the_stale_drag() {
        let mut f = fx();
        let (pa, pb, pc) = (f.centre(f.a), f.centre(f.b), f.centre(f.c));
        f.down(MouseButton::Left, pb);
        f.drag_to(pb, (pc.0, pc.1 + 30));
        assert!(f.app.rail_drag().is_some_and(|d| d.started()));
        f.down(MouseButton::Left, pa);
        assert_eq!(f.order(), vec![f.a, f.b, f.c]);
        assert_eq!(f.active(), Some(f.a));
        assert!(
            f.app.rail_drag().is_some_and(|d| !d.started()),
            "only the new press"
        );
    }

    #[test]
    fn a_press_off_the_rail_after_a_lost_release_ends_the_stale_drag() {
        let mut f = fx();
        let (pa, pc) = (f.centre(f.a), f.centre(f.c));
        f.down(MouseButton::Left, pa);
        f.drag_to(pa, (pc.0, pc.1 + 30));
        assert!(f.app.rail_drag().is_some_and(|d| d.started()));
        // The release was lost; the next press lands on the terminal body.
        let r = f
            .app
            .main_terminal_body_rect()
            .expect("terminal body drawn");
        let s = f.app.present_scale();
        let body = (
            ((r.x + r.width / 2.0) * s) as i32,
            ((r.y + r.height / 2.0) * s) as i32,
        );
        f.down(MouseButton::Left, body);
        assert!(!f.app.is_rail_dragging(), "the stale drag is gone");
        assert_eq!(f.order(), vec![f.a, f.b, f.c]);
    }

    #[test]
    fn esc_cancels_a_started_drag_and_never_reaches_the_pty() {
        let mut f = fx();
        // A owns the fake session and stays active, so a leaked Esc would
        // reach the PTY.
        let (pa, pc) = (f.centre(f.a), f.centre(f.c));
        f.down(MouseButton::Left, pa);
        f.drag_to(pa, (pc.0, pc.1 + 30));
        assert!(f.app.rail_drag().is_some_and(|d| d.started()));
        let routed = f
            .router
            .route_key(&mut f.app, &mut f.host, 0x1B, 0, false, 1);
        assert_eq!(routed, KeyRouted::Consumed);
        assert!(!f.app.is_rail_dragging());
        f.up((pc.0, pc.1 + 30));
        assert_eq!(f.order(), vec![f.a, f.b, f.c]);
        assert!(f.fake.lock().unwrap().outgoing().is_empty());
    }

    #[test]
    fn esc_without_a_started_drag_is_untouched() {
        let mut f = fx();
        let _ = f
            .router
            .route_key(&mut f.app, &mut f.host, 0x1B, 0, false, 1);
        assert_eq!(f.fake.lock().unwrap().outgoing(), b"\x1b");
    }

    #[test]
    fn a_double_click_on_a_tile_creates_no_drag() {
        let mut f = fx();
        let pb = f.centre(f.b);
        f.down(MouseButton::Left, pb);
        f.up(pb);
        f.down(MouseButton::Left, pb);
        assert!(!f.app.is_rail_dragging());
    }

    #[test]
    fn a_right_press_during_a_drag_does_nothing() {
        let mut f = fx();
        let (pb, pc) = (f.centre(f.b), f.centre(f.c));
        f.down(MouseButton::Left, pb);
        f.drag_to(pb, (pc.0, pc.1 + 30));
        f.down(MouseButton::Right, pc);
        assert!(f.app.rail_drag().is_some_and(|d| d.started()), "no cancel");
        assert_eq!(f.active(), Some(f.b), "no dispatch");
    }

    #[test]
    fn a_move_with_the_button_up_does_not_cancel() {
        let mut f = fx();
        let pb = f.centre(f.b);
        f.down(MouseButton::Left, pb);
        f.router
            .on_mouse_move(&mut f.app, &mut f.host, pb.0 + 20, pb.1 + 20, 0, 0);
        assert!(f.app.is_rail_dragging());
    }

    #[test]
    fn a_drag_over_the_viewer_page_keeps_going_and_sends_it_nothing() {
        let _guard = super::super::viewer_test_guard();
        let mut f = fx();
        let tid = f.tid;
        f.app
            .test_state_mut()
            .viewer
            .open(tid, PathBuf::from("/w/a.md"), true);
        f.host.page = true;
        f.app.render().unwrap();
        let body = {
            let (l, t, r, b) = f
                .app
                .test_widget_rect_px(&WidgetId::ViewerBody(tid))
                .expect("viewer body drawn");
            ((l + r) / 2, (t + b) / 2)
        };
        // A (the active project, which owns the page) is dragged across it.
        let (pa, pc) = (f.centre(f.a), f.centre(f.c));
        f.down(MouseButton::Left, pa);
        f.router.render_frame(&mut f.app, &mut f.host);
        f.mv((pa.0, pa.1 + 20));
        f.mv(body);
        f.router.render_frame(&mut f.app, &mut f.host);
        assert!(f.app.rail_drag().is_some_and(|d| d.started()));
        // A right press over the page during the drag goes nowhere.
        f.down(MouseButton::Right, body);
        assert!(f.app.rail_drag().is_some_and(|d| d.started()));
        let below_c = (pc.0, pc.1 + 30);
        f.mv(below_c);
        f.up(below_c);
        assert_eq!(f.order(), vec![f.b, f.c, f.a], "the release reorders");
        assert!(
            f.host.sent.is_empty(),
            "no page events: {}",
            f.host.sent.len()
        );
        assert!(!f.app.is_rail_dragging());
    }
}

// ---- Edge auto-scroll (Task 11) ----

mod autoscroll {
    use std::time::{Duration, Instant};

    use noriba_gallery::primitives::Rect;

    use super::{centre, frame, fx, sidebar_node};
    use crate::app::App;
    use crate::app::frame_deadlines::DeadlineKind;
    use crate::state::ids::ProjectId;
    use crate::widget_tree::draw::gallery_sidebar_from_node;

    fn rail_geometry(app: &App) -> (Rect, f32) {
        let rail = gallery_sidebar_from_node(sidebar_node(app), None, None)
            .expect("a sidebar")
            .rail;
        (rail.list_rect(), rail.max_scroll())
    }

    /// A rail that overflows by at least 60 DIP, scrolled to the top; returns
    /// the first project, the list rect and the max scroll.
    fn overflow() -> (App, ProjectId, Rect, f32) {
        let (mut app, a, _b, _c) = fx();
        let mut n = 0;
        while rail_geometry(&app).1 < 60.0 {
            n += 1;
            assert!(n < 80, "the rail never overflowed");
            app.test_state_mut().add_project(format!("p{n}"));
            frame(&mut app);
        }
        app.test_state_mut().rail_scroll_y = 0.0;
        frame(&mut app);
        let (list, max) = rail_geometry(&app);
        assert!(max >= 60.0, "reachable: the rail overflows");
        (app, a, list, max)
    }

    fn x_of(app: &App, pid: ProjectId) -> f32 {
        centre(app, pid).0
    }

    /// Presses the first tile and starts the drag at `y`.
    fn start_at(app: &mut App, a: ProjectId, y: f32) {
        let p = centre(app, a);
        app.rail_drag_press(a, p);
        let x = x_of(app, a);
        assert!(app.rail_drag_move((x, y)));
    }

    fn deadline(app: &App) -> Option<Instant> {
        app.frame_deadlines
            .deadline_of(DeadlineKind::RailAutoScroll)
    }

    fn last_step(app: &App) -> Option<Instant> {
        app.rail_drag().expect("a drag").last_step()
    }

    #[test]
    fn the_first_step_in_a_band_only_records_the_time_and_arms() {
        let (mut app, a, list, _max) = overflow();
        assert_eq!(deadline(&app), None);
        start_at(&mut app, a, list.bottom() - 12.0);
        assert_eq!(app.state().rail_scroll_y, 0.0, "no jump on entry");
        assert!(last_step(&app).is_some());
        assert!(deadline(&app).is_some(), "the loop is armed");
    }

    #[test]
    fn a_step_in_the_bottom_band_scrolls_by_velocity_times_elapsed_and_arms_16ms_ahead() {
        let (mut app, a, list, _max) = overflow();
        start_at(&mut app, a, list.bottom() - 12.0);
        let now = Instant::now();
        app.test_set_rail_last_step(Some(now - Duration::from_millis(100)));
        app.test_force_deadline_due(DeadlineKind::RailAutoScroll);
        app.step_rail_autoscroll(now);
        // Half of 480 DIP/s for 0.1 s.
        assert!((app.state().rail_scroll_y - 24.0).abs() < 0.01);
        assert_eq!(last_step(&app), Some(now));
        assert_eq!(deadline(&app), Some(now + Duration::from_millis(16)));
    }

    #[test]
    fn a_step_in_the_top_band_scrolls_back_up() {
        let (mut app, a, list, max) = overflow();
        app.test_state_mut().rail_scroll_y = max;
        frame(&mut app);
        start_at(&mut app, a, list.y + 12.0);
        let now = Instant::now();
        app.test_set_rail_last_step(Some(now - Duration::from_millis(100)));
        app.step_rail_autoscroll(now);
        assert!((app.state().rail_scroll_y - (max - 24.0)).abs() < 0.01);
    }

    #[test]
    fn a_step_clamps_at_max_scroll_and_the_next_one_disarms() {
        let (mut app, a, list, max) = overflow();
        app.test_state_mut().rail_scroll_y = max - 5.0;
        start_at(&mut app, a, list.bottom());
        let now = Instant::now();
        app.test_set_rail_last_step(Some(now - Duration::from_secs(1)));
        app.step_rail_autoscroll(now);
        assert_eq!(app.state().rail_scroll_y, max, "clamped, not past the end");
        app.test_force_deadline_due(DeadlineKind::RailAutoScroll);
        app.step_rail_autoscroll(now + Duration::from_millis(16));
        assert_eq!(app.state().rail_scroll_y, max);
        assert_eq!(deadline(&app), None, "nothing left to scroll");
        assert_eq!(last_step(&app), None);
    }

    #[test]
    fn at_the_end_of_the_range_there_is_no_scroll_and_no_deadline() {
        let (mut app, a, list, max) = overflow();
        app.test_state_mut().rail_scroll_y = max;
        start_at(&mut app, a, list.bottom() - 12.0);
        app.test_force_deadline_due(DeadlineKind::RailAutoScroll);
        app.step_rail_autoscroll(Instant::now());
        assert_eq!(app.state().rail_scroll_y, max);
        assert_eq!(deadline(&app), None);
        assert_eq!(last_step(&app), None);
    }

    #[test]
    fn leaving_the_band_disarms_and_forgets_the_last_step() {
        let (mut app, a, list, _max) = overflow();
        start_at(&mut app, a, list.bottom() - 12.0);
        assert!(deadline(&app).is_some());
        let x = x_of(&app, a);
        assert!(app.rail_drag_move((x, list.y + list.height / 2.0)));
        assert_eq!(deadline(&app), None);
        assert_eq!(last_step(&app), None);
    }

    #[test]
    fn a_release_disarms() {
        let (mut app, a, list, _max) = overflow();
        start_at(&mut app, a, list.bottom() - 12.0);
        assert!(deadline(&app).is_some());
        app.rail_drag_release();
        assert_eq!(deadline(&app), None);
    }

    #[test]
    fn a_release_below_a_mid_scrolled_list_lands_at_the_visible_bottom_edge() {
        let (mut app, a, list, max) = overflow();
        app.test_state_mut().rail_scroll_y = max / 2.0;
        frame(&mut app);
        let expected = {
            let rail = gallery_sidebar_from_node(sidebar_node(&app), None, None)
                .expect("a sidebar")
                .rail;
            let slot = rail.drop_slot(list.bottom());
            assert!(
                slot < app.state().projects.len(),
                "not the end of the order"
            );
            slot - 1 // the source (index 0) is above the slot
        };
        start_at(&mut app, a, list.y + 20.0);
        let x = x_of(&app, a);
        assert!(app.rail_drag_move((x, list.bottom() + 40.0)));
        app.rail_drag_release();
        let at = super::order(&mut app)
            .iter()
            .position(|p| *p == a)
            .expect("the project is still there");
        assert_eq!(at, expected);
    }

    #[test]
    fn a_cancel_disarms() {
        let (mut app, a, list, _max) = overflow();
        start_at(&mut app, a, list.bottom() - 12.0);
        assert!(deadline(&app).is_some());
        app.cancel_rail_drag();
        assert_eq!(deadline(&app), None);
    }

    #[test]
    fn an_unstarted_press_never_scrolls_or_arms() {
        let (mut app, a, _list, _max) = overflow();
        let p = centre(&app, a);
        app.rail_drag_press(a, p);
        app.test_force_deadline_due(DeadlineKind::RailAutoScroll);
        app.step_rail_autoscroll(Instant::now());
        assert_eq!(app.state().rail_scroll_y, 0.0);
        assert_eq!(deadline(&app), None);
    }

    #[test]
    fn at_the_top_of_the_range_there_is_no_scroll_and_no_deadline() {
        let (mut app, a, list, _max) = overflow();
        assert_eq!(app.state().rail_scroll_y, 0.0);
        start_at(&mut app, a, list.y + 12.0);
        app.test_force_deadline_due(DeadlineKind::RailAutoScroll);
        app.step_rail_autoscroll(Instant::now());
        assert_eq!(app.state().rail_scroll_y, 0.0);
        assert_eq!(deadline(&app), None);
        assert_eq!(last_step(&app), None);
    }

    #[test]
    fn a_due_deadline_frame_advances_the_scroll_and_rearms_ahead() {
        let (mut app, a, list, _max) = overflow();
        start_at(&mut app, a, list.bottom() - 12.0);
        let before = Instant::now();
        app.test_set_rail_last_step(Some(before - Duration::from_millis(100)));
        app.test_force_deadline_due(DeadlineKind::RailAutoScroll);
        frame(&mut app);
        assert!(
            app.state().rail_scroll_y >= 24.0,
            "scrolled by the frame: {}",
            app.state().rail_scroll_y
        );
        let at = deadline(&app).expect("the next step is armed");
        // Ahead of the moment the frame started, so the presented frame did
        // not clear the next step.
        assert!(at > before, "armed ahead of the frame, not cleared");
    }

    #[test]
    fn a_step_that_scrolls_notes_the_change_to_the_frame_policy() {
        let (mut app, a, list, _max) = overflow();
        start_at(&mut app, a, list.bottom() - 12.0);
        frame(&mut app);
        assert!(!app.test_frame_policy_must_be_full(), "reachable: clean");
        let now = Instant::now();
        app.test_set_rail_last_step(Some(now - Duration::from_millis(100)));
        app.step_rail_autoscroll(now);
        assert!(app.state().rail_scroll_y > 0.0);
        assert!(app.test_frame_policy_must_be_full());
    }

    #[test]
    fn a_held_unstarted_press_in_the_bottom_band_does_not_scroll() {
        let (mut app, a, list, _max) = overflow();
        let x = x_of(&app, a);
        app.rail_drag_press(a, (x, list.bottom() - 12.0));
        let now = Instant::now();
        app.test_set_rail_last_step(Some(now - Duration::from_millis(100)));
        app.step_rail_autoscroll(now);
        assert_eq!(app.state().rail_scroll_y, 0.0);
        assert_eq!(deadline(&app), None);
    }
}
