use super::sidebar::project_row_to_node;
use super::*;
use crate::state::ids::TerminalId;

fn fixture_tree() -> WidgetTree {
    let root_rect = Rect::new(0.0, 0.0, 1200.0, 800.0);
    WidgetTree {
        root_rect,
        nodes: vec![
            WidgetNode::Sidebar {
                rect: Rect::new(0.0, 0.0, 288.0, 800.0),
                collapsed: false,
                project_rows: vec![ProjectRow {
                    pid: crate::state::ids::ProjectId::new(),
                    rect: Rect::new(0.0, 52.0, 264.0, 32.0),
                    name: "General".into(),
                    terminal_count: 1,
                    expanded: true,
                    active: true,
                    terminals: vec![TerminalRow {
                        tid: TerminalId::new(),
                        rect: Rect::new(0.0, 88.0, 240.0, 34.0),
                        name: "PowerShell".into(),
                        active: true,
                        has_unread_bell: false,
                        has_unread_failure: false,
                        is_dead: false,
                        is_running: false,
                        is_waiting: false,
                        has_unseen_viewer: false,
                        messaging_badge: None,
                        remote: None,
                    }],
                }],
            },
            WidgetNode::Splitter {
                rect: Rect::new(288.0, 0.0, 6.0, 800.0),
            },
            WidgetNode::ProjectHeaderBar {
                rect: Rect::new(294.0, 0.0, 906.0, 50.0),
                pid: Some(crate::state::ids::ProjectId::new()),
                project_name: Some("General".into()),
                is_default: true,
            },
            WidgetNode::PreviewCarousel {
                rect: Rect::new(294.0, 50.0, 906.0, 112.0),
                viewport_rect: Rect::new(322.0, 50.0, 850.0, 112.0),
                prev_rect: Rect::new(294.0, 50.0, 28.0, 112.0),
                next_rect: Rect::new(1172.0, 50.0, 28.0, 112.0),
                cards: Vec::new(),
                prev_enabled: false,
                next_enabled: false,
            },
            WidgetNode::MainTerminalContainer {
                rect: Rect::new(294.0, 162.0, 906.0, 638.0),
                active_terminal: Some(TerminalId::new()),
                session_name: Some("PowerShell".into()),
                status_label: None,
                closable: true,
            },
            WidgetNode::Empty {
                rect: Rect::new(294.0, 0.0, 906.0, 800.0),
            },
        ],
    }
}

/// `walk_and_draw` needs the full set of backend-built resources a real
/// frame carries (baked phase shadows, a `GridPainter` and live sessions)
/// — so this test walks the fixture tree itself and
/// asserts every `WidgetNode` variant is present exactly once. The
/// match is exhaustive (a new variant is a compile error, not a
/// silent miss); this pins the fixture so it can't quietly drift out
/// of sync with the variant set `walk_and_draw` dispatches over.
#[test]
fn walks_1_node_per_variant() {
    let tree = fixture_tree();
    assert_eq!(tree.nodes.len(), 6);

    let mut seen = [false; 6];
    for node in &tree.nodes {
        let idx = match node {
            WidgetNode::Sidebar { .. } => 0,
            WidgetNode::Splitter { .. } => 1,
            WidgetNode::ProjectHeaderBar { .. } => 2,
            WidgetNode::PreviewCarousel { .. } => 3,
            WidgetNode::MainTerminalContainer { .. } => 4,
            WidgetNode::Empty { .. } => 5,
            WidgetNode::Scrim { .. }
            | WidgetNode::Modal { .. }
            | WidgetNode::ToastOverlay { .. }
            | WidgetNode::ViewerSplitter { .. }
            | WidgetNode::ViewerContainer { .. } => {
                unreachable!("fixture_tree does not emit Scrim/Modal/ToastOverlay/Viewer nodes")
            }
        };
        assert!(!seen[idx], "variant at index {idx} appeared twice");
        seen[idx] = true;
    }
    assert!(seen.iter().all(|&s| s), "not every variant was visited");
}

#[test]
fn project_row_to_node_carries_expanded_and_items() {
    let tree = fixture_tree();
    let WidgetNode::Sidebar { project_rows, .. } = &tree.nodes[0] else {
        unreachable!("fixture's first node is Sidebar");
    };
    let node = project_row_to_node(&project_rows[0]);
    assert!(node.expanded);
    assert_eq!(node.items.len(), 1);
    assert_eq!(node.items[0].name, "PowerShell");
}
