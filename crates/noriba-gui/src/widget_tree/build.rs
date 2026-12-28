//! Shapes `widget_tree::node::WidgetNode`s from `AppState`, backed by a
//! `layout::LayoutEngine` taffy pass (spec §4.1).

use std::path::Path;
use std::time::Instant;

use noriba_gallery::primitives::{InteractionState, Rect, TruncateMode};
use noriba_gallery::widgets::{
    HeaderAction, PanelSection, PreviewCard as GalleryPreviewCard,
    PreviewCarousel as GalleryPreviewCarousel, PreviewsButton, ProjectRail as GalleryProjectRail,
    RailTile, Sidebar as GallerySidebar, SidebarListPane as GallerySidebarListPane,
    SidebarPanel as GallerySidebarPanel, SidebarPanelHit,
    TerminalListItem as GalleryTerminalListItem, heading_text,
};

use crate::attention::Attention;
use crate::browser::pane::PaneFront;
use crate::cwd_sync::display_cwd_path;
use crate::layout::{LayoutEngine, LayoutSlot};
use crate::state::app_state::AppState;
use crate::state::ids::TerminalId;
use crate::state::modal::ModalPresentation;
use crate::state::project::{Project, TerminalStatus};
use crate::state::remote::{LinkState, RemoteTerminal};
use crate::widget_tree::WidgetTree;
use crate::widget_tree::elsewhere::{
    NotableKind, age_text, collect_notables, sort_notables, state_badges,
};
use crate::widget_tree::node::{
    PreviewCardLayout, RailTileRow, RemoteMark, SidebarListNode, TerminalRow, ViewerHeaderView,
    WidgetNode,
};
use crate::widget_tree::remote_input::remote_input_panel_node;

pub(crate) mod browser;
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
    let kind = Some(noriba_viewer::resolve::document_kind(&s.path));
    Some(ViewerHeaderView {
        file_name,
        mode: s.mode,
        copy_format: state.viewer.copy_format,
        updated_alpha: crate::viewer::state::updated_alpha(s.updated_at, std::time::Instant::now()),
        status_text,
        kind,
        language: kind
            .filter(|k| {
                matches!(
                    k,
                    noriba_viewer::resolve::DocumentKind::Code
                        | noriba_viewer::resolve::DocumentKind::Image
                )
            })
            .map(|k| {
                let label = k.label(&s.path);
                match s.image_view.and_then(|v| v.zoom) {
                    Some(z) if k == noriba_viewer::resolve::DocumentKind::Image => {
                        format!("{label} {}%", (z * 100.0).round())
                    }
                    _ => label.to_string(),
                }
            }),
        pdf_page: s.pdf_view.map(|v| (v.page, v.pages)),
        pane_switch: browser::both_panes(state, tid),
    })
}

/// Runs a taffy pass over `state` for `viewport` and shapes the resulting
/// rects into a flat, draw-ordered `WidgetTree`, at the current time and
/// with the user's home directory (see `build_widget_tree_at`).
///
/// `cell_metrics` (terminal cell width/height in DIPs) is accepted now so
/// later tasks (preview-card scaling, terminal grid sizing) don't need to
/// change this signature — Task 3 doesn't consume it yet.
pub fn build_widget_tree(
    state: &mut AppState,
    viewport: Rect,
    cell_metrics: (f32, f32),
) -> WidgetTree {
    let home = noriba_dirs::home_dir();
    build_widget_tree_at(
        state,
        viewport,
        cell_metrics,
        Instant::now(),
        home.as_deref(),
    )
}

