//! #476: dragging a preview card through the router: a click selects at the
//! release, a drag reorders the project's terminals and nothing else.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_pty::FakePty;

use super::links_hover::Rec;
use crate::app::App;
use crate::app::frame_deadlines::DeadlineKind;
use crate::app::input::preview_drag::PREVIEW_SCROLL_STEP;
use crate::app::input::router::{InputRouter, KeyRouted};
use crate::app::menu::MenuCommand;
use crate::shortcut::ShortcutScheme;
use crate::state::ids::TerminalId;
use crate::state::modal::Modal;
use crate::widget_id::WidgetId;
use crate::widget_tree::WidgetNode;
use crate::widget_tree::node::PreviewDragNode;
use crate::window::{MB_LEFT, MouseButton};
use noriba_gallery::widgets::PreviewRow;

struct Fx {
    app: App,
    router: InputRouter,
    host: Rec,
    tids: Vec<TerminalId>,
    active: TerminalId,
    fakes: Vec<Arc<Mutex<FakePty>>>,
}

/// `n` terminals, the first one active, one frame drawn.
fn fx(n: usize) -> Fx {
    let mut app = App::new_test_app().unwrap();
    let (active, fake) = app.test_seed_fake_session();
    let mut fakes = vec![fake];
    for _ in 1..n {
        fakes.push(app.test_seed_fake_session_inactive().1);
    }
    let tids = order(&app);
    assert_eq!(tids.len(), n);
    let mut f = Fx {
        app,
        router: InputRouter::with_scheme(ShortcutScheme::Windows),
        host: Rec::default(),
        tids,
        active,
        fakes,
    };
    f.frame();
    f
}

fn order(app: &App) -> Vec<TerminalId> {
    let pid = app.state().active_project;
    let project = app.state().projects.iter().find(|p| Some(p.id) == pid);
    project.unwrap().terminals.iter().map(|t| t.id).collect()
}

impl Fx {
    fn frame(&mut self) {
        self.router.render_frame(&mut self.app, &mut self.host);
    }

    fn carousel(&self) -> (&PreviewRow, Option<&PreviewDragNode>) {
        let nodes = &self.app.last_tree.as_ref().expect("a frame").nodes;
        nodes
            .iter()
            .find_map(|n| match n {
                WidgetNode::PreviewCarousel { row, drag, .. } => Some((row, drag.as_ref())),
                _ => None,
            })
            .expect("a carousel")
    }

    /// A point of card `i`: `part` of its width from the left, mid height.
    fn at(&self, i: usize, part: f32) -> (f32, f32) {
        let r = self.carousel().0.card_rect(i);
        (r.x + r.width * part, r.y + r.height / 2.0)
    }

    fn px(&self, p: (f32, f32)) -> (i32, i32) {
        let s = self.app.input_scale();
        ((p.0 * s).round() as i32, (p.1 * s).round() as i32)
    }

    fn press(&mut self, p: (f32, f32)) {
        let (x, y) = self.px(p);
        self.router
            .on_mouse_down(&mut self.app, &mut self.host, MouseButton::Left, x, y, 0);
    }

    fn drag_to(&mut self, p: (f32, f32)) {
        let (x, y) = self.px(p);
        self.router
            .on_mouse_move(&mut self.app, &mut self.host, x, y, MB_LEFT, 0);
    }

    fn release(&mut self, p: (f32, f32)) {
        let (x, y) = self.px(p);
        self.router
            .on_mouse_up(&mut self.app, &mut self.host, MouseButton::Left, x, y);
    }

    fn assert_nothing_typed(&self) {
        for fake in &self.fakes {
            assert!(fake.lock().unwrap().outgoing().is_empty());
        }
    }
}

#[test]
fn a_press_selects_nothing_and_the_release_selects() {
    let mut f = fx(2);
    let p = f.at(1, 0.3);
    f.press(p);
    assert_eq!(f.app.state().active_terminal, Some(f.active));
    f.drag_to((p.0 + 2.0, p.1));
    f.release(p);
    assert_eq!(f.app.state().active_terminal, Some(f.tids[1]));
    assert_eq!(order(&f.app), f.tids);
    assert!(!f.app.is_preview_dragging());
}

#[test]
fn a_drag_moves_the_card_and_keeps_the_active_terminal() {
    let mut f = fx(2);
    let (a, b) = (f.tids[0], f.tids[1]);
    let (from, to) = (f.at(1, 0.3), f.at(0, 0.2));
    f.press(from);
    f.drag_to(to);
    f.frame();
    let (row, drag) = f.carousel();
    let drag = drag.expect("a floating card");
    assert_eq!((drag.card.tid, drag.view.source), (b, 1));
    assert!(row.line_rect(&drag.view).is_some());
    assert_eq!(drag.card.rect, row.floating_rect(&drag.view));
    assert_eq!(order(&f.app), [a, b], "nothing moves before the drop");

    f.release(to);
    assert_eq!(order(&f.app), [b, a]);
    assert_eq!(f.app.state().active_terminal, Some(f.active));
    f.assert_nothing_typed();
    f.frame();
    assert!(f.carousel().1.is_none());

    // And back to the right, past the last card.
    let (from, to) = (f.at(0, 0.3), f.at(1, 0.9));
    f.press(from);
    f.drag_to(to);
    f.release(to);
    assert_eq!(order(&f.app), [a, b]);
}

