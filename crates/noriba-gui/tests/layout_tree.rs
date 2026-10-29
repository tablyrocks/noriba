#![cfg(target_os = "windows")]

use noriba_gallery::primitives::Rect;
use noriba_gui::state::app_state::AppState;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::project::{TerminalSpec, TerminalStatus};
use noriba_gui::state::shell_choice::ShellChoice;
use noriba_gui::widget_tree::WidgetTree;
use noriba_gui::widget_tree::build::build_widget_tree;
use noriba_gui::widget_tree::node::{RailTileRow, WidgetNode};

fn terminal_spec(id: TerminalId) -> TerminalSpec {
    TerminalSpec {
        id,
        shell: ShellChoice::PowerShell5,
        name: "shell".into(),
        cwd: None,
        status: TerminalStatus::Alive,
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

/// Two terminals, so the preview carousel shows (#139: one row never shows it).
fn seeded_viewport_with_two_terminals() -> (AppState, Rect) {
    let (mut s, vp) = seeded_viewport_with_terminal();
    s.projects[0]
        .terminals
        .push(terminal_spec(TerminalId::new()));
    (s, vp)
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
    let (mut state, vp) = seeded_viewport_with_two_terminals();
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
    let (mut state, vp) = seeded_viewport_with_two_terminals();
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
fn empty_state_keeps_project_header_and_covers_below_it() {
    // Regression for the "empty state strands the user" bug (2026-09-15):
    // closing the last terminal used to replace the WHOLE right-side
    // column with a single Empty node, hiding the ProjectHeaderBar and
    // with it the + PS5 / + PS7 / + WSL shell-launch pill buttons —
    // leaving no UI to add a new terminal back. The header must survive
    // empty state so the launch buttons stay reachable; the Empty node
    // then covers only the region below the header.
    let (mut state, vp) = seeded_viewport();
    let tree = build_widget_tree(&mut state, vp, (8.0, 16.0));

    assert!(
        tree.nodes
            .iter()
            .any(|n| matches!(n, WidgetNode::Empty { .. }))
    );
    assert!(
        tree.nodes
            .iter()
            .any(|n| matches!(n, WidgetNode::ProjectHeaderBar { .. })),
        "ProjectHeaderBar must survive empty state so shell-launch buttons stay reachable"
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

    let header = tree
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::ProjectHeaderBar { rect, .. } => Some(*rect),
            _ => None,
        })
        .expect("ProjectHeaderBar node");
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
    // Empty starts right below the header, not at the top of the right side.
    assert_eq!(empty_rect.y, header.bottom());
    assert_eq!(empty_rect.bottom(), vp.bottom());
}

/// 2026-09-17 spec revision: per-row rename/delete icons were removed
/// from the sidebar's project list — both actions live on ProjectHeaderBar
/// only (v0.5.16: the list is the rail's tiles). This test is the
/// compile-time + runtime guard: if someone adds a new field to
/// `RailTileRow` (e.g. an `edit_button_rect` or `delete_button_rect`),
/// the exhaustive destructure below stops compiling until the revision is
/// reconsidered.
#[test]
fn sidebar_project_tile_has_no_action_icon_slots() {
    let (mut state, vp) = seeded_viewport();
    let pid = state.add_project("Regression Guard".into());
    state.set_active_project(pid);
    let tree = build_widget_tree(&mut state, vp, (8.0, 16.0));

    let tiles = tree
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::Sidebar { tiles, .. } => Some(tiles),
            _ => None,
        })
        .expect("Sidebar node");

    for tile in tiles {
        // Adding a new field to RailTileRow forces this line to fail
        // compilation with `pattern does not cover all fields`.
        let RailTileRow {
            pid: _,
            rect: _,
            name: _,
            active: _,
            waiting: _,
            running: _,
            process: _,
            done: _,
            errors: _,
            appeal: _,
        } = tile;
    }

    assert!(
        tiles
            .iter()
            .any(|t| t.name == "Regression Guard" && t.pid == pid && t.active),
        "expected the newly added non-default project's tile to appear, active"
    );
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

#[test]
fn unread_bell_propagates_to_terminal_row_and_preview_card() {
    let (mut state, vp) = seeded_viewport();
    let tid_a = TerminalId::new();
    let tid_b = TerminalId::new();
    state.projects[0].terminals.push(terminal_spec(tid_a));
    state.projects[0].terminals.push(terminal_spec(tid_b));
    state.active_terminal = Some(tid_a);

    // Bell active only on tid_b (inactive terminal)
    state.unread_bells.insert(tid_b);

    let tree = build_widget_tree(&mut state, vp, (8.0, 16.0));

    // Check sidebar TerminalRow
    let sidebar_terminals: Vec<_> = tree
        .nodes
        .iter()
        .filter_map(|n| match n {
            WidgetNode::Sidebar { current, .. } => Some(current.iter().collect::<Vec<_>>()),
            _ => None,
        })
        .flatten()
        .collect();

    let term_a = sidebar_terminals.iter().find(|t| t.tid == tid_a).unwrap();
    let term_b = sidebar_terminals.iter().find(|t| t.tid == tid_b).unwrap();
    assert!(!term_a.has_unread_bell);
    assert!(term_b.has_unread_bell);

    // Check PreviewCarousel PreviewCardLayout
    let carousel_cards = tree
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::PreviewCarousel { cards, .. } => Some(cards),
            _ => None,
        })
        .expect("PreviewCarousel node");

    let card_a = carousel_cards.iter().find(|c| c.tid == tid_a).unwrap();
    let card_b = carousel_cards.iter().find(|c| c.tid == tid_b).unwrap();
    assert!(!card_a.has_unread_bell);
    assert!(card_b.has_unread_bell);
}
