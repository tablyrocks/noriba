#![cfg(target_os = "windows")]

use noriba_gallery::primitives::Rect;
use noriba_gui::hit_test::HitTestMap;
use noriba_gui::widget_id::WidgetId;

#[test]
fn later_pushed_widget_wins_on_overlap() {
    let mut m = HitTestMap::new();
    m.push(Rect::new(0.0, 0.0, 100.0, 100.0), 0.0, WidgetId::Sidebar);
    m.push(
        Rect::new(50.0, 50.0, 100.0, 100.0),
        0.0,
        WidgetId::MainTerminal,
    );
    assert_eq!(m.query(75.0, 75.0), Some(WidgetId::MainTerminal));
}

#[test]
fn misses_return_none() {
    let mut m = HitTestMap::new();
    m.push(Rect::new(0.0, 0.0, 100.0, 100.0), 0.0, WidgetId::Sidebar);
    assert_eq!(m.query(500.0, 500.0), None);
}

#[test]
fn rounded_corner_rejects_corner_click_when_radius_full() {
    // 40x40 pill button, radius 20 (Radius::Full). The extreme corner of
    // the bounding box sits well outside the inscribed circle.
    let mut m = HitTestMap::new();
    m.push(
        Rect::new(0.0, 0.0, 40.0, 40.0),
        20.0,
        WidgetId::MainTerminalClose,
    );
    assert_eq!(m.query(1.0, 1.0), None);
}

#[test]
fn rounded_corner_accepts_click_inside_the_pill_body() {
    let mut m = HitTestMap::new();
    m.push(
        Rect::new(0.0, 0.0, 40.0, 40.0),
        20.0,
        WidgetId::MainTerminalClose,
    );
    assert_eq!(m.query(20.0, 20.0), Some(WidgetId::MainTerminalClose));
}

#[test]
fn modal_frame_absorbs_inside_click_over_scrim() {
    // v0.4.1 UX fix: scrim (whole viewport) is pushed first, then modal
    // frame on top, then buttons on top of that. A click inside the modal
    // panel but outside every button must resolve to the frame's own
    // no-op id, not to the scrim (which would close the modal).
    let mut m = HitTestMap::new();
    m.push(
        Rect::new(0.0, 0.0, 1280.0, 800.0),
        0.0,
        WidgetId::ModalScrim,
    );
    m.push(
        Rect::new(370.0, 150.0, 540.0, 500.0),
        12.0,
        WidgetId::ModalFrame,
    );
    m.push(
        Rect::new(800.0, 610.0, 96.0, 32.0),
        16.0,
        WidgetId::ModalPrimaryButton,
    );

    // Click inside the frame but outside the button → frame wins.
    assert_eq!(m.query(500.0, 300.0), Some(WidgetId::ModalFrame));
    // Click on the primary button → button still wins over frame.
    assert_eq!(m.query(848.0, 626.0), Some(WidgetId::ModalPrimaryButton));
    // Click outside the frame entirely → falls through to scrim.
    assert_eq!(m.query(100.0, 100.0), Some(WidgetId::ModalScrim));
}

#[test]
fn toast_overlay_hit_test_routes_buttons_and_card() {
    use noriba_gui::state::app_state::{AppState, ToastItem};
    use noriba_gui::state::ids::TerminalId;
    use noriba_gui::widget_tree::WidgetNode;
    use noriba_gui::widget_tree::build_widget_tree;

    let mut state = AppState::empty();
    let tid = TerminalId::new();
    state.toasts.push(ToastItem::SessionCrash {
        terminal_id: tid,
        terminal_name: "test-term".into(),
        exit_code: Some(1),
        signal: None,
    });
    let viewport = Rect::new(0.0, 0.0, 1280.0, 720.0);
    let tree = build_widget_tree(&mut state, viewport, (8.0, 16.0));
    let mut hits = HitTestMap::new();
    // Verify toast overlay node exists
    assert!(
        tree.nodes
            .iter()
            .any(|n| matches!(n, WidgetNode::ToastOverlay { .. }))
    );

    let card_rect = noriba_gallery::toast_card_rect((1280.0, 720.0), 0);
    let toast_widget = noriba_gallery::widgets::ToastNotification::new_crash(
        card_rect,
        "test-term",
        Some(1),
        None,
    );
    let kind = noriba_gui::widget_id::ToastKind::Crash;
    hits.push(card_rect, 0.0, WidgetId::ToastCard(tid, kind));
    hits.push(
        toast_widget.reconnect_button_rect(),
        0.0,
        WidgetId::ToastAction(tid, kind, noriba_gui::widget_id::ToastActionKind::Reconnect),
    );
    hits.push(
        toast_widget.delete_button_rect(),
        0.0,
        WidgetId::ToastAction(tid, kind, noriba_gui::widget_id::ToastActionKind::Delete),
    );
    hits.push(
        toast_widget.dismiss_button_rect(),
        0.0,
        WidgetId::ToastAction(tid, kind, noriba_gui::widget_id::ToastActionKind::Dismiss),
    );

    let recon_btn = toast_widget.reconnect_button_rect();
    assert_eq!(
        hits.query(
            recon_btn.x + recon_btn.width / 2.0,
            recon_btn.y + recon_btn.height / 2.0
        ),
        Some(WidgetId::ToastAction(
            tid,
            kind,
            noriba_gui::widget_id::ToastActionKind::Reconnect
        ))
    );
    let del_btn = toast_widget.delete_button_rect();
    assert_eq!(
        hits.query(
            del_btn.x + del_btn.width / 2.0,
            del_btn.y + del_btn.height / 2.0
        ),
        Some(WidgetId::ToastAction(
            tid,
            kind,
            noriba_gui::widget_id::ToastActionKind::Delete
        ))
    );
    let dis_btn = toast_widget.dismiss_button_rect();
    assert_eq!(
        hits.query(
            dis_btn.x + dis_btn.width / 2.0,
            dis_btn.y + dis_btn.height / 2.0
        ),
        Some(WidgetId::ToastAction(
            tid,
            kind,
            noriba_gui::widget_id::ToastActionKind::Dismiss
        ))
    );
    assert_eq!(
        hits.query(card_rect.x + 10.0, card_rect.y + 10.0),
        Some(WidgetId::ToastCard(tid, kind))
    );
}