#[test]
fn a_drop_on_its_own_place_changes_and_selects_nothing() {
    let mut f = fx(2);
    let p = f.at(1, 0.3);
    f.press(p);
    f.drag_to((p.0 + 20.0, p.1));
    f.release((p.0 + 20.0, p.1));
    assert_eq!(order(&f.app), f.tids);
    assert_eq!(f.app.state().active_terminal, Some(f.active));
}

#[test]
fn the_close_button_starts_no_drag() {
    let mut f = fx(2);
    let close = WidgetId::CloseTerminalButton(f.tids[1]);
    let r = f.app.hits.rect_of(&close).expect("a close button");
    f.press((r.x + r.width / 2.0, r.y + r.height / 2.0));
    assert!(!f.app.is_preview_dragging());
}

#[test]
fn a_lone_terminal_beside_a_remote_one_does_not_start_to_drag() {
    let mut f = fx(1);
    let pid = f.app.state().active_project.unwrap();
    f.app.test_seed_remote_terminal(pid, 80, 24, b"$ ");
    f.frame();
    let p = f.at(0, 0.3);
    f.press(p);
    assert!(f.app.is_preview_dragging(), "armed");
    f.drag_to((p.0 + 40.0, p.1));
    f.frame();
    assert!(f.carousel().1.is_none());
    f.release(p);
    assert_eq!(f.app.state().active_terminal, Some(f.active), "a click");
}

/// A started drag of card 1 held over card 0.
fn started() -> (Fx, (f32, f32)) {
    let mut f = fx(2);
    let (from, to) = (f.at(1, 0.3), f.at(0, 0.2));
    f.press(from);
    f.drag_to(to);
    (f, to)
}

#[test]
fn esc_cancels_a_started_drag_and_reaches_nobody() {
    let (mut f, to) = started();
    let routed = f
        .router
        .route_key(&mut f.app, &mut f.host, 0x1B, 0, false, 1);
    assert_eq!(routed, KeyRouted::Consumed);
    f.release(to);
    assert_eq!(order(&f.app), f.tids);
    assert_eq!(f.app.state().active_terminal, Some(f.active));
    f.assert_nothing_typed();
}

#[test]
fn focus_loss_a_modal_and_the_toggles_cancel_the_drag() {
    let cancels: [fn(&mut App); 4] = [
        |app| app.set_window_focus(false),
        |app| {
            app.push_modal(Modal::exit_app(0));
            let _ = app.pop_modal();
        },
        App::toggle_sidebar,
        App::toggle_previews,
    ];
    for (i, cancel) in cancels.into_iter().enumerate() {
        let (mut f, to) = started();
        cancel(&mut f.app);
        assert!(!f.app.is_preview_dragging(), "{i}");
        f.release(to);
        assert_eq!(order(&f.app), f.tids, "{i}");
    }
}

#[test]
fn a_lost_release_is_dropped_by_the_next_press() {
    let (mut f, _) = started();
    let p = f.at(0, 0.3);
    f.press(p);
    f.release(p);
    assert_eq!(order(&f.app), f.tids);
}

#[test]
fn a_terminal_closed_or_opened_during_the_drag_does_not_derail_the_drop() {
    // The dragged one goes away.
    let (mut f, to) = started();
    f.app.close_terminal(f.tids[1]);
    f.release(to);
    assert_eq!(order(&f.app), [f.tids[0]]);
    // Another one joins: the card still lands before the one it was held over.
    let (mut f, to) = started();
    f.app.test_seed_fake_session_inactive();
    let joined = *order(&f.app).last().unwrap();
    f.release(to);
    assert_eq!(order(&f.app), [f.tids[1], f.tids[0], joined]);
}

#[test]
fn another_project_shown_during_the_drag_ends_it_without_a_move() {
    let (mut f, to) = started();
    let pid = f.app.state().active_project.unwrap();
    let other = f.app.test_state_mut().add_project("other".into());
    f.app.test_state_mut().active_project = Some(other);
    f.release(to);
    f.app.test_state_mut().active_project = Some(pid);
    assert_eq!(order(&f.app), f.tids);
}

