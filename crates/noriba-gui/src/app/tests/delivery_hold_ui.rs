//! #438: where a held delivery shows (header, sidebar row, preview card,
//! tooltip) and what the header's `Deliver` button does.

use std::time::{Duration, Instant};

use noriba_gallery::widgets::{BadgeKind, TooltipSide, held_tooltip, parked_tooltip};
use noriba_viewer::protocol::IpcRequest;

use super::delivery_hold::{ENTER_WAIT, G};
use crate::app::DeadlineKind;
use crate::app::input::router::{CursorShape, InputHost, InputRouter};
use crate::dispatch::WidgetAction;
use crate::shortcut::ShortcutScheme;
use crate::state::ids::TerminalId;
use crate::widget_id::WidgetId;
use crate::widget_tree::WidgetNode;
use crate::window::MouseButton;

#[derive(Default)]
struct Rec;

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
}

/// A terminal with one message held behind a typed `a`.
fn held() -> G {
    let mut g = G::new();
    g.type_a();
    g.deliver("hello");
    assert_eq!(g.held(), 1);
    g
}

/// What the header of a freshly built tree shows.
fn header(g: &mut G) -> Option<usize> {
    let tree = g.app.test_build_widget_tree();
    tree.nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::MainTerminalContainer { held, .. } => Some(*held),
            _ => None,
        })
        .expect("a header")
}

/// The messaging marks of `tid`'s sidebar row and preview card (`None` without a card).
fn marks(g: &mut G, tid: TerminalId) -> (Option<BadgeKind>, Option<Option<BadgeKind>>) {
    let tree = g.app.test_build_widget_tree();
    let mut row = None;
    let mut card = None;
    for node in &tree.nodes {
        match node {
            WidgetNode::Sidebar {
                current, elsewhere, ..
            } => {
                row = current
                    .iter()
                    .chain(elsewhere)
                    .find(|r| r.tid == tid)
                    .map(|r| r.messaging_badge);
            }
            WidgetNode::PreviewCarousel { cards, .. } => {
                card = cards
                    .iter()
                    .find(|c| c.tid == tid)
                    .map(|c| c.messaging_badge);
            }
            _ => {}
        }
    }
    (row.expect("a row"), card)
}

fn frame(g: &mut G) -> InputRouter {
    let mut router = InputRouter::with_scheme(ShortcutScheme::Windows);
    router.render_frame(&mut g.app, &mut Rec);
    router
}

fn centre(g: &G, id: &WidgetId) -> (i32, i32) {
    let (l, t, r, b) = g
        .app
        .test_widget_rect_px(id)
        .unwrap_or_else(|| panic!("{id:?} is laid out"));
    ((l + r) / 2, (t + b) / 2)
}

fn click(g: &mut G, router: &mut InputRouter, id: &WidgetId) {
    let (x, y) = centre(g, id);
    router.on_mouse_down(&mut g.app, &mut Rec, MouseButton::Left, x, y, 0);
    router.on_mouse_up(&mut g.app, &mut Rec, MouseButton::Left, x, y);
}

/// The tooltip `id` shows a second after it was hovered.
fn tooltip(g: &mut G, router: &mut InputRouter, id: &WidgetId) -> Option<(String, TooltipSide)> {
    let (x, y) = centre(g, id);
    router.on_mouse_move(&mut g.app, &mut Rec, x, y, 0, 0);
    let later = Instant::now() + Duration::from_secs(1);
    g.app
        .test_state_mut()
        .tooltip
        .visible_at(later)
        .map(|t| (t.text.clone(), t.side))
}

fn leave(g: &mut G) {
    let resp = g.app.handle_ipc_request(IpcRequest::MsgLeave {
        terminal: g.tid.into_uuid().to_string(),
    });
    assert!(resp.ok, "{resp:?}");
}

