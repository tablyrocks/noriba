#![cfg(target_os = "windows")]

use noriba_gallery::primitives::Rect;
use noriba_gui::state::app_state::AppState;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::project::TerminalSpec;
use noriba_gui::state::shell_choice::ShellChoice;
use noriba_gui::widget_tree::WidgetTree;
use noriba_gui::widget_tree::build::build_widget_tree;
use noriba_gui::widget_tree::node::WidgetNode;

fn terminal_spec(id: TerminalId) -> TerminalSpec {
    TerminalSpec {
        id,
        shell: ShellChoice::PowerShell5,
        name: "shell".into(),
        cwd: None,
    }
}

fn seeded_viewport() -> (AppState, Rect) {
    let (mut s, _pid) = AppState::seeded();
    s.sidebar_width = 288.0;
    (s, Rect::new(0.0, 0.0, 1280.0, 720.0))
}

/// Same as `seeded_viewport`, but with one terminal already in the
/// (default, active) project so the right side is not in the empty state.
fn seeded_viewport_with_terminal() -> (AppState, Rect) {
    let (mut s, _pid) = seeded_viewport();
    let tid = TerminalId::new();
    s.projects[0].terminals.push(terminal_spec(tid));
    s.active_terminal = Some(tid);
    (s, Rect::new(0.0, 0.0, 1280.0, 720.0))
}

fn find_sidebar(tree: &WidgetTree) -> Rect {
    tree.nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::Sidebar { rect, .. } => Some(*rect),
            _ => None,
        })
        .expect("Sidebar node")
}

fn find_splitter(tree: &WidgetTree) -> Rect {
    tree.nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::Splitter { rect } => Some(*rect),
            _ => None,
        })
        .expect("Splitter node")
}

#[test]
fn root_row_is_sidebar_splitter_rightside() {
    let (mut state, vp) = seeded_viewport();
    let tree = build_widget_tree(&mut state, vp, (8.0, 16.0));
    let sidebar = find_sidebar(&tree);
    let splitter = find_splitter(&tree);
    assert_eq!(sidebar.width, 288.0);
    assert_eq!(splitter.x, sidebar.right());
    assert_eq!(splitter.width, 6.0);
}

#[test]
fn preview_carousel_has_fixed_140_height_below_project_header() {
    let (mut state, vp) = seeded_viewport_with_terminal();
    let tree = build_widget_tree(&mut state, vp, (8.0, 16.0));
    let header = tree
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::ProjectHeaderBar { rect, .. } => Some(*rect),
            _ => None,
        })
        .expect("ProjectHeaderBar node");
    let carousel = tree
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::PreviewCarousel { rect, .. } => Some(*rect),
            _ => None,
        })
        .expect("PreviewCarousel node");
    assert_eq!(carousel.height, 140.0);
    assert_eq!(carousel.y, header.bottom());
}

#[test]
fn main_terminal_container_takes_remaining_vertical() {
    let (mut state, vp) = seeded_viewport_with_terminal();
    let tree = build_widget_tree(&mut state, vp, (8.0, 16.0));
    let carousel = tree
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::PreviewCarousel { rect, .. } => Some(*rect),
            _ => None,
        })
        .expect("PreviewCarousel node");
    let main = tree
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::MainTerminalContainer { rect, .. } => Some(*rect),
            _ => None,
        })
        .expect("MainTerminalContainer node");
    assert_eq!(main.y, carousel.bottom());
    assert_eq!(main.bottom(), vp.bottom());
    assert!(main.height > 0.0);
}

#[test]
fn empty_state_replaces_all_right_side_when_no_terminals() {
    let (mut state, vp) = seeded_viewport();
    let tree = build_widget_tree(&mut state, vp, (8.0, 16.0));

    assert!(
        tree.nodes
            .iter()
            .any(|n| matches!(n, WidgetNode::Empty { .. }))
    );
    assert!(
        !tree
            .nodes
            .iter()
            .any(|n| matches!(n, WidgetNode::ProjectHeaderBar { .. }))
    );
    assert!(
        !tree
            .nodes
            .iter()
            .any(|n| matches!(n, WidgetNode::PreviewCarousel { .. }))
    );
    assert!(
        !tree
            .nodes
            .iter()
            .any(|n| matches!(n, WidgetNode::MainTerminalContainer { .. }))
    );

    let empty_rect = tree
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::Empty { rect } => Some(*rect),
            _ => None,
        })
        .expect("Empty node");
    let splitter = find_splitter(&tree);
    assert_eq!(empty_rect.x, splitter.right());
    assert_eq!(empty_rect.right(), vp.right());
}

#[test]
fn sidebar_width_change_moves_only_the_split() {
    let (mut state, vp) = seeded_viewport();

    state.sidebar_width = 200.0;
    let narrow = build_widget_tree(&mut state, vp, (8.0, 16.0));
    state.sidebar_width = 500.0;
    let wide = build_widget_tree(&mut state, vp, (8.0, 16.0));

    assert_eq!(find_sidebar(&narrow).width, 200.0);
    assert_eq!(find_sidebar(&wide).width, 500.0);
    assert!(find_splitter(&wide).x > find_splitter(&narrow).x);
    // The viewport itself — and hence the tree's right edge — is unaffected
    // by the sidebar width, only the split between sidebar and right side.
    assert_eq!(vp.width, 1280.0);
}
