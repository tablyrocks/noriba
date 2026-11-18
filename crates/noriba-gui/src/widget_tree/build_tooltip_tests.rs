//! `build::tooltip_tests`: the #238 tooltip node (delay, last position,
//! full text, WebView card avoidance).

use std::path::PathBuf;
use std::time::Duration;

use super::*;
use crate::state::tooltip::TooltipTarget;
use crate::widget_id::WidgetId;
use noriba_gallery::widgets::TooltipSide;

const VIEWPORT: Rect = Rect::new(0.0, 0.0, 1280.0, 720.0);

fn build(state: &mut AppState, now: Instant) -> WidgetTree {
    let home = PathBuf::from("/home/y");
    build_widget_tree_at(state, VIEWPORT, (8.0, 16.0), now, Some(&home))
}

fn target(id: WidgetId, text: &str) -> TooltipTarget {
    TooltipTarget {
        id,
        anchor: Rect::new(4.0, 100.0, 32.0, 32.0),
        side: TooltipSide::Right,
        text: text.to_string(),
    }
}

fn tooltip_nodes(tree: &WidgetTree) -> Vec<&WidgetNode> {
    tree.nodes
        .iter()
        .filter(|n| matches!(n, WidgetNode::Tooltip { .. }))
        .collect()
}

#[test]
fn no_tooltip_node_without_a_target() {
    let (mut state, _) = AppState::seeded();
    let tree = build(&mut state, Instant::now());
    assert!(tooltip_nodes(&tree).is_empty());
}

#[test]
fn the_tooltip_node_appears_after_the_delay_and_is_the_last_node() {
    let (mut state, _) = AppState::seeded();
    let t0 = Instant::now();
    state
        .tooltip
        .hover(Some(target(WidgetId::NewProjectButton, "New project")), t0);
    let early = build(&mut state, t0 + Duration::from_millis(499));
    assert!(tooltip_nodes(&early).is_empty());
    let tree = build(&mut state, t0 + Duration::from_millis(500));
    assert_eq!(tooltip_nodes(&tree).len(), 1);
    assert!(matches!(
        tree.nodes.last(),
        Some(WidgetNode::Tooltip { .. })
    ));
}

#[test]
fn the_tooltip_node_carries_the_full_project_name() {
    let (mut state, _) = AppState::seeded();
    let t0 = Instant::now();
    let name = "a very long project name that the rail tile could never show in full";
    let pid = state.projects[0].id;
    state
        .tooltip
        .hover(Some(target(WidgetId::SidebarProject(pid), name)), t0);
    let tree = build(&mut state, t0 + Duration::from_millis(500));
    let Some(WidgetNode::Tooltip { target, .. }) = tree.nodes.last() else {
        panic!("the last node is not a Tooltip");
    };
    assert_eq!(target.text, name);
}

/// A state whose active terminal exists, with a tooltip hovered at `t0`.
fn state_with_active_terminal(t0: Instant) -> (AppState, TerminalId) {
    let (mut state, _) = AppState::seeded();
    let tid = TerminalId::new();
    state.projects[0]
        .terminals
        .push(crate::state::project::TerminalSpec {
            home: None,
            id: tid,
            shell: crate::state::shell_choice::ShellChoice::platform_default(),
            name: "t".into(),
            cwd: None,
            status: TerminalStatus::Alive,
            messaging: None,
        });
    state.active_project = Some(state.projects[0].id);
    state.active_terminal = Some(tid);
    state
        .tooltip
        .hover(Some(target(WidgetId::NewProjectButton, "New project")), t0);
    (state, tid)
}

#[test]
fn the_tooltip_avoids_a_shown_viewer_card() {
    let t0 = Instant::now();
    let (mut state, tid) = state_with_active_terminal(t0);
    state.open_file(tid, PathBuf::from("README.md"), true);
    let tree = build(&mut state, t0 + Duration::from_millis(500));
    let card = tree
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::ViewerContainer { rect, .. } => Some(*rect),
            _ => None,
        })
        .expect("a viewer card is in the tree");
    let Some(WidgetNode::Tooltip { avoid, .. }) = tree.nodes.last() else {
        panic!("the last node is not a Tooltip");
    };
    assert!(avoid.contains(&card));
}

#[test]
fn the_tooltip_avoids_a_shown_browser_card() {
    let t0 = Instant::now();
    let (mut state, tid) = state_with_active_terminal(t0);
    let url = noriba_viewer::web::WebUrl::parse("https://a.example/").unwrap();
    state.open_web(tid, url);
    let tree = build(&mut state, t0 + Duration::from_millis(500));
    let card = tree
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::BrowserContainer { rect, .. } => Some(*rect),
            _ => None,
        })
        .expect("a browser card is in the tree");
    let Some(WidgetNode::Tooltip { avoid, .. }) = tree.nodes.last() else {
        panic!("the last node is not a Tooltip");
    };
    assert!(avoid.contains(&card));
}
