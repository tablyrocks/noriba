//! Shapes `widget_tree::node::WidgetNode`s from `AppState`, backed by a
//! `layout::LayoutEngine` taffy pass (spec §4.1).

use noriba_gallery::primitives::{InteractionState, Rect};
use noriba_gallery::widgets::{
    PreviewCard as GalleryPreviewCard, PreviewCarousel as GalleryPreviewCarousel,
    ProjectNode as GalleryProjectNode, Sidebar as GallerySidebar,
    TerminalListItem as GalleryTerminalListItem,
};

use crate::layout::{LayoutEngine, LayoutSlot};
use crate::state::app_state::AppState;
use crate::state::ids::TerminalId;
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
    state: &mut AppState,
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
    let project_header_bar_rect = slots[&LayoutSlot::ProjectHeaderBar];

    // Always emit ProjectHeaderBar so the shell-launch pill buttons
    // (+ PS5 / + PS7 / + WSL) stay reachable in the empty state —
    // otherwise closing the last terminal in a project would strand
    // the user with no UI to add another one.
    nodes.push(WidgetNode::ProjectHeaderBar {
        rect: project_header_bar_rect,
        pid: active_project.map(|p| p.id),
        project_name: active_project.map(|p| p.name.clone()),
        is_default: active_project.map(|p| p.is_default).unwrap_or(false),
    });

    if is_empty {
        state.preview_visible_count = 0;
        // Empty covers everything below the header — the preview
        // carousel and main terminal container are meaningless without
        // any terminals to show.
        nodes.push(WidgetNode::Empty {
            rect: Rect::new(
                right_side_rect.x,
                project_header_bar_rect.bottom(),
                right_side_rect.width,
                (right_side_rect.bottom() - project_header_bar_rect.bottom()).max(0.0),
            ),
        });
    } else {
        let main_terminal_container_rect = slots[&LayoutSlot::MainTerminalContainer];

        let (carousel_node, visible_count) = build_preview_carousel(
            state,
            slots[&LayoutSlot::PreviewCarousel],
            main_terminal_container_rect,
        );
        state.preview_visible_count = visible_count;
        nodes.push(carousel_node);
        nodes.push(WidgetNode::MainTerminalContainer {
            rect: main_terminal_container_rect,
            active_terminal: state.active_terminal,
            session_name: active_terminal_name(state),
        });
    }

    // The top modal's `Scrim` (full viewport, opacity from
    // `Modal::scrim_opacity`) is pushed first, then its `WidgetNode::Modal`
    // (built via `Modal::build_form_view`), so it draws on top of the
    // scrim and above every background node pushed so far.
    if let Some(top) = state.modal_stack.last_mut() {
        nodes.push(WidgetNode::Scrim {
            rect: viewport,
            opacity: top.scrim_opacity(),
            close_on_click: top.scrim_close_ok,
        });
        let form_view = top.build_form_view(&state.projects, viewport);
        nodes.push(WidgetNode::Modal {
            rect: top.frame_rect(viewport),
            form_view: Box::new(form_view),
            animation_alpha: top.scrim_opacity(),
            animation_scale: top.animation.scale(),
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
    const ICON_BTN: f32 = 24.0;
    const GAP: f32 = 4.0;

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
            // The header band is the row's top `ROW_HEIGHT_PX` — `positioned.rect`
            // spans the full node including expanded children, so the button
            // rects must be derived from the band, not the whole node rect.
            let row_band = Rect::new(
                positioned.rect.x,
                positioned.rect.y,
                positioned.rect.width,
                GalleryProjectNode::ROW_HEIGHT_PX,
            );
            let edit_x = row_band.x + row_band.width - GAP - ICON_BTN;
            let delete_x = edit_x - GAP - ICON_BTN;
            // The default ("General") project can be neither renamed nor
            // deleted (spec change, Manual QA finding S1).
            let edit_button_rect = if project.is_default {
                None
            } else {
                Some(Rect::new(
                    edit_x,
                    row_band.y + (row_band.height - ICON_BTN) / 2.0,
                    ICON_BTN,
                    ICON_BTN,
                ))
            };
            let delete_button_rect = if project.is_default {
                None
            } else {
                Some(Rect::new(
                    delete_x,
                    row_band.y + (row_band.height - ICON_BTN) / 2.0,
                    ICON_BTN,
                    ICON_BTN,
                ))
            };

            ProjectRow {
                pid: project.id,
                rect: positioned.rect,
                name: project.name.clone(),
                terminal_count: project.terminals.len(),
                expanded,
                terminals,
                edit_button_rect,
                delete_button_rect,
            }
        })
        .collect()
}

/// Shapes the carousel's chrome (viewport / nav-button rects) AND its
/// `PreviewCardLayout`s from the gallery widget's own geometry (spec
/// §4.3): one card per terminal in the active project, positioned by
/// `GalleryPreviewCarousel::positioned_card` starting at
/// `state.preview_scroll_offset` so build.rs never re-derives the
/// card-width / translate-x formulas itself. Returns the node alongside
/// `visible_count` so the caller can cache it onto `AppState` for
/// `ensure_preview_visible` / `carousel_next` to consult next frame.
fn build_preview_carousel(state: &AppState, rect: Rect, main_rect: Rect) -> (WidgetNode, usize) {
    let terminals = active_project(state)
        .map(|p| p.terminals.as_slice())
        .unwrap_or(&[]);
    let terminal_ids: Vec<TerminalId> = terminals.iter().map(|t| t.id).collect();
    let gallery_cards: Vec<GalleryPreviewCard> = terminals
        .iter()
        .map(|t| {
            let s = if state.active_terminal == Some(t.id) {
                InteractionState::Active
            } else {
                InteractionState::Idle
            };
            GalleryPreviewCard::new(Rect::new(0.0, 0.0, 0.0, 0.0), t.name.clone()).with_state(s)
        })
        .collect();

    let carousel = GalleryPreviewCarousel::new(rect, main_rect)
        .with_cards(gallery_cards)
        .with_leftmost_index(state.preview_scroll_offset);

    let visible_count = carousel.visible_count();
    let cards: Vec<PreviewCardLayout> = (carousel.leftmost_index
        ..carousel.leftmost_index + visible_count)
        .filter_map(|index| {
            let positioned = carousel.positioned_card(index)?;
            let tid = *terminal_ids.get(index)?;
            Some(PreviewCardLayout {
                tid,
                rect: positioned.rect,
                name: positioned.session_name,
                active: state.active_terminal == Some(tid),
            })
        })
        .collect();

    let node = WidgetNode::PreviewCarousel {
        rect,
        viewport_rect: carousel.viewport_rect(),
        prev_rect: carousel.prev_button().rect,
        next_rect: carousel.next_button().rect,
        cards,
        prev_enabled: carousel.prev_button().state != InteractionState::Disabled,
        next_enabled: carousel.next_button().state != InteractionState::Disabled,
    };
    (node, visible_count)
}