#[test]
fn a_held_message_shows_the_indicator_in_the_header() {
    let mut g = held();
    assert_eq!(header(&mut g), Some(1));
    frame(&mut g);
    let tid = g.tid;
    assert!(
        g.app
            .test_widget_rect_px(&WidgetId::HeaderDeliverButton(tid))
            .is_some()
    );
    assert!(
        g.app
            .test_widget_rect_px(&WidgetId::HeaderHeldIcon(tid))
            .is_some()
    );
}

#[test]
fn the_sidebar_row_and_the_preview_card_show_the_held_mark() {
    let mut g = G::new();
    // A second terminal, so the carousel has cards; the first stays active.
    g.app.test_seed_fake_session_inactive();
    g.type_a();
    g.deliver("hello");
    let tid = g.tid;
    let held = Some(BadgeKind::MsgHeld);
    assert_eq!(marks(&mut g, tid), (held, Some(held)));
    g.enter();
    g.osc("working");
    g.step();
    let auto = Some(BadgeKind::MsgAutoEnter);
    assert_eq!(marks(&mut g, tid), (auto, Some(auto)));
}

#[test]
fn clicking_deliver_writes_the_held_message() {
    let mut g = held();
    let mut router = frame(&mut g);
    let button = WidgetId::HeaderDeliverButton(g.tid);
    click(&mut g, &mut router, &button);
    assert_eq!(g.written(), "ahello");
    assert_eq!(header(&mut g), None);
}

#[test]
fn a_stale_deliver_click_is_a_no_op() {
    let mut g = held();
    g.enter();
    g.osc("working");
    g.step();
    g.app.sync_deliveries(Instant::now() + ENTER_WAIT);
    let before = g.written();
    let tid = g.tid;
    g.app.dispatch(WidgetAction::DeliverHeld(tid));
    g.app.dispatch(WidgetAction::DeliverHeld(TerminalId::new()));
    assert_eq!(g.written(), before);
}

#[test]
fn a_press_on_the_held_icon_does_nothing() {
    let mut g = held();
    // A program that tracks the mouse must not see the press either (#13).
    g.feed(b"\x1b[?1000h\x1b[?1006h");
    let mut router = frame(&mut g);
    let icon = WidgetId::HeaderHeldIcon(g.tid);
    click(&mut g, &mut router, &icon);
    assert_eq!(g.written(), "a");
    assert_eq!(g.held(), 1);
}

#[test]
fn the_held_indicator_goes_when_the_queue_is_dropped() {
    let mut g = held();
    leave(&mut g);
    g.step();
    assert_eq!(header(&mut g), None);
    let tid = g.tid;
    assert_eq!(marks(&mut g, tid).0, None);
}

#[test]
fn the_indicator_goes_at_the_timeout() {
    let mut g = held();
    let at = g
        .app
        .frame_deadlines
        .deadline_of(DeadlineKind::Delivery)
        .expect("armed");
    g.app.sync_deliveries(at);
    assert_eq!(header(&mut g), None);
}

#[test]
fn a_background_terminal_shows_only_the_mark() {
    let mut g = held();
    let (other, _fake) = g.app.test_seed_fake_session();
    assert_eq!(g.app.state().active_terminal, Some(other));
    assert_eq!(header(&mut g), None);
    let tid = g.tid;
    assert_eq!(marks(&mut g, tid).0, Some(BadgeKind::MsgHeld));
}

#[test]
fn the_tooltip_names_only_the_count() {
    let mut g = held();
    let mut router = frame(&mut g);
    let want = Some((held_tooltip(1), TooltipSide::Below));
    for id in [
        WidgetId::HeaderDeliverButton(g.tid),
        WidgetId::HeaderHeldIcon(g.tid),
    ] {
        assert_eq!(tooltip(&mut g, &mut router, &id), want, "{id:?}");
    }
}

