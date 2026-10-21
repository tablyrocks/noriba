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
