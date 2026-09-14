//! Shapes `widget_tree::node::WidgetNode`s from `AppState`, backed by a
//! `layout::LayoutEngine` taffy pass (spec §4.1).

use noriba_gallery::primitives::Rect;
use noriba_gallery::widgets::{
    PreviewCarousel as GalleryPreviewCarousel, ProjectNode as GalleryProjectNode,
    Sidebar as GallerySidebar, TerminalListItem as GalleryTerminalListItem,
};

use crate::layout::{LayoutEngine, LayoutSlot};
use crate::state::app_state::AppState;
use crate::state::project::Project;
use crate::widget_tree::WidgetTree;
use crate::widget_tree::node::{PreviewCardLayout, ProjectRow, TerminalRow, WidgetNode};

/// Runs a taffy pass over `state` for `viewport` and shapes the resulting
/// rects into a flat, draw-ordered `WidgetTree`.
///
/// `cell_metrics` (terminal cell width/height in DIPs) is accepted now so
/// later tasks (preview-card scaling, terminal grid sizing) don't need to
/// change this signature — Task 3 doesn't consume it yet.
pub fn build_widget_tree(
    state: &AppState,
    viewport: Rect,
    _cell_metrics: (f32, f32),
) -> WidgetTree {
    let mut engine = LayoutEngine::new();
    let slots = engine.compute(state, viewport);

    let sidebar_rect = slots[&LayoutSlot::Sidebar];
    let splitter_rect = slots[&LayoutSlot::Splitter];
    let right_side_rect = slots[&LayoutSlot::RightSide];

    let mut nodes = vec![
        WidgetNode::Sidebar {
            rect: sidebar_rect,
            project_rows: build_project_rows(state, sidebar_rect),
        },
        WidgetNode::Splitter {
            rect: splitter_rect,
        },
    ];

    let active_project = active_project(state);
    let is_empty = active_project
        .map(|p| p.terminals.is_empty())
        .unwrap_or(true);

    if is_empty {
        nodes.push(WidgetNode::Empty {
            rect: right_side_rect,
        });
    } else {
        let main_terminal_container_rect = slots[&LayoutSlot::MainTerminalContainer];

        nodes.push(WidgetNode::ProjectHeaderBar {
            rect: slots[&LayoutSlot::ProjectHeaderBar],
            pid: active_project.map(|p| p.id),
            project_name: active_project.map(|p| p.name.clone()),
            is_default: active_project.map(|p| p.is_default).unwrap_or(false),
        });
        nodes.push(build_preview_carousel(
            slots[&LayoutSlot::PreviewCarousel],
            main_terminal_container_rect,
        ));
        nodes.push(WidgetNode::MainTerminalContainer {
            rect: main_terminal_container_rect,
            active_terminal: state.active_terminal,
            session_name: active_terminal_name(state),
        });
    }

    WidgetTree {
        root_rect: viewport,
        nodes,
    }
}

fn active_project(state: &AppState) -> Option<&Project> {
    let pid = state.active_project?;
    state.projects.iter().find(|p| p.id == pid)
}

fn active_terminal_name(state: &AppState) -> Option<String> {
    let tid = state.active_terminal?;
    state
        .projects
        .iter()
        .flat_map(|p| &p.terminals)
        .find(|t| t.id == tid)
        .map(|t| t.name.clone())
}

/// Positions every project's row (and, when expanded, its terminal rows)
/// by delegating to `noriba_gallery::widgets::Sidebar`'s own stacking
/// logic rather than re-deriving the geometry here.
fn build_project_rows(state: &AppState, sidebar_rect: Rect) -> Vec<ProjectRow> {
    let gallery_nodes: Vec<GalleryProjectNode> = state
        .projects
        .iter()
        .map(|project| {
            let items: Vec<GalleryTerminalListItem> = project
                .terminals
                .iter()
                .map(|t| {
                    GalleryTerminalListItem::new(Rect::new(0.0, 0.0, 0.0, 0.0), t.name.clone())
                })
                .collect();
            GalleryProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), project.name.clone())
                .with_expanded(state.expanded_projects.contains(&project.id))
                .with_default_flag(project.is_default)
                .with_items(items)
        })
        .collect();

    let sidebar_widget = GallerySidebar::new(sidebar_rect).with_nodes(gallery_nodes);

    state
        .projects
        .iter()
        .enumerate()
        .map(|(index, project)| {
            let positioned = sidebar_widget
                .positioned_node(index)
                .expect("positioned_node built from the same projects slice");
            let expanded = state.expanded_projects.contains(&project.id);
            let terminals = if expanded {
                project
                    .terminals
                    .iter()
                    .enumerate()
                    .filter_map(|(item_index, terminal)| {
                        positioned.item_rect(item_index).map(|rect| TerminalRow {
                            tid: terminal.id,
                            rect,
                            name: terminal.name.clone(),
                            active: state.active_terminal == Some(terminal.id),
                        })
                    })
                    .collect()
            } else {
                Vec::new()
            };
            ProjectRow {
                pid: project.id,
                rect: positioned.rect,
                name: project.name.clone(),
                terminal_count: project.terminals.len(),
                expanded,
                terminals,
            }
        })
        .collect()
}

/// Shapes the carousel's chrome (viewport / nav-button rects) from the
/// gallery widget's own geometry so it stays pixel-identical to spec
/// §4.3. Card layout is left to Task 12 — `cards` is always empty here.
fn build_preview_carousel(rect: Rect, main_rect: Rect) -> WidgetNode {
    let carousel = GalleryPreviewCarousel::new(rect, main_rect);
    WidgetNode::PreviewCarousel {
        rect,
        viewport_rect: carousel.viewport_rect(),
        prev_rect: carousel.prev_button().rect,
        next_rect: carousel.next_button().rect,
        cards: Vec::<PreviewCardLayout>::new(),
        prev_enabled: false,
        next_enabled: false,
    }
}
