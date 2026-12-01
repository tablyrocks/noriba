//! v0.5.16 (#90): the wheel scrolls the rail and the panel.

use crate::app::{App, WheelOutcome};
use crate::widget_tree::WidgetNode;

fn px(app: &App, dip: f32) -> i32 {
    (dip * app.present_scale()) as i32
}

fn sidebar_x(app: &App) -> f32 {
    app.last_tree
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::Sidebar { rect, .. } => Some(rect.x),
            _ => None,
        })
        .expect("a sidebar node")
}

fn many_projects() -> App {
    let mut app = App::new_test_app().unwrap();
    for i in 0..25 {
        app.state_mut().add_project(format!("p{i}"));
    }
    app.test_layout_frame();
    app
}

#[test]
fn the_rail_scrolls_by_three_tiles_per_notch() {
    let mut app = many_projects();
    let (x, y) = (px(&app, sidebar_x(&app) + 24.0), px(&app, 100.0));
    assert_eq!(app.handle_wheel(-120, x, y, 0), WheelOutcome::LocalScrolled);
    assert_eq!(app.state().rail_scroll_y, App::RAIL_WHEEL_PX);
    assert_eq!(app.handle_wheel(120, x, y, 0), WheelOutcome::LocalScrolled);
    assert_eq!(app.state().rail_scroll_y, 0.0);
    assert_eq!(
        app.handle_wheel(120, x, y, 0),
        WheelOutcome::NoOp,
        "already at the top"
    );
}

#[test]
fn the_panel_scrolls_by_three_rows_per_notch_and_the_terminal_does_not() {
    let mut app = App::new_test_app().unwrap();
    let mut active = None;
    for _ in 0..15 {
        let (tid, fake) = app.test_seed_fake_session_inactive();
        let mut lines = Vec::new();
        for i in 0..60 {
            lines.extend_from_slice(format!("line {i}\r\n").as_bytes());
        }
        fake.lock().unwrap().push_incoming(&lines);
        active = Some(tid);
    }
    app.test_pump_all_sessions();
    app.test_layout_frame();
    let scrolled_before = app.sessions[&active.unwrap()].is_scrolled();
    let (x, y) = (px(&app, sidebar_x(&app) + 150.0), px(&app, 300.0));
    assert_eq!(app.handle_wheel(-120, x, y, 0), WheelOutcome::LocalScrolled);
    assert_eq!(app.state().panel_scroll_y, App::PANEL_WHEEL_PX);
    assert_eq!(app.state().rail_scroll_y, 0.0);
    assert_eq!(
        app.sessions[&active.unwrap()].is_scrolled(),
        scrolled_before
    );
}

#[test]
fn a_wheel_over_the_sidebar_scrolls_it_even_while_a_remote_terminal_is_active() {
    let mut app = many_projects();
    let pid = app.state().active_project.expect("a project");
    let remote = app.test_seed_remote_terminal(pid, 80, 24, b"hi");
    app.set_active_terminal(remote);
    assert!(app.active_is_remote());
    app.test_layout_frame();
    let (x, y) = (px(&app, sidebar_x(&app) + 24.0), px(&app, 100.0));
    assert_eq!(app.handle_wheel(-120, x, y, 0), WheelOutcome::LocalScrolled);
    assert!(app.state().rail_scroll_y > 0.0);
}

#[test]
fn a_wheel_outside_the_sidebar_still_scrolls_the_terminal() {
    let mut app = App::new_test_app().unwrap();
    let (tid, fake) = app.test_seed_fake_session();
    let mut lines = Vec::new();
    for i in 0..60 {
        lines.extend_from_slice(format!("line {i}\r\n").as_bytes());
    }
    fake.lock().unwrap().push_incoming(&lines);
    app.test_pump_all_sessions();
    app.test_layout_frame();
    let (x, y) = (px(&app, 1200.0), px(&app, 400.0));
    assert_eq!(app.handle_wheel(120, x, y, 0), WheelOutcome::LocalScrolled);
    assert!(app.sessions[&tid].is_scrolled());
    assert_eq!(app.state().rail_scroll_y, 0.0);
    assert_eq!(app.state().panel_scroll_y, 0.0);
}

#[test]
fn expanding_the_sidebar_reveals_the_active_row() {
    let mut app = App::new_test_app().unwrap();
    let mut last = None;
    for _ in 0..30 {
        last = Some(app.test_seed_fake_session_inactive().0);
    }
    app.state_mut().sidebar_collapsed = true;
    app.state_mut().set_active_terminal(last.unwrap());
    app.test_layout_frame(); // collapsed: reveal consumed for the rail only
    assert_eq!(app.state().panel_scroll_y, 0.0);
    app.toggle_sidebar();
    app.test_layout_frame();
    assert!(app.state().panel_scroll_y > 0.0);
}

fn seed_list_rows(count: usize, label_prefix: &str) -> Vec<noriba_viewer::list::ListRow> {
    (0..count)
        .map(|i| noriba_viewer::list::ListRow {
            label: format!("{label_prefix} {i}"),
            open: Some(noriba_viewer::list::ListOpen::Url {
                url: format!("https://example.com/{i}"),
            }),
            insert: format!("item-{i}"),
        })
        .collect()
}

fn list_pane_rect(app: &App) -> noriba_gallery::primitives::Rect {
    let node = app
        .last_sidebar_node()
        .expect("sidebar node after layout frame");
    crate::widget_tree::draw::gallery_sidebar_from_node(node, None, None)
        .expect("gallery sidebar")
        .list_rect()
        .expect("list pane rect")
}