#[test]
fn a_card_held_at_an_edge_scrolls_one_card_per_step() {
    let mut f = fx(8);
    f.app.test_state_mut().preview_scroll_offset = 0;
    f.frame();
    let row = *f.carousel().0;
    assert!(row.visible >= 1 && row.visible < 7, "{row:?}");
    let p = f.at(0, 0.3);
    f.press(p);
    f.drag_to((p.0 + 10.0, p.1));
    assert_eq!(deadline(&f), None, "not at an edge");

    let edge = (row.viewport.right() + 4.0, p.1);
    let before = Instant::now();
    f.drag_to(edge);
    let due = deadline(&f).expect("armed");
    assert!(due >= before + PREVIEW_SCROLL_STEP);
    f.app
        .step_preview_autoscroll(due - Duration::from_millis(100));
    assert_eq!(f.app.state().preview_scroll_offset, 0, "too early");
    f.app.step_preview_autoscroll(due);
    assert_eq!(f.app.state().preview_scroll_offset, 1);

    // On to the end, where it stops; the source is out of view by then.
    let mut now = due;
    for _ in 0..12 {
        f.frame();
        now += PREVIEW_SCROLL_STEP;
        f.app.step_preview_autoscroll(now);
    }
    assert_eq!(f.app.state().preview_scroll_offset, 8 - row.visible);
    assert_eq!(deadline(&f), None);
    f.frame();
    assert!(f.carousel().1.is_some(), "the floating card stays");
    f.release(edge);
    let mut want = f.tids.clone();
    let moved = want.remove(0);
    want.push(moved);
    assert_eq!(order(&f.app), want);

    // And back: the left edge, cancelled before it scrolls. A new router, so
    // the press is not the second of a double click.
    f.frame();
    f.router = InputRouter::with_scheme(ShortcutScheme::Windows);
    let p = f.at(f.carousel().0.leftmost, 0.3);
    f.press(p);
    f.drag_to((0.0, p.1));
    assert!(deadline(&f).is_some());
    f.app.cancel_preview_drag();
    assert_eq!(deadline(&f), None);
}

fn deadline(f: &Fx) -> Option<Instant> {
    f.app
        .frame_deadlines
        .deadline_of(DeadlineKind::PreviewAutoScroll)
}

#[test]
fn the_menu_moves_the_active_terminal_and_stops_at_the_ends() {
    let mut f = fx(3);
    let (left, right) = (
        MenuCommand::MoveTerminalLeft,
        MenuCommand::MoveTerminalRight,
    );
    assert!(!f.app.menu_item_enabled(left));
    f.app.dispatch_menu(left);
    assert_eq!(order(&f.app), f.tids);
    f.app.dispatch_menu(right);
    f.app.dispatch_menu(right);
    assert_eq!(order(&f.app), [f.tids[1], f.tids[2], f.tids[0]]);
    assert!(!f.app.menu_item_enabled(right));
    assert!(f.app.menu_item_enabled(left));
    assert_eq!(f.app.state().active_terminal, Some(f.active));
    f.app.push_modal(Modal::exit_app(0));
    assert!(!f.app.menu_item_enabled(left));
    assert!(!f.app.move_active_terminal(true));
    assert!(!f.app.move_terminal(f.tids[0], 0));
}

#[test]
fn a_remote_card_is_selected_by_the_press_and_never_moves() {
    let mut f = fx(2);
    let pid = f.app.state().active_project.unwrap();
    let remote = f.app.test_seed_remote_terminal(pid, 80, 24, b"$ ");
    assert!(!f.app.menu_item_enabled(MenuCommand::MoveTerminalLeft));
    f.app.set_active_terminal(f.active);
    f.app.test_state_mut().preview_scroll_offset = 2;
    f.frame();
    let (row, _) = f.carousel();
    assert_eq!((row.count, row.movable), (3, 2));
    let p = f.at(2, 0.3);
    f.press(p);
    assert!(!f.app.is_preview_dragging());
    assert_eq!(f.app.state().active_terminal, Some(remote));
}

#[test]
fn a_waiting_card_held_over_a_scrolled_row_keeps_its_bounce_and_its_image() {
    let mut f = fx(8);
    f.app.test_state_mut().preview_scroll_offset = 0;
    f.frame();
    let p = f.at(0, 0.3);
    f.press(p);
    f.drag_to((p.0 + 10.0, p.1));
    f.app.test_state_mut().preview_scroll_offset = 2;
    f.frame();
    assert!(
        f.app.preview_layers.contains_key(&f.tids[0]),
        "its live image"
    );

    let mut tree = f.app.test_build_widget_tree();
    let mut node = f.app.preview_drag_node().expect("a started drag");
    node.card.is_waiting = true;
    node.card.attention = Some(noriba_gallery::widgets::WaitKind::Question);
    node.card.appeal = true;
    tree.nodes
        .retain(|n| matches!(n, WidgetNode::PreviewCarousel { .. }));
    assert!(!crate::app::sidebar::tree_has_bounce(&tree));
    tree.set_preview_drag(Some(node));
    assert!(crate::app::sidebar::tree_has_bounce(&tree));
}
