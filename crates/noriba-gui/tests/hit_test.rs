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