#[test]
fn a_wheel_over_the_list_pane_scrolls_the_list_and_not_the_panel() {
    let mut app = App::new_test_app().unwrap();
    let (tid, _) = app.test_seed_fake_session();
    for _ in 0..30 {
        app.test_seed_fake_session_inactive();
    }
    app.state_mut()
        .lists
        .set(tid, Some("Files".into()), seed_list_rows(60, "row"));
    app.test_layout_frame();

    let pane = list_pane_rect(&app);
    let panel_before = app.state().panel_scroll_y;
    let scale = app.test_backend_dpi_scale();
    let outcome = app.handle_wheel(
        -120,
        ((pane.x + 12.0) * scale).round() as i32,
        ((pane.y + 40.0) * scale).round() as i32,
        0,
    );
    assert_eq!(outcome, WheelOutcome::LocalScrolled);
    assert_eq!(
        app.state().lists.get(tid).unwrap().scroll_y,
        App::LIST_WHEEL_PX
    );
    assert_eq!(app.state().panel_scroll_y, panel_before);
    assert_eq!(
        App::LIST_WHEEL_PX,
        3.0 * (noriba_gallery::widgets::SidebarListPane::row_height(1)
            + noriba_gallery::widgets::SidebarListPane::ROW_GAP_PX)
    );
}

#[test]
fn a_wheel_over_the_panel_above_the_pane_still_scrolls_the_panel() {
    let mut app = App::new_test_app().unwrap();
    let (tid, _) = app.test_seed_fake_session();
    for _ in 0..30 {
        app.test_seed_fake_session_inactive();
    }
    app.state_mut()
        .lists
        .set(tid, Some("Files".into()), seed_list_rows(60, "row"));
    app.test_layout_frame();

    let pane = list_pane_rect(&app);
    let (x, y) = (px(&app, pane.x + 12.0), px(&app, (pane.y - 24.0).max(16.0)));
    assert_eq!(app.handle_wheel(-120, x, y, 0), WheelOutcome::LocalScrolled);
    assert!(app.state().panel_scroll_y > 0.0);
    assert_eq!(app.state().lists.get(tid).unwrap().scroll_y, 0.0);
}

#[test]
fn a_wheel_up_at_the_top_of_the_list_is_a_noop() {
    let mut app = App::new_test_app().unwrap();
    let (tid, _) = app.test_seed_fake_session();
    app.state_mut()
        .lists
        .set(tid, Some("Files".into()), seed_list_rows(20, "row"));
    app.test_layout_frame();

    let pane = list_pane_rect(&app);
    let outcome = app.wheel_over_sidebar(1, pane.x + 12.0, pane.y + 40.0);
    assert_eq!(outcome, Some(WheelOutcome::NoOp));
    assert_eq!(app.state().lists.get(tid).unwrap().scroll_y, 0.0);
}

#[test]
fn the_next_frame_clamps_a_list_scrolled_past_its_end() {
    let mut app = App::new_test_app().unwrap();
    let (tid, _) = app.test_seed_fake_session();
    app.state_mut()
        .lists
        .set(tid, Some("Files".into()), seed_list_rows(20, "row"));
    app.test_layout_frame();

    let pane = list_pane_rect(&app);
    let placed_max = {
        let labels: Vec<String> = app
            .state()
            .lists
            .get(tid)
            .unwrap()
            .rows
            .iter()
            .map(|r| r.label.clone())
            .collect();
        noriba_gallery::widgets::SidebarListPane::unplaced("Files", labels)
            .placed(pane)
            .max_scroll()
    };
    assert!(placed_max > 0.0);
    for _ in 0..10 {
        app.wheel_over_sidebar(-1, pane.x + 12.0, pane.y + 40.0);
    }
    let unclamped = app.state().lists.get(tid).unwrap().scroll_y;
    assert_eq!(unclamped, 10.0 * App::LIST_WHEEL_PX);
    assert!(unclamped > placed_max);

    app.test_layout_frame();
    assert_eq!(app.state().lists.get(tid).unwrap().scroll_y, placed_max);
}

#[test]
fn repeated_wheel_down_on_long_three_line_labels_reaches_placed_max_scroll() {
    let mut app = App::new_test_app().unwrap();
    let (tid, _) = app.test_seed_fake_session();
    let long = "long-three-line-label-".repeat(8);
    app.state_mut()
        .lists
        .set(tid, Some("Files".into()), seed_list_rows(20, &long));
    app.test_layout_frame();

    let pane_rect = list_pane_rect(&app);
    let labels: Vec<String> = app
        .state()
        .lists
        .get(tid)
        .unwrap()
        .rows
        .iter()
        .map(|r| r.label.clone())
        .collect();
    let placed =
        noriba_gallery::widgets::SidebarListPane::unplaced("Files", labels).placed(pane_rect);
    assert_eq!(
        placed.row_rects().next().unwrap().1.height,
        noriba_gallery::widgets::SidebarListPane::row_height(3)
    );
    let placed_max = placed.max_scroll();
    assert!(
        placed_max
            > 20.0
                * (noriba_gallery::widgets::SidebarListPane::row_height(1)
                    + noriba_gallery::widgets::SidebarListPane::ROW_GAP_PX)
    );

    for _ in 0..50 {
        app.wheel_over_sidebar(-1, pane_rect.x + 12.0, pane_rect.y + 40.0);
    }
    app.test_layout_frame();
    assert_eq!(app.state().lists.get(tid).unwrap().scroll_y, placed_max);
}