#[test]
fn the_tooltip_says_so_while_parked() {
    let mut g = held();
    let mut router = frame(&mut g);
    let ids = [
        WidgetId::HeaderDeliverButton(g.tid),
        WidgetId::HeaderHeldIcon(g.tid),
    ];
    let waiting = Some((held_tooltip(1), TooltipSide::Below));
    assert_eq!(tooltip(&mut g, &mut router, &ids[0]), waiting);
    g.osc("clear");
    g.step();
    for id in &ids {
        // A tooltip already up keeps its text: the pointer leaves and comes back.
        router.on_mouse_move(&mut g.app, &mut Rec, 0, 0, 0, 0);
        let mut router = frame(&mut g);
        let parked = Some((parked_tooltip(1), TooltipSide::Below));
        assert_eq!(tooltip(&mut g, &mut router, id), parked, "{id:?}");
    }
    router.on_mouse_move(&mut g.app, &mut Rec, 0, 0, 0, 0);
    let mut router = frame(&mut g);
    leave(&mut g);
    g.step();
    assert_eq!(tooltip(&mut g, &mut router, &ids[0]), None);
}

#[test]
fn the_tooltip_follows_the_count() {
    let mut g = held();
    g.deliver("again");
    let mut router = frame(&mut g);
    let id = WidgetId::HeaderHeldIcon(g.tid);
    assert_eq!(
        tooltip(&mut g, &mut router, &id),
        Some((held_tooltip(2), TooltipSide::Below))
    );
}

/// A delivery that is held writes nothing, so the count alone must ask for the frame.
#[cfg(target_os = "windows")]
#[test]
fn a_change_of_the_held_count_asks_for_a_frame() {
    let mut g = G::new();
    g.type_a();
    let before = g.app.window().test_invalidation_counts().0;
    g.deliver("hello");
    let after = g.app.window().test_invalidation_counts().0;
    assert!(after > before);
    g.step();
    assert_eq!(g.app.window().test_invalidation_counts().0, after);
}

#[test]
fn no_tooltip_once_nothing_is_held() {
    let mut g = held();
    let mut router = frame(&mut g);
    // The hold ends without a new frame, so the hit rects are stale.
    g.enter();
    g.osc("working");
    g.step();
    assert_eq!(g.held(), 0);
    for id in [
        WidgetId::HeaderDeliverButton(g.tid),
        WidgetId::HeaderHeldIcon(g.tid),
    ] {
        assert_eq!(tooltip(&mut g, &mut router, &id), None, "{id:?}");
    }
}

#[test]
fn a_hold_that_begins_or_ends_without_a_write_asks_for_a_full_frame() {
    let mut g = G::new();
    g.type_a();
    g.app.frame_policy.frame_presented(false, false);
    assert!(!g.app.test_frame_policy_must_be_full());
    g.deliver("hello");
    assert!(g.app.test_frame_policy_must_be_full(), "the hold began");
    g.app.frame_policy.frame_presented(false, false);
    leave(&mut g);
    g.step();
    assert!(g.app.test_frame_policy_must_be_full(), "the hold ended");
    assert_eq!(g.written(), "a");
}

#[test]
fn the_previews_button_moves_left_of_the_hourglass() {
    let mut g = G::new();
    // Two terminals, so the previews button exists; the first stays active.
    g.app.test_seed_fake_session_inactive();
    g.type_a();
    g.deliver("hello");
    frame(&mut g);
    let rect = |id: &WidgetId| g.app.test_widget_rect_px(id).expect("laid out");
    let previews = rect(&WidgetId::MainTerminalPreviews);
    let icon = rect(&WidgetId::HeaderHeldIcon(g.tid));
    assert!(previews.2 <= icon.0, "{previews:?} {icon:?}");
}

#[test]
fn the_indicator_stays_while_parked() {
    let mut g = held();
    g.osc("clear");
    g.step();
    assert_eq!(header(&mut g), Some(1));
    let tid = g.tid;
    assert_eq!(marks(&mut g, tid).0, Some(BadgeKind::MsgHeld));
}
