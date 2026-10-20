//! Shapes `widget_tree::node::WidgetNode`s from `AppState`, backed by a
//! `layout::LayoutEngine` taffy pass (spec §4.1).

use noriba_gallery::primitives::{InteractionState, Rect};
use noriba_gallery::widgets::{
    PreviewCard as GalleryPreviewCard, PreviewCarousel as GalleryPreviewCarousel,
    ProjectNode as GalleryProjectNode, RailCell, RailProject, RailTerminal,
    Sidebar as GallerySidebar, SidebarRail as GallerySidebarRail,
    TerminalListItem as GalleryTerminalListItem, ToastData,
};

use crate::layout::{LayoutEngine, LayoutSlot};
use crate::state::app_state::AppState;
use crate::state::ids::TerminalId;
use crate::state::modal::ModalPresentation;
use crate::state::project::{Project, TerminalSpec, TerminalStatus};
use crate::state::remote::{LinkState, RemoteTerminal};
use crate::widget_id::ToastKind;
use crate::widget_tree::WidgetTree;
use crate::widget_tree::node::{
    PreviewCardLayout, ProjectRow, RemoteMark, TerminalRow, ToastNodeView, ViewerHeaderView,
    WidgetNode,
};
use noriba_messaging::mirror::WireStatus;

/// The viewer card's header data for `tid`, or `None` without a viewer.
fn viewer_header_view(state: &AppState, tid: TerminalId) -> Option<ViewerHeaderView> {
    let s = state.viewer.get(tid)?;
    let file_name = s.path.file_name().map_or_else(
        || s.path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    // A platform failure (no WebView at all) outranks the document's status.
    let status_text = state
        .viewer
        .platform_error
        .clone()
        .or_else(|| crate::viewer::surface::status_text(&s.status));
    let kind = noriba_viewer::resolve::document_kind(&s.path);
    Some(ViewerHeaderView {
        file_name,
        mode: s.mode,
        copy_format: state.viewer.copy_format,
        updated_alpha: crate::viewer::state::updated_alpha(s.updated_at, std::time::Instant::now()),
        status_text,
        kind,
        language: (kind == Some(noriba_viewer::resolve::DocumentKind::Code))
            .then(|| noriba_viewer::code::language_for(&s.path).name.to_string()),
        pdf_page: s.pdf_view.map(|v| (v.page, v.pages)),
    })
}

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

    let mut nodes = vec![WidgetNode::Sidebar {
        rect: sidebar_rect,
        project_rows: build_project_rows(state, sidebar_rect),
        collapsed: state.sidebar_collapsed,
    }];
    // v0.5.1: no splitter while collapsed (no grip, no hit, no drag); the
    // gap its layout slot keeps stays empty.
    if !state.sidebar_collapsed {
        nodes.push(WidgetNode::Splitter {
            rect: splitter_rect,
        });
    }

    let active_project = active_project(state);
    // #87: a project that holds only remote terminals still shows its carousel.
    let is_empty = active_project
        .map(|p| state.terminal_rows(p.id).is_empty())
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
            status_label: None,
        });
        if let (Some(&splitter), Some(&viewer), Some(tid)) = (
            slots.get(&LayoutSlot::ViewerSplitter),
            slots.get(&LayoutSlot::ViewerContainer),
            state.active_terminal,
        ) && let Some(view) = viewer_header_view(state, tid)
        {
            nodes.push(WidgetNode::ViewerSplitter { rect: splitter });
            nodes.push(WidgetNode::ViewerContainer {
                rect: viewer,
                tid,
                view,
            });
        }
    }

    // The top modal's `Scrim` (full viewport, opacity from
    // `Modal::scrim_opacity`) is pushed first, then its `WidgetNode::Modal`
    // (built via `Modal::build_form_view`), so it draws on top of the
    // scrim and above every background node pushed so far.
    //
    // A modal shown in its own native window (v0.4.19, Windows) adds no
    // node: building its form view here would lay it out against the main
    // viewport and overwrite the geometry its own window drew with.
    if state.modal_presentation == ModalPresentation::Inline
        && let Some(top) = state.modal_stack.last_mut()
    {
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

    if !state.toasts.is_empty() || !state.completion_toasts.is_empty() {
        let bottom_right = (viewport.right(), viewport.bottom());
        // Crash toasts (v0.4.2) and completion toasts (v0.4.6) coexist in
        // one bottom-right vertical stack. Both vecs are push-ordered
        // (oldest first); interleave them in that order and cap at 3
        // total so the stack never overflows regardless of which kind
        // fired most recently.
        let placeholder_rect = Rect::new(0.0, 0.0, 0.0, 0.0);
        let crash_views = state.toasts.iter().map(|item| match item {
            crate::state::app_state::ToastItem::SessionCrash {
                terminal_id,
                terminal_name,
                exit_code,
                signal,
            } => ToastNodeView {
                tid: Some(*terminal_id),
                kind: ToastKind::Crash,
                rect: placeholder_rect,
                terminal_name: terminal_name.clone(),
                data: ToastData::Crash {
                    exit_code: *exit_code,
                    signal: signal.clone(),
                },
                report_filename: None,
            },
            crate::state::app_state::ToastItem::StartupCrash {
                report_filename,
                summary,
                ..
            } => ToastNodeView {
                tid: None,
                kind: ToastKind::Crash,
                rect: placeholder_rect,
                terminal_name: String::new(),
                data: ToastData::StartupCrash {
                    summary: summary.clone(),
                },
                report_filename: Some(report_filename.clone()),
            },
        });
        let completion_views = state.completion_toasts.iter().map(|item| {
            let terminal_name = state
                .find_terminal(item.tid)
                .map(|spec| spec.display_name())
                .unwrap_or_default();
            ToastNodeView {
                tid: Some(item.tid),
                kind: ToastKind::Completion,
                rect: placeholder_rect,
                terminal_name,
                data: ToastData::Completion {
                    command: item.record.command.clone(),
                    exit_code: item.record.exit_code,
                    duration: item.record.duration,
                },
                report_filename: None,
            }
        });
        let toast_views = crash_views
            .chain(completion_views)
            .take(3)
            .enumerate()
            .map(|(i, mut view)| {
                view.rect = noriba_gallery::toast_card_rect(bottom_right, i);
                view
            })
            .collect();
        nodes.push(WidgetNode::ToastOverlay {
            toasts: toast_views,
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
        .map(|t| t.display_name())
}

/// Positions every project's row (and, when expanded, its terminal rows)
/// by delegating to `noriba_gallery::widgets::Sidebar`'s own stacking
/// logic rather than re-deriving the geometry here. While the sidebar is
/// collapsed it returns early with `build_rail_rows` (the rail's cells).
///
/// Per-row rename/delete action icons were removed in the 2026-09-17
/// spec revision (see the v0.3.3 design doc), so the row itself carries
/// no button rects — those affordances live only on `ProjectHeaderBar`.
fn build_project_rows(state: &AppState, sidebar_rect: Rect) -> Vec<ProjectRow> {
    if state.sidebar_collapsed {
        return build_rail_rows(state, sidebar_rect);
    }
    let gallery_nodes: Vec<GalleryProjectNode> = state
        .projects
        .iter()
        .map(|project| {
            let items: Vec<GalleryTerminalListItem> = state
                .terminal_rows(project.id)
                .into_iter()
                .map(|tid| {
                    GalleryTerminalListItem::new(
                        Rect::new(0.0, 0.0, 0.0, 0.0),
                        state.display_name_of_any(tid).unwrap_or_default(),
                    )
                    .with_unread_bell(state.unread_bells.contains(&tid))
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
            let tids = state.terminal_rows(project.id);
            let terminals = if expanded {
                tids.iter()
                    .enumerate()
                    .filter_map(|(item_index, tid)| {
                        positioned
                            .item_rect(item_index)
                            .and_then(|rect| any_terminal_row(state, *tid, rect))
                    })
                    .collect()
            } else {
                Vec::new()
            };

            ProjectRow {
                pid: project.id,
                rect: positioned.rect,
                name: project.name.clone(),
                terminal_count: tids.len(),
                expanded,
                active: state.active_project == Some(project.id),
                terminals,
            }
        })
        .collect()
}

fn terminal_row(state: &AppState, terminal: &TerminalSpec, rect: Rect) -> TerminalRow {
    TerminalRow {
        tid: terminal.id,
        rect,
        name: terminal.display_name(),
        active: state.active_terminal == Some(terminal.id),
        has_unread_bell: state.unread_bells.contains(&terminal.id),
        has_unread_failure: state.unread_failures.contains_key(&terminal.id),
        is_dead: matches!(terminal.status, TerminalStatus::Dead { .. }),
        is_running: false,
        is_waiting: state.attention.contains_key(&terminal.id),
        has_unseen_viewer: state.viewer.has_unseen(terminal.id),
        messaging_badge: None,
        remote: None,
    }
}

/// The row for `tid`, local or remote (`None` when it vanished).
fn any_terminal_row(state: &AppState, tid: TerminalId, rect: Rect) -> Option<TerminalRow> {
    match state.find_terminal(tid) {
        Some(spec) => Some(terminal_row(state, spec, rect)),
        None => state
            .remote
            .get(tid)
            .map(|remote| remote_row(state, remote, rect)),
    }
}

/// #87: what marks a remote terminal (its host's OS, and a stale link).
fn remote_mark(remote: &RemoteTerminal) -> RemoteMark {
    RemoteMark {
        os: remote.os,
        stale: remote.link == LinkState::Stale,
    }
}

/// #87: a remote terminal's row. Running is filled in by
/// `apply_session_badges`; bells, failures, viewers and messaging never apply.
fn remote_row(state: &AppState, remote: &RemoteTerminal, rect: Rect) -> TerminalRow {
    TerminalRow {
        tid: remote.id,
        rect,
        name: remote.name.clone(),
        active: state.active_terminal == Some(remote.id),
        has_unread_bell: false,
        has_unread_failure: false,
        is_dead: matches!(remote.status, WireStatus::Dead),
        is_running: false,
        is_waiting: state.attention.contains_key(&remote.id),
        has_unseen_viewer: false,
        messaging_badge: None,
        remote: Some(remote_mark(remote)),
    }
}

/// #87: a remote terminal's carousel card (see `remote_row`).
fn remote_card(state: &AppState, remote: &RemoteTerminal, rect: Rect) -> PreviewCardLayout {
    PreviewCardLayout {
        tid: remote.id,
        rect,
        name: remote.name.clone(),
        active: state.active_terminal == Some(remote.id),
        is_dead: matches!(remote.status, WireStatus::Dead),
        has_unread_bell: false,
        has_unread_failure: false,
        is_running: false,
        is_waiting: state.attention.contains_key(&remote.id),
        has_unseen_viewer: false,
        messaging_badge: None,
        remote: Some(remote_mark(remote)),
    }
}

/// v0.5.1: the same rows as `build_project_rows`, positioned on
/// `SidebarRail` cells. A collapsed project gets no terminal rows (it has
/// no cells), exactly like the expanded sidebar.
fn build_rail_rows(state: &AppState, rail_rect: Rect) -> Vec<ProjectRow> {
    let rail = GallerySidebarRail::new(rail_rect).with_projects(
        state
            .projects
            .iter()
            .map(|project| RailProject {
                name: project.name.clone(),
                active: state.active_project == Some(project.id),
                expanded: state.expanded_projects.contains(&project.id),
                terminals: vec![RailTerminal::default(); state.terminal_rows(project.id).len()],
            })
            .collect(),
    );
    state
        .projects
        .iter()
        .enumerate()
        .map(|(pi, project)| {
            let expanded = state.expanded_projects.contains(&project.id);
            let tids = state.terminal_rows(project.id);
            let terminals = if expanded {
                tids.iter()
                    .enumerate()
                    .filter_map(|(ti, tid)| {
                        rail.cell_rect(RailCell::Terminal(pi, ti))
                            .and_then(|rect| any_terminal_row(state, *tid, rect))
                    })
                    .collect()
            } else {
                Vec::new()
            };
            ProjectRow {
                pid: project.id,
                rect: rail
                    .cell_rect(RailCell::Project(pi))
                    .expect("rail cells built from the same projects slice"),
                name: project.name.clone(),
                terminal_count: tids.len(),
                expanded,
                active: state.active_project == Some(project.id),
                terminals,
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
    let tids = state
        .active_project
        .map(|pid| state.terminal_rows(pid))
        .unwrap_or_default();
    let gallery_cards: Vec<GalleryPreviewCard> = tids
        .iter()
        .map(|&tid| {
            let s = if state.active_terminal == Some(tid) {
                InteractionState::Active
            } else {
                InteractionState::Idle
            };
            GalleryPreviewCard::new(
                Rect::new(0.0, 0.0, 0.0, 0.0),
                state.display_name_of_any(tid).unwrap_or_default(),
            )
            .with_state(s)
            .with_unread_bell(state.unread_bells.contains(&tid))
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
            let tid = *tids.get(index)?;
            let Some(term) = state.find_terminal(tid) else {
                return state
                    .remote
                    .get(tid)
                    .map(|remote| remote_card(state, remote, positioned.rect));
            };
            Some(PreviewCardLayout {
                tid: term.id,
                rect: positioned.rect,
                name: positioned.session_name,
                active: state.active_terminal == Some(term.id),
                is_dead: matches!(term.status, TerminalStatus::Dead { .. }),
                has_unread_bell: state.unread_bells.contains(&term.id),
                has_unread_failure: state.unread_failures.contains_key(&term.id),
                is_running: false,
                is_waiting: state.attention.contains_key(&term.id),
                has_unseen_viewer: state.viewer.has_unseen(term.id),
                messaging_badge: None,
                remote: None,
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

#[cfg(test)]
mod rail_tests {
    use super::*;
    use crate::state::project::TerminalSpec;
    use crate::state::shell_choice::ShellChoice;
    use noriba_gallery::widgets::{RailCell, RailProject, RailTerminal, SidebarRail};

    fn terminal(state: &mut AppState, project: usize) -> TerminalId {
        let id = TerminalId::new();
        state.projects[project].terminals.push(TerminalSpec {
            id,
            shell: ShellChoice::platform_default(),
            name: "t".into(),
            cwd: None,
            status: TerminalStatus::Alive,
        });
        id
    }

    /// General (expanded, 2 terminals, active) and "b" (collapsed, 1).
    fn state() -> (AppState, [TerminalId; 3]) {
        let (mut state, _) = AppState::seeded();
        let b = state.add_project("b".into());
        state.expanded_projects.remove(&b);
        let ids = [
            terminal(&mut state, 0),
            terminal(&mut state, 0),
            terminal(&mut state, 1),
        ];
        state.active_terminal = Some(ids[1]);
        (state, ids)
    }

    fn sidebar_node(tree: &WidgetTree) -> (&Rect, &Vec<ProjectRow>, bool) {
        tree.nodes
            .iter()
            .find_map(|n| match n {
                WidgetNode::Sidebar {
                    rect,
                    project_rows,
                    collapsed,
                } => Some((rect, project_rows, *collapsed)),
                _ => None,
            })
            .expect("a sidebar node")
    }

    const VIEWPORT: Rect = Rect::new(0.0, 0.0, 1280.0, 720.0);

    #[test]
    fn expanded_tree_has_a_splitter_and_active_flags() {
        let (mut state, _) = state();
        let tree = build_widget_tree(&mut state, VIEWPORT, (8.0, 16.0));
        assert!(
            tree.nodes
                .iter()
                .any(|n| matches!(n, WidgetNode::Splitter { .. }))
        );
        let (_, rows, collapsed) = sidebar_node(&tree);
        assert!(!collapsed);
        assert!(rows[0].active, "General is the active project");
        assert!(!rows[1].active);
    }

    #[test]
    fn collapsed_tree_drops_the_splitter_and_puts_rows_on_rail_cells() {
        let (mut state, ids) = state();
        state.sidebar_collapsed = true;
        let tree = build_widget_tree(&mut state, VIEWPORT, (8.0, 16.0));
        assert!(
            !tree
                .nodes
                .iter()
                .any(|n| matches!(n, WidgetNode::Splitter { .. }))
        );
        let (rect, rows, collapsed) = sidebar_node(&tree);
        assert!(collapsed);
        assert_eq!(rect.width, SidebarRail::WIDTH_PX);

        let rail = SidebarRail::new(*rect).with_projects(vec![
            RailProject {
                name: "General".into(),
                active: true,
                expanded: true,
                terminals: vec![RailTerminal::default(); 2],
            },
            RailProject {
                name: "b".into(),
                active: false,
                expanded: false,
                terminals: vec![RailTerminal::default(); 1],
            },
        ]);
        assert_eq!(Some(rows[0].rect), rail.cell_rect(RailCell::Project(0)));
        assert_eq!(Some(rows[1].rect), rail.cell_rect(RailCell::Project(1)));
        assert_eq!(rows[0].terminals.len(), 2);
        assert_eq!(rows[0].terminals[0].tid, ids[0]);
        assert_eq!(
            Some(rows[0].terminals[1].rect),
            rail.cell_rect(RailCell::Terminal(0, 1))
        );
        assert!(rows[0].terminals[1].active);
        assert!(
            rows[1].terminals.is_empty(),
            "a collapsed project has no cells"
        );
    }

    fn add_remote(
        state: &mut AppState,
        os: noriba_messaging::mirror::HostOs,
        name: &str,
    ) -> TerminalId {
        use crate::messaging::mirror_watch::PeerKey;
        use crate::state::remote::{LinkState, RemoteTerminal};
        use noriba_messaging::mirror::WireCursor;
        let peer = PeerKey { instance: [1; 16] };
        let tid = state.remote.id_for(&peer, [9; 16]);
        state.remote.insert(RemoteTerminal {
            id: tid,
            remote_id: [9; 16],
            project: state.projects[0].id,
            peer,
            host: "penkichi".into(),
            os,
            role: "mac".into(),
            name: name.into(),
            cols: 80,
            lines: 24,
            status: noriba_messaging::mirror::WireStatus::Idle,
            waiting_since: None,
            wait_epoch: None,
            shares_screen: true,
            rows: Vec::new(),
            cursor: WireCursor {
                col: 0,
                row: 0,
                visible: false,
                style: 0,
            },
            generation: 0,
            last_frame: std::time::Instant::now(),
            link: LinkState::Live,
        });
        tid
    }

    fn cards(tree: &WidgetTree) -> &Vec<PreviewCardLayout> {
        tree.nodes
            .iter()
            .find_map(|n| match n {
                WidgetNode::PreviewCarousel { cards, .. } => Some(cards),
                _ => None,
            })
            .expect("a carousel node")
    }

    #[test]
    fn remote_terminals_follow_local_ones_in_rows_rail_and_cards() {
        use noriba_messaging::mirror::HostOs;
        let (mut state, ids) = state();
        let rid = add_remote(&mut state, HostOs::MacOs, "claude");
        // Local 2 in General + remote 1 (ids[2] lives in "b").
        let tree = build_widget_tree(&mut state, VIEWPORT, (8.0, 16.0));
        let (_, rows, _) = sidebar_node(&tree);
        assert_eq!(rows[0].terminals.len(), 3);
        assert_eq!(rows[0].terminal_count, 3);
        assert_eq!(rows[0].terminals[0].tid, ids[0]);
        assert!(rows[0].terminals[0].remote.is_none());
        assert_eq!(rows[0].terminals[2].tid, rid);
        assert_eq!(rows[0].terminals[2].name, "claude");
        assert_eq!(
            rows[0].terminals[2].remote,
            Some(RemoteMark {
                os: HostOs::MacOs,
                stale: false
            })
        );
        let cs = cards(&tree);
        assert_eq!(cs.len(), 3);
        assert!(cs[0].remote.is_none());
        assert_eq!(cs[2].tid, rid);
        assert_eq!(cs[2].remote.map(|m| m.os), Some(HostOs::MacOs));

        state.sidebar_collapsed = true;
        let tree = build_widget_tree(&mut state, VIEWPORT, (8.0, 16.0));
        let (rect, rows, _) = sidebar_node(&tree);
        assert_eq!(rows[0].terminals.len(), 3);
        let rail = SidebarRail::new(*rect).with_projects(vec![
            RailProject {
                name: "General".into(),
                active: true,
                expanded: true,
                terminals: vec![RailTerminal::default(); 3],
            },
            RailProject {
                name: "b".into(),
                active: false,
                expanded: false,
                terminals: vec![RailTerminal::default(); 1],
            },
        ]);
        assert_eq!(
            Some(rows[0].terminals[2].rect),
            rail.cell_rect(RailCell::Terminal(0, 2))
        );
        assert_eq!(rows[0].terminals[2].tid, rid);
    }
}