/// `build_widget_tree` at `now` (the ELSEWHERE wait ages) with `home` as the
/// directory cwd paths abbreviate to `~`. `App` calls this with the frame's
/// timestamp and its cached home directory.
pub fn build_widget_tree_at(
    state: &mut AppState,
    viewport: Rect,
    _cell_metrics: (f32, f32),
    now: Instant,
    home: Option<&Path>,
) -> WidgetTree {
    let mut engine = LayoutEngine::new();
    let slots = engine.compute(state, viewport);

    let sidebar_rect = slots[&LayoutSlot::Sidebar];
    let splitter_rect = slots[&LayoutSlot::Splitter];
    let right_side_rect = slots[&LayoutSlot::RightSide];

    let mut nodes = vec![build_sidebar_node(state, sidebar_rect, now, home)];
    // v0.5.17: the main card's rect while it carries the reply button.
    let mut reply_card = None;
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

        // #139: a hidden carousel has no node and no visible cards.
        if state.active_previews_shown() {
            let (carousel_node, visible_count) = build_preview_carousel(
                state,
                slots[&LayoutSlot::PreviewCarousel],
                main_terminal_container_rect,
            );
            state.preview_visible_count = visible_count;
            nodes.push(carousel_node);
        } else {
            state.preview_visible_count = 0;
        }
        let header_action = header_action(state);
        if header_action == HeaderAction::Reply {
            reply_card = Some(main_terminal_container_rect);
        }
        nodes.push(WidgetNode::MainTerminalContainer {
            rect: main_terminal_container_rect,
            active_terminal: state.active_terminal,
            session_name: active_terminal_name(state),
            status_label: dead_status_label(state),
            header_action,
            reply_open: state
                .remote_input
                .as_ref()
                .is_some_and(|p| Some(p.tid) == state.active_terminal),
            previews_button: state
                .active_project
                .filter(|p| state.previews_toggle_available(*p))
                .map(|_| {
                    if state.active_previews_shown() {
                        PreviewsButton::Hide
                    } else {
                        PreviewsButton::Show
                    }
                }),
        });
        if let (Some(&splitter), Some(&card), Some(tid)) = (
            slots.get(&LayoutSlot::ViewerSplitter),
            slots.get(&LayoutSlot::ViewerContainer),
            state.active_terminal,
        ) {
            // #169: the pane in front decides the card.
            match state.effective_front(tid) {
                Some(PaneFront::File) => {
                    if let Some(view) = viewer_header_view(state, tid) {
                        nodes.push(WidgetNode::ViewerSplitter { rect: splitter });
                        nodes.push(WidgetNode::ViewerContainer {
                            rect: card,
                            tid,
                            view,
                        });
                    }
                }
                Some(PaneFront::Web) => {
                    if let Some(view) = browser::browser_header_view(state, tid, now) {
                        nodes.push(WidgetNode::ViewerSplitter { rect: splitter });
                        nodes.push(WidgetNode::BrowserContainer {
                            rect: card,
                            tid,
                            view,
                        });
                    }
                }
                None => {}
            }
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

    // v0.5.17: last but the tooltip, so it is drawn and hit-tested above the body.
    if let Some(card) = reply_card
        && let Some(panel) = remote_input_panel_node(state, card)
    {
        nodes.push(panel);
    }

    // #238: the very last node, drawn above everything and hit by nothing.
    if let Some(tip) = tooltip_node(state, &nodes, now) {
        nodes.push(tip);
    }

    WidgetTree {
        root_rect: viewport,
        nodes,
    }
}

/// #238: the tooltip node once its delay has passed. `avoid` holds the whole
/// card of every shown viewer / browser: the native web view covers the body
/// and would hide a canvas tooltip.
fn tooltip_node(state: &AppState, nodes: &[WidgetNode], now: Instant) -> Option<WidgetNode> {
    let target = state.tooltip.visible_at(now)?.clone();
    let avoid = nodes
        .iter()
        .filter_map(|n| match n {
            WidgetNode::ViewerContainer { rect, .. }
            | WidgetNode::BrowserContainer { rect, .. } => Some(*rect),
            _ => None,
        })
        .collect();
    Some(WidgetNode::Tooltip { target, avoid })
}

/// #213: `(exit_code, signal)` of the active terminal when its shell died.
fn dead_status(state: &AppState) -> Option<(Option<u32>, Option<&str>)> {
    let spec = state.find_terminal(state.active_terminal?)?;
    match &spec.status {
        TerminalStatus::Dead { exit_code, signal } => Some((*exit_code, signal.as_deref())),
        _ => None,
    }
}

/// #213: the header's error-toned explanation of a dead terminal, led by an
/// error dot (spec §5.2). `apply_session_badges` re-applies it after the
/// badge pass so the session's last status never hides it.
pub(crate) fn dead_status_label(state: &AppState) -> Option<noriba_gallery::widgets::StatusLabel> {
    let (code, signal) = dead_status(state)?;
    Some(noriba_gallery::widgets::StatusLabel::with_dot(
        noriba_gallery::widgets::StatusDot::Error,
        noriba_gallery::widgets::dead_status_text(code, signal),
        noriba_gallery::widgets::StatusTone::Failed,
    ))
}

/// v0.5.17: a local terminal can be closed; a remote one that shares its
/// screen takes replies; any other remote one has nothing there.
fn header_action(state: &AppState) -> HeaderAction {
    if dead_status(state).is_some() {
        return HeaderAction::Recover;
    }
    match state.active_terminal.map(|tid| state.remote.get(tid)) {
        Some(Some(remote)) if remote.shares_screen => HeaderAction::Reply,
        Some(Some(_)) => HeaderAction::None,
        _ => HeaderAction::Close,
    }
}

fn active_project(state: &AppState) -> Option<&Project> {
    let pid = state.active_project?;
    state.projects.iter().find(|p| p.id == pid)
}

fn active_terminal_name(state: &AppState) -> Option<String> {
    state.display_name_of_any(state.active_terminal?)
}

/// v0.5.16: the sidebar node. The gallery `Sidebar` (rail + panel) is the
/// single source of truth for the tiles' and rows' geometry; this shapes the
/// data, positions it on that widget, writes the clamped scroll offsets back
/// into `state` and consumes `sidebar_reveal_pending` (the active tile and the
/// active row are scrolled into view). While collapsed no panel row is built.
///
/// `home` is what `display_cwd_path` abbreviates to `~` (`App` passes its
/// cached `noriba_dirs::home_dir()`; tests pass a fixed path).
/// When expanded and the active local terminal has a list, also builds its
/// `SidebarListNode` and clamps its `scroll_y` back into `state.lists`.
fn build_sidebar_node(
    state: &mut AppState,
    rect: Rect,
    now: Instant,
    home: Option<&Path>,
) -> WidgetNode {
    let collapsed = state.sidebar_collapsed;
    let rail_tiles: Vec<RailTile> = state
        .projects
        .iter()
        .map(|project| {
            let mut waiting = 0;
            let mut errors = 0;
            let mut done = 0;
            for tid in state.terminal_rows(project.id) {
                if let Some(kind) = state.attention.get(&tid).and_then(Attention::wait_kind) {
                    match kind {
                        noriba_gallery::widgets::WaitKind::Permission
                        | noriba_gallery::widgets::WaitKind::Question
                        | noriba_gallery::widgets::WaitKind::Auth => waiting += 1,
                        noriba_gallery::widgets::WaitKind::Done => done += 1,
                        noriba_gallery::widgets::WaitKind::Error => errors += 1,
                    }
                }
                if state.unread_failures.contains_key(&tid)
                    && !matches!(
                        state.attention.get(&tid).and_then(Attention::wait_kind),
                        Some(noriba_gallery::widgets::WaitKind::Error)
                    )
                {
                    errors += 1;
                }
            }
            RailTile {
                name: project.name.clone(),
                active: state.active_project == Some(project.id),
                waiting,
                running: false,
                agent_idle: false,
                process: false,
                done,
                errors,
                appeal: false,
                // #375: `App::mark_peer_attention` sets it after the build.
                attention: false,
            }
        })
        .collect();

    let (mut current, mut elsewhere) = if collapsed {
        (Vec::new(), Vec::new())
    } else {
        (current_rows(state, home), elsewhere_rows(state, now))
    };
    let current_heading = active_project(state)
        .filter(|_| !current.is_empty())
        .map(|p| heading_text(&p.name, current.len()));
    let elsewhere_heading =
        (!elsewhere.is_empty()).then(|| heading_text("ELSEWHERE", elsewhere.len()));

    // #298: the active terminal's list, shown under the panel. A remote
    // terminal is never in `find_terminal`, so it never has one.
    let (list_meta, list_pane) = (!collapsed)
        .then_some(state.active_terminal)
        .flatten()
        // #446 prototype: unfolded pins take the pane from the terminal's list.
        .filter(|_| state.pins.collapsed || state.pins.open().next().is_none())
        .and_then(|tid| {
            let spec = state.find_terminal(tid)?;
            let list = state.lists.get(tid)?;
            if list.rows.is_empty() {
                return None;
            }
            let alive = spec.status == TerminalStatus::Alive;
            let labels: Vec<String> = list.rows.iter().map(|r| r.label.clone()).collect();
            let openable: Vec<bool> = list.rows.iter().map(|r| r.open.is_some()).collect();
            let mut heading = heading_text(list.title.as_deref().unwrap_or("LIST"), labels.len());
            let open_pins = state.pins.open().count();
            if open_pins > 0 {
                heading.push_str(&format!("  /  {}", heading_text("PINS", open_pins)));
            }
            let pane = GallerySidebarListPane::unplaced(heading, labels)
                .with_openable(&openable)
                .with_display_only(list.display_only)
                .with_scroll_y(list.scroll_y)
                .with_insert_enabled(alive);
            Some((
                Some((Some(tid), list.rev, alive, list.display_only, None)),
                Some(pane),
            ))
        })
        .or_else(|| (!collapsed).then(|| pins_pane(state)).flatten())
        .unwrap_or((None, None));

    let mut panel = GallerySidebarPanel::new(Rect::default());
    if let Some(heading) = &current_heading {
        panel = panel.with_current(placeholder_section(heading, current.len()));
    }
    if let Some(heading) = &elsewhere_heading {
        panel = panel.with_elsewhere(placeholder_section(heading, elsewhere.len()));
    }
    let mut sidebar = GallerySidebar::new(rect, collapsed).with_rail(
        GalleryProjectRail::new(Rect::default())
            .with_tiles(rail_tiles)
            .with_scroll_y(state.rail_scroll_y),
    );

    if let Some(pane) = list_pane {
        sidebar = sidebar.with_list(pane);
    }

    sidebar = sidebar.with_panel(panel.with_scroll_y(state.panel_scroll_y));

    if std::mem::take(&mut state.sidebar_reveal_pending) {
        if let Some(index) = state
            .projects
            .iter()
            .position(|p| state.active_project == Some(p.id))
        {
            sidebar.rail.scroll_y = sidebar.rail.scroll_to_show(index);
        }
        if let Some(panel) = sidebar.panel.as_mut()
            && let Some(index) = current.iter().position(|row| row.active)
        {
            panel.scroll_y = panel.scroll_to_show(SidebarPanelHit::Current(index));
        }
    }
    state.rail_scroll_y = sidebar.rail.scroll_y;
    if let Some(panel) = &sidebar.panel {
        state.panel_scroll_y = panel.scroll_y;
        for (i, row) in current.iter_mut().enumerate() {
            row.rect = panel
                .item_rect(SidebarPanelHit::Current(i))
                .unwrap_or_default();
        }
        for (i, row) in elsewhere.iter_mut().enumerate() {
            row.rect = panel
                .item_rect(SidebarPanelHit::Elsewhere(i))
                .unwrap_or_default();
        }
    }

    let tiles = state
        .projects
        .iter()
        .zip(&sidebar.rail.tiles)
        .enumerate()
        .map(|(i, (project, tile))| RailTileRow {
            pid: project.id,
            rect: sidebar.rail.tile_rect(i).unwrap_or_default(),
            name: tile.name.clone(),
            active: tile.active,
            waiting: tile.waiting,
            running: false,
            agent_idle: false,
            process: false,
            done: tile.done,
            errors: tile.errors,
            appeal: false,
            needs_attention: false,
        })
        .collect();

    let list = match (list_meta, sidebar.list) {
        (Some((tid, rev, alive, display_only, pins)), Some(pane)) => {
            match tid {
                Some(tid) => state.lists.set_scroll_y(tid, pane.scroll_y),
                None => state.pins.scroll_y = pane.scroll_y,
            }
            Some(SidebarListNode {
                tid,
                rev,
                heading: pane.heading,
                openable: pane.rows.iter().map(|r| r.openable).collect(),
                rows: pane.rows.into_iter().map(|r| r.label).collect(),
                scroll_y: pane.scroll_y,
                insert_enabled: alive,
                display_only,
                pins,
            })
        }
        _ => None,
    };

    WidgetNode::Sidebar {
        rect,
        collapsed,
        tiles,
        rail_scroll_y: sidebar.rail.scroll_y,
        current,
        elsewhere,
        panel_scroll_y: sidebar.panel.as_ref().map_or(0.0, |p| p.scroll_y),
        current_heading,
        current_attention: None,
        elsewhere_heading,
        drag: None,
        list,
    }
}

/// `(tid, rev, buttons enabled, display only, pins)` of the pane in the list slot.
type ListMeta = (Option<TerminalId>, u64, bool, bool, Option<bool>);

/// #446 prototype: the open pins of all projects, or their count when folded.
fn pins_pane(state: &AppState) -> Option<(Option<ListMeta>, Option<GallerySidebarListPane>)> {
    let pins = &state.pins;
    let count = pins.open().count();
    if count == 0 {
        return None;
    }
    let now = crate::state::pins::now_unix();
    let labels = if pins.collapsed {
        Vec::new()
    } else {
        pins.open()
            .map(|p| crate::state::pins::row_label(p, now))
            .collect()
    };
    let look = Some(pins.collapsed);
    let pane = GallerySidebarListPane::unplaced(heading_text("PINS", count), labels)
        .with_pins(look)
        .with_scroll_y(pins.scroll_y);
    Some((Some((None, pins.rev(), true, false, look)), Some(pane)))
}

/// A section with `n` rows: the panel's geometry depends only on the count.
fn placeholder_section(heading: &str, n: usize) -> PanelSection {
    PanelSection {
        heading: heading.to_string(),
        attention: false,
        items: (0..n)
            .map(|_| GalleryTerminalListItem::new(Rect::default(), ""))
            .collect(),
    }
}

/// The active project's rows (`terminal_rows`: local, then remote). The faint
/// text is the cwd path (`~`-abbreviated, elided from the left) for a local
/// terminal and `host · role` (or the host alone) for a remote one.
fn current_rows(state: &AppState, home: Option<&Path>) -> Vec<TerminalRow> {
    let Some(pid) = state.active_project else {
        return Vec::new();
    };
    state
        .terminal_rows(pid)
        .into_iter()
        .filter_map(|tid| {
            if let Some(spec) = state.find_terminal(tid) {
                let term_home = spec.home.as_deref().or(home);
                let cwd = spec
                    .cwd
                    .as_deref()
                    .map(|cwd| display_cwd_path(cwd, term_home));
                return Some(terminal_row(
                    state,
                    tid,
                    spec.display_name(),
                    cwd,
                    TruncateMode::Start,
                ));
            }
            let remote = state.remote.get(tid)?;
            let secondary = if remote.role.is_empty() {
                remote.host.clone()
            } else {
                format!("{} · {}", remote.host, remote.role)
            };
            Some(terminal_row(
                state,
                tid,
                remote.name.clone(),
                Some(secondary),
                TruncateMode::Middle,
            ))
        })
        .collect()
}

/// ELSEWHERE (spec §2.5): the notable terminals of the other projects in
/// urgency order, with their project's name and, while waiting, the wait age.
fn elsewhere_rows(state: &AppState, now: Instant) -> Vec<TerminalRow> {
    let mut notables = collect_notables(state);
    sort_notables(&mut notables);
    notables
        .into_iter()
        .filter_map(|notable| {
            let pid = state.project_of_any(notable.tid)?;
            let project = state.projects.iter().find(|p| p.id == pid)?;
            let name = state.display_name_of_any(notable.tid)?;
            let mut row = terminal_row(
                state,
                notable.tid,
                name,
                Some(project.name.clone()),
                TruncateMode::Middle,
            );
            row.trailing = notable
                .waiting_since
                .filter(|_| notable.kind == NotableKind::Waiting)
                .map(|since| age_text(now.saturating_duration_since(since)));
            Some(row)
        })
        .collect()
}

/// A panel row for `tid`, its flags from `state_badges` (running and the
/// messaging badge are filled in by `apply_session_badges`). The rect is set
/// once the panel has placed it.
fn terminal_row(
    state: &AppState,
    tid: TerminalId,
    name: String,
    secondary: Option<String>,
    secondary_truncate: TruncateMode,
) -> TerminalRow {
    let badges = state_badges(state, tid);
    TerminalRow {
        tid,
        rect: Rect::default(),
        name,
        secondary,
        secondary_truncate,
        trailing: None,
        active: state.active_terminal == Some(tid),
        has_unread_bell: badges.bell,
        has_unread_failure: badges.failed,
        is_dead: badges.dead,
        is_running: false,
        is_agent_idle: false,
        is_process: false,
        is_waiting: badges.attention.is_some(),
        attention: badges.attention,
        has_unseen_viewer: badges.viewer_unseen,
        messaging_badge: None,
        remote: state.remote.get(tid).map(remote_mark),
        appeal: false,
    }
}

/// #87: what marks a remote terminal (its host's OS, and a stale link).
fn remote_mark(remote: &RemoteTerminal) -> RemoteMark {
    RemoteMark {
        os: remote.os,
        stale: remote.link == LinkState::Stale,
    }
}

/// #87: a remote terminal's carousel card. Running is filled in by
/// `apply_session_badges`; bells, failures, viewers and messaging never apply.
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
        is_agent_idle: false,
        is_process: false,
        is_waiting: state.attention.contains_key(&remote.id),
        attention: state
            .attention
            .get(&remote.id)
            .and_then(Attention::wait_kind),
        has_unseen_viewer: false,
        messaging_badge: None,
        remote: Some(remote_mark(remote)),
        appeal: false,
    }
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
                is_agent_idle: false,
                is_process: false,
                is_waiting: state.attention.contains_key(&term.id),
                attention: state.attention.get(&term.id).and_then(Attention::wait_kind),
                has_unseen_viewer: state.viewer.has_unseen(term.id),
                messaging_badge: None,
                remote: None,
                appeal: false,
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
#[path = "build_sidebar_tests.rs"]
mod sidebar_tests;

#[cfg(test)]
#[path = "build_sidebar_list_tests.rs"]
mod sidebar_list_tests;

#[cfg(test)]
#[path = "build_tooltip_tests.rs"]
mod tooltip_tests;
