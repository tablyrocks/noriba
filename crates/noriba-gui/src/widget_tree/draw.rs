//! Draw walk for the P3 widget tree (spec §4.1). `walk_and_draw` iterates
//! `WidgetTree::nodes` in Z-order and dispatches each variant to the
//! matching `noriba-gallery` widget's own `draw` (or `draw_below_body` /
//! `draw_above_body` split, for the two nodes that host a live terminal
//! grid — see `main_terminal_container.rs` / `preview_card.rs`'s module
//! docs for why that split exists).
//!
//! Task 4 scaffold: built, unit-tested, but not yet called from
//! `App::render` — Task 5 does the cutover. `grid` is threaded through
//! every call site already so Task 5 only has to start passing `Some`.

use std::collections::HashMap;
use std::time::Instant;

use noriba_gallery::fonts::FontLoader;
use noriba_gallery::primitives::{
    BodyMdFontMetrics, DrawError, ElevationShadow, FocusRing, IconName, InteractionState,
    ModalButton, ModalButtonKind, Rect, RoundedRect, StrokeSpec, Text, TextAlign,
    TextField as GalleryTextField, pop_body_clip, push_body_clip,
};
use noriba_gallery::tokens::{Palette, Radius, Rgb, TextStyle};
use noriba_gallery::widgets::{
    IconButton, IconButtonSize, IconButtonVariant, MainTerminalContainer, ModalFrame,
    PreviewCard as GalleryPreviewCard, ProjectHeader, ProjectNode as GalleryProjectNode,
    ScaledTerminalRenderer, Sidebar, Splitter, TerminalListItem as GalleryTerminalListItem,
};
use noriba_render::GridPainter;
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ROUNDED_RECT, ID2D1DeviceContext, ID2D1RenderTarget,
};
use windows::core::Interface;

use crate::animation::AnimationState;
use crate::composition::CompositionState;
use crate::hit_test::HitTestMap;
use crate::session::Session;
use crate::shadows::PhaseShadows;
use crate::state::ids::{ProjectId, TerminalId};
use crate::widget_id::{NewTerminalShell, ToastActionKind, WidgetId};

use super::node::{
    ButtonView, ModalFormView, PreviewCardLayout, ProjectRow, TerminalRow, TerminalSettingsView,
    TextFieldView, ToastNodeView,
};
use super::{WidgetNode, WidgetTree};

/// The App-owned bundle a live terminal grid is painted from. `None` at
/// every call site until `App::render` has an active session to hand in
/// (Task 5); `walk_and_draw` falls back to each widget's own fake
/// backdrop when it is absent, exactly like the gallery bin does.
///
/// Holds every live session (not just the active one) as of Task 12:
/// `MainTerminalContainer` looks up its own `active_terminal` id and
/// every `PreviewCard` looks up its own `tid`, both against the same
/// map — a HashMap borrow rather than a lookup-closure because `App`
/// already owns exactly this map (`sessions: HashMap<TerminalId,
/// Session>`) and handing out a reference to it is simpler than
/// threading a `dyn Fn` through every draw call for the same data.
pub struct GridDrawContext<'a> {
    pub painter: &'a mut GridPainter,
    pub sessions: &'a HashMap<TerminalId, Session>,
    pub blink_visible: bool,
    pub composition: Option<&'a CompositionState>,
}

/// Walk `tree.nodes` back-to-front, drawing each one. `grid` is consumed
/// by whichever node currently hosts the active terminal
/// (`WidgetNode::MainTerminalContainer`); every other variant ignores it.
/// `hits` accumulates every hit-testable sub-rect as each node is drawn,
/// in the same back-to-front order — see `HitTestMap::query` for how that
/// order determines which widget wins on overlap.
///
/// `modal_active` gates which widgets land in `hits`: once a modal is on
/// top (spec §9.2), everything underneath the scrim must stop being
/// clickable, so background nodes push their hit-rects into a throwaway
/// map instead of `hits` while `modal_active` is `true`, and only
/// `WidgetId::ModalScrim` / `ModalTextField` / `ModalPrimaryButton` /
/// `ModalSecondaryButton` / `ModalDestructiveButton` are pushed into the
/// real one — the latter four sourced from `WidgetNode::Modal`'s
/// `form_view` (populated by `Modal::build_form_view`, Task 9).
#[allow(clippy::too_many_arguments)]
pub fn walk_and_draw(
    tree: &WidgetTree,
    ctx: &ID2D1DeviceContext,
    palette: &Palette,
    fonts: &FontLoader,
    shadows: &PhaseShadows,
    animations: &AnimationState,
    mut grid: Option<&mut GridDrawContext<'_>>,
    hits: &mut HitTestMap,
    modal_active: bool,
    bell_flash_alpha: Option<f32>,
) -> Result<(), DrawError> {
    let now = Instant::now();
    let mut background_hits = HitTestMap::new();
    for node in &tree.nodes {
        match node {
            WidgetNode::Sidebar { rect, project_rows } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                draw_sidebar(
                    ctx,
                    fonts,
                    palette,
                    shadows,
                    animations,
                    now,
                    target,
                    *rect,
                    project_rows,
                )?
            }
            WidgetNode::Splitter { rect } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                draw_splitter(ctx, palette, target, *rect)?
            }
            WidgetNode::ProjectHeaderBar {
                rect,
                pid,
                project_name,
                is_default,
            } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                draw_project_header_bar(
                    ctx,
                    fonts,
                    palette,
                    animations,
                    now,
                    target,
                    *rect,
                    *pid,
                    project_name.as_deref(),
                    *is_default,
                )?
            }
            WidgetNode::PreviewCarousel {
                rect,
                viewport_rect,
                prev_rect,
                next_rect,
                cards,
                prev_enabled,
                next_enabled,
            } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                draw_preview_carousel(
                    ctx,
                    fonts,
                    palette,
                    shadows,
                    animations,
                    now,
                    target,
                    grid.as_deref_mut(),
                    *rect,
                    *viewport_rect,
                    *prev_rect,
                    *next_rect,
                    cards,
                    *prev_enabled,
                    *next_enabled,
                )?
            }
            WidgetNode::MainTerminalContainer {
                rect,
                active_terminal,
                session_name,
            } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                draw_main_terminal_container(
                    ctx,
                    fonts,
                    palette,
                    shadows,
                    animations,
                    now,
                    target,
                    grid.as_deref_mut(),
                    *rect,
                    *active_terminal,
                    session_name.as_deref(),
                    bell_flash_alpha,
                )?
            }
            WidgetNode::Empty { rect } => draw_empty_state(ctx, palette, *rect)?,
            WidgetNode::Scrim {
                rect,
                opacity,
                close_on_click: _,
            } => {
                draw_scrim(ctx, *rect, *opacity)?;
                if modal_active {
                    hits.push(*rect, 0.0, WidgetId::ModalScrim);
                }
            }
            WidgetNode::Modal {
                rect,
                form_view,
                animation_alpha,
                // Scale is intentionally not applied: `Modal::build_form_view`
                // positions the text field / buttons against the
                // *unscaled* `rect` (see `Modal::frame_rect`), and
                // `TextField::draw` / the manual button draw below have
                // no transform hook of their own. Scaling only the
                // background would pull it out from under children that
                // never moved, so the ~4% Opening/Closing scale (spec
                // §9.2) is dropped in favour of a pure alpha fade — the
                // brief's own documented fallback when scale can't be
                // applied cleanly.
                animation_scale: _,
            } => {
                draw_modal(
                    ctx,
                    fonts,
                    palette,
                    &shadows.level2,
                    *rect,
                    form_view,
                    *animation_alpha,
                )?;
                if modal_active {
                    // Panel itself claims hit tests inside its rounded
                    // rect first, so clicks that miss every control below
                    // still land on `WidgetId::ModalFrame` (a no-op action)
                    // rather than falling through to the scrim and closing
                    // the modal. Individual controls are pushed after this
                    // entry and win on overlap via reverse-Z resolution.
                    hits.push(*rect, ModalFrame::CORNER_RADIUS_DIP, WidgetId::ModalFrame);
                    match form_view.as_ref() {
                        ModalFormView::NameEntry {
                            text_field_view,
                            buttons,
                            ..
                        } => {
                            hits.push(text_field_view.rect, 0.0, text_field_view.widget_id);
                            for button in buttons {
                                hits.push(
                                    button.rect,
                                    Radius::Default.px(button.rect.height),
                                    button.widget_id,
                                );
                            }
                        }
                        ModalFormView::Confirm { buttons, .. } => {
                            for button in buttons {
                                hits.push(
                                    button.rect,
                                    Radius::Default.px(button.rect.height),
                                    button.widget_id,
                                );
                            }
                        }
                        ModalFormView::ShellPicker {
                            shell_buttons,
                            cancel_button,
                            ..
                        } => {
                            for button in shell_buttons {
                                hits.push(
                                    button.rect,
                                    Radius::Default.px(button.rect.height),
                                    button.widget_id,
                                );
                            }
                            hits.push(
                                cancel_button.rect,
                                Radius::Default.px(cancel_button.rect.height),
                                cancel_button.widget_id,
                            );
                        }
                        ModalFormView::TerminalSettings(view) => {
                            hits.push(view.font_filter.rect, 0.0, view.font_filter.widget_id);
                            hits.push(view.font_size.rect, 0.0, view.font_size.widget_id);
                            hits.push(
                                view.size_minus_rect,
                                Radius::Sm.px(view.size_minus_rect.height),
                                WidgetId::TerminalSettingsFontSizeMinus,
                            );
                            hits.push(
                                view.size_plus_rect,
                                Radius::Sm.px(view.size_plus_rect.height),
                                WidgetId::TerminalSettingsFontSizePlus,
                            );
                            hits.push(
                                view.candidate_list_rect,
                                Radius::Sm.px(view.candidate_list_rect.height),
                                WidgetId::TerminalSettingsFontList,
                            );
                            for (rect, _, _, wid) in &view.candidate_rows {
                                hits.push(*rect, Radius::Sm.px(rect.height), *wid);
                            }
                            let scrollbar_hit_rect = Rect::new(
                                view.candidate_list_rect.right() - 16.0,
                                view.candidate_list_rect.y,
                                16.0,
                                view.candidate_list_rect.height,
                            );
                            hits.push(
                                scrollbar_hit_rect,
                                0.0,
                                WidgetId::TerminalSettingsFontScrollbar,
                            );
                            for (rect, _, _, _, wid) in &view.cursor_styles {
                                hits.push(*rect, Radius::Sm.px(rect.height), *wid);
                            }
                            hits.push(
                                view.cursor_blink.0,
                                Radius::Sm.px(view.cursor_blink.0.height),
                                view.cursor_blink.4,
                            );
                            hits.push(
                                view.scheme_list_rect,
                                Radius::Sm.px(view.scheme_list_rect.height),
                                WidgetId::TerminalSettingsColorSchemeList,
                            );
                            for (rect, _, _, _, wid) in &view.scheme_rows {
                                hits.push(*rect, Radius::Sm.px(rect.height), *wid);
                            }
                            let scheme_scrollbar_hit_rect = Rect::new(
                                view.scheme_list_rect.right() - 16.0,
                                view.scheme_list_rect.y,
                                16.0,
                                view.scheme_list_rect.height,
                            );
                            hits.push(
                                scheme_scrollbar_hit_rect,
                                0.0,
                                WidgetId::TerminalSettingsColorSchemeScrollbar,
                            );
                            hits.push(
                                view.wsl_dnd.0,
                                Radius::Sm.px(view.wsl_dnd.0.height),
                                view.wsl_dnd.4,
                            );
                            hits.push(
                                view.bell_mode.0,
                                Radius::Sm.px(view.bell_mode.0.height),
                                view.bell_mode.4,
                            );
                            hits.push(
                                view.cancel_button.rect,
                                Radius::Default.px(view.cancel_button.rect.height),
                                view.cancel_button.widget_id,
                            );
                            hits.push(
                                view.save_button.rect,
                                Radius::Default.px(view.save_button.rect.height),
                                view.save_button.widget_id,
                            );
                        }
                    }
                }
            }
            WidgetNode::ToastOverlay { toasts } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                draw_toast_overlay(ctx, fonts, palette, target, toasts)?;
            }
        }
    }
    Ok(())
}

fn draw_toast_overlay(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    hits: &mut HitTestMap,
    toasts: &[ToastNodeView],
) -> Result<(), DrawError> {
    for t in toasts {
        let toast_widget =
            noriba_gallery::widgets::ToastNotification::new(t.rect, &t.terminal_name, t.exit_code);
        toast_widget.draw(ctx, fonts, palette)?;
        hits.push(
            t.rect,
            Radius::Sm.px(t.rect.height),
            WidgetId::ToastCard(t.tid),
        );
        hits.push(
            toast_widget.reconnect_button_rect(),
            Radius::Xs.px(toast_widget.reconnect_button_rect().height),
            WidgetId::ToastAction(t.tid, ToastActionKind::Reconnect),
        );
        hits.push(
            toast_widget.delete_button_rect(),
            Radius::Xs.px(toast_widget.delete_button_rect().height),
            WidgetId::ToastAction(t.tid, ToastActionKind::Delete),
        );
        hits.push(
            toast_widget.dismiss_button_rect(),
            0.0,
            WidgetId::ToastAction(t.tid, ToastActionKind::Dismiss),
        );
    }
    Ok(())
}

/// A translucent mint wash over `rect`, scaled by `value` (0.0 = invisible,
/// 1.0 = the same 0.7-alpha wash `resolve_row_surface`/`resolve_fill` use
/// for a *discrete* `InteractionState::Hover` elsewhere in
/// `noriba-gallery`). Drawn as a top-layer pass in `noriba-gui` — rather
/// than threaded into each gallery widget's own `draw` — because none of
/// the P3 widgets carry a continuous hover value today; this keeps that
/// (larger) API change out of Task 13's scope while still giving every
/// hit-testable control the fade the mockup calls for. A no-op for
/// `value <= 0.0` so idle widgets pay nothing extra.
fn draw_hover_overlay(
    ctx: &ID2D1DeviceContext,
    palette: &Palette,
    rect: Rect,
    radius: Radius,
    value: f32,
) -> Result<(), DrawError> {
    if value <= 0.0 {
        return Ok(());
    }
    RoundedRect {
        rect,
        radius,
        fill: Some((palette.surface_mint_subtle, 0.7 * value.clamp(0.0, 1.0))),
        stroke: None,
    }
    .draw(ctx)
}

/// Rebuilds a `noriba_gallery::widgets::Sidebar` from the tree's
/// `ProjectRow`s and draws it. `Sidebar::draw` re-derives every child's
/// geometry from its own stacking logic (`positioned_node`) rather than
/// trusting the rects already computed onto `ProjectRow` — that is fine
/// here because both this function and `widget_tree::build::build_project_rows`
/// feed the same `Sidebar` stacking math, so the two stay pixel-identical.
#[allow(clippy::too_many_arguments)]
fn draw_sidebar(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    shadows: &PhaseShadows,
    animations: &AnimationState,
    now: Instant,
    hits: &mut HitTestMap,
    rect: Rect,
    project_rows: &[ProjectRow],
) -> Result<(), DrawError> {
    let nodes: Vec<GalleryProjectNode> = project_rows.iter().map(project_row_to_node).collect();
    let sidebar = Sidebar::new(rect).with_nodes(nodes);

    hits.push(rect, Radius::Default.px(rect.height), WidgetId::Sidebar);
    let header = sidebar.header();
    hits.push(header.rect, 0.0, WidgetId::SidebarHeader);
    let settings_button = header.settings_button().rect;
    hits.push(
        settings_button,
        Radius::Full.px(settings_button.height),
        WidgetId::SidebarSettingsButton,
    );
    let add_button = header.add_button().rect;
    hits.push(
        add_button,
        Radius::Full.px(add_button.height),
        WidgetId::NewProjectButton,
    );
    for (i, row) in project_rows.iter().enumerate() {
        hits.push(
            row.rect,
            GalleryProjectNode::ROW_RADIUS.px(row.rect.height),
            WidgetId::SidebarProject(row.pid),
        );
        if let Some(node) = sidebar.positioned_node(i) {
            hits.push(
                node.chevron_rect(),
                0.0,
                WidgetId::SidebarProjectChevron(row.pid),
            );
        }
        // Per-row rename/delete icons were removed in the 2026-09-17 spec
        // revision — those affordances live on `ProjectHeaderBar` now.
        if row.expanded {
            for terminal in &row.terminals {
                hits.push(
                    terminal.rect,
                    GalleryTerminalListItem::RADIUS.px(terminal.rect.height),
                    WidgetId::TerminalListItem(terminal.tid),
                );
            }
        }
    }

    sidebar.draw(ctx, fonts, palette, &shadows.level1)?;

    draw_hover_overlay(
        ctx,
        palette,
        settings_button,
        Radius::Full,
        animations.hover_value(WidgetId::SidebarSettingsButton, now),
    )?;
    draw_hover_overlay(
        ctx,
        palette,
        add_button,
        Radius::Full,
        animations.hover_value(WidgetId::NewProjectButton, now),
    )?;
    for row in project_rows {
        let hover_val = animations
            .hover_value(WidgetId::SidebarProject(row.pid), now)
            .max(animations.hover_value(WidgetId::SidebarProjectChevron(row.pid), now));
        draw_hover_overlay(
            ctx,
            palette,
            row.rect,
            GalleryProjectNode::ROW_RADIUS,
            hover_val,
        )?;
        if row.expanded {
            for terminal in &row.terminals {
                draw_hover_overlay(
                    ctx,
                    palette,
                    terminal.rect,
                    GalleryTerminalListItem::RADIUS,
                    animations.hover_value(WidgetId::TerminalListItem(terminal.tid), now),
                )?;
            }
        }
    }
    Ok(())
}

fn project_row_to_node(row: &ProjectRow) -> GalleryProjectNode {
    let items: Vec<GalleryTerminalListItem> =
        row.terminals.iter().map(terminal_row_to_item).collect();
    GalleryProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), row.name.clone())
        .with_expanded(row.expanded)
        .with_items(items)
}

fn terminal_row_to_item(row: &TerminalRow) -> GalleryTerminalListItem {
    use noriba_gallery::primitives::InteractionState;
    let state = if row.active {
        InteractionState::Active
    } else {
        InteractionState::Idle
    };
    GalleryTerminalListItem::new(Rect::new(0.0, 0.0, 0.0, 0.0), row.name.clone())
        .with_state(state)
        .with_unread_bell(row.has_unread_bell)
}

fn draw_splitter(
    ctx: &ID2D1DeviceContext,
    palette: &Palette,
    hits: &mut HitTestMap,
    rect: Rect,
) -> Result<(), DrawError> {
    hits.push(rect, 0.0, WidgetId::Splitter);
    Splitter::new(rect).draw(ctx, palette)
}

/// Left-to-right order in the header, mirroring
/// `noriba_gallery::widgets::ShellKind::ALL`.
const NEW_TERMINAL_SHELLS: [NewTerminalShell; 3] = [
    NewTerminalShell::Ps5,
    NewTerminalShell::Ps7,
    NewTerminalShell::Wsl,
];

#[allow(clippy::too_many_arguments)]
fn draw_project_header_bar(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    animations: &AnimationState,
    now: Instant,
    hits: &mut HitTestMap,
    rect: Rect,
    pid: Option<ProjectId>,
    project_name: Option<&str>,
    is_default: bool,
) -> Result<(), DrawError> {
    let header = ProjectHeader::new(rect, project_name.unwrap_or("")).with_default_flag(is_default);

    hits.push(rect, 0.0, WidgetId::ProjectHeader);
    let mut edit_button = None;
    let mut delete_button = None;
    if let Some(pid) = pid {
        if let Some(btn) = header.rename_button(fonts) {
            hits.push(
                btn.rect,
                Radius::Full.px(btn.rect.height),
                WidgetId::EditProjectButton(pid),
            );
            edit_button = Some((btn.rect, pid));
        }
        if let Some(btn) = header.delete_button(fonts) {
            hits.push(
                btn.rect,
                Radius::Full.px(btn.rect.height),
                WidgetId::DeleteProjectButton(pid),
            );
            delete_button = Some((btn.rect, pid));
        }
    }
    let mut shell_buttons: Vec<(Rect, NewTerminalShell)> = Vec::new();
    for (index, shell) in NEW_TERMINAL_SHELLS.iter().enumerate() {
        if let Some(btn) = header.shell_button(index, fonts) {
            hits.push(
                btn.rect,
                Radius::Full.px(btn.rect.height),
                WidgetId::NewTerminalButton(*shell),
            );
            shell_buttons.push((btn.rect, *shell));
        }
    }

    header.draw(ctx, fonts, palette)?;

    if let Some((rect, pid)) = edit_button {
        draw_hover_overlay(
            ctx,
            palette,
            rect,
            Radius::Full,
            animations.hover_value(WidgetId::EditProjectButton(pid), now),
        )?;
    }
    if let Some((rect, pid)) = delete_button {
        draw_hover_overlay(
            ctx,
            palette,
            rect,
            Radius::Full,
            animations.hover_value(WidgetId::DeleteProjectButton(pid), now),
        )?;
    }
    for (rect, shell) in shell_buttons {
        draw_hover_overlay(
            ctx,
            palette,
            rect,
            Radius::Full,
            animations.hover_value(WidgetId::NewTerminalButton(shell), now),
        )?;
    }
    Ok(())
}

/// Draws the nav buttons directly from `prev_rect` / `next_rect` /
/// `prev_enabled` / `next_enabled` (already resolved by
/// `widget_tree::build::build_preview_carousel` against the real card
/// count) rather than reconstructing a `noriba_gallery::widgets::PreviewCarousel`
/// here — that widget would need `main_rect` and `state.preview_scroll_offset`
/// to re-derive the exact same geometry `build.rs` already computed, and
/// two independent derivations of the same layout is exactly the kind of
/// drift this split is meant to avoid. Each visible card is drawn with
/// `PreviewCard::draw_below_body` → the real scaled grid (or the fake
/// backdrop when no session exists for `card.tid`, e.g. mid-close) →
/// `draw_above_body`, mirroring `draw_main_terminal_container`'s split.
#[allow(clippy::too_many_arguments)]
fn draw_preview_carousel(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    shadows: &PhaseShadows,
    animations: &AnimationState,
    now: Instant,
    hits: &mut HitTestMap,
    mut grid: Option<&mut GridDrawContext<'_>>,
    rect: Rect,
    viewport_rect: Rect,
    prev_rect: Rect,
    next_rect: Rect,
    cards: &[PreviewCardLayout],
    prev_enabled: bool,
    next_enabled: bool,
) -> Result<(), DrawError> {
    hits.push(rect, 0.0, WidgetId::PreviewCarousel);
    hits.push(
        prev_rect,
        Radius::Full.px(prev_rect.height),
        WidgetId::CarouselPrev,
    );
    hits.push(
        next_rect,
        Radius::Full.px(next_rect.height),
        WidgetId::CarouselNext,
    );
    for card in cards {
        hits.push(
            card.rect,
            Radius::Default.px(card.rect.height),
            WidgetId::PreviewCard(card.tid),
        );
        let close = GalleryPreviewCard::new(card.rect, card.name.clone())
            .close_button()
            .rect;
        hits.push(
            close,
            Radius::Full.px(close.height),
            WidgetId::CloseTerminalButton(card.tid),
        );
    }

    let nav_state = |enabled: bool| {
        if enabled {
            InteractionState::Idle
        } else {
            InteractionState::Disabled
        }
    };
    IconButton::new(prev_rect, IconName::ChevronLeft)
        .with_size(IconButtonSize::Sm)
        .with_variant(IconButtonVariant::Ghost)
        .with_state(nav_state(prev_enabled))
        .draw(ctx, fonts, palette)?;
    IconButton::new(next_rect, IconName::ChevronRight)
        .with_size(IconButtonSize::Sm)
        .with_variant(IconButtonVariant::Ghost)
        .with_state(nav_state(next_enabled))
        .draw(ctx, fonts, palette)?;
    if prev_enabled {
        draw_hover_overlay(
            ctx,
            palette,
            prev_rect,
            Radius::Full,
            animations.hover_value(WidgetId::CarouselPrev, now),
        )?;
    }
    if next_enabled {
        draw_hover_overlay(
            ctx,
            palette,
            next_rect,
            Radius::Full,
            animations.hover_value(WidgetId::CarouselNext, now),
        )?;
    }

    // Generous vertical clip so each card's Level 1 shadow isn't sheared
    // off at the top and bottom, matching the gallery widget's own
    // viewport clip.
    let clip = D2D_RECT_F {
        left: viewport_rect.x,
        top: viewport_rect.y - 24.0,
        right: viewport_rect.right(),
        bottom: viewport_rect.bottom() + 24.0,
    };
    unsafe { ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
    let mut result = Ok(());
    for card in cards {
        if card.rect.right() < viewport_rect.x || card.rect.x > viewport_rect.right() {
            continue;
        }
        result = draw_preview_card(
            ctx,
            fonts,
            palette,
            shadows,
            animations,
            now,
            grid.as_deref_mut(),
            card,
        );
        if result.is_err() {
            break;
        }
    }
    unsafe { ctx.PopAxisAlignedClip() };
    result
}

#[allow(clippy::too_many_arguments)]
fn draw_preview_card(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    shadows: &PhaseShadows,
    animations: &AnimationState,
    now: Instant,
    grid: Option<&mut GridDrawContext<'_>>,
    card: &PreviewCardLayout,
) -> Result<(), DrawError> {
    let state = if card.active {
        InteractionState::Active
    } else {
        InteractionState::Idle
    };
    let gradient_alpha = animations.gradient_value(card.tid, now);
    let widget = GalleryPreviewCard::new(card.rect, card.name.clone())
        .with_state(state)
        .with_gradient_alpha(gradient_alpha)
        .with_dead(card.is_dead)
        .with_unread_bell(card.has_unread_bell);

    widget.draw_below_body(ctx, fonts, palette, &shadows.level1)?;
    let painted = match grid {
        Some(grid) => paint_card_grid(ctx, grid, card.tid, widget.body_rect())?,
        None => false,
    };
    if !painted {
        widget.backdrop().draw(ctx, fonts, palette)?;
    }
    widget.draw_above_body(ctx, fonts, palette)?;

    draw_hover_overlay(
        ctx,
        palette,
        card.rect,
        GalleryPreviewCard::RADIUS,
        animations.hover_value(WidgetId::PreviewCard(card.tid), now),
    )?;
    let close = widget.close_button().rect;
    draw_hover_overlay(
        ctx,
        palette,
        close,
        Radius::Full,
        animations.hover_value(WidgetId::CloseTerminalButton(card.tid), now),
    )
}

/// A miniature of the session's live grid, shrunk to fit `body_rect`
/// exactly along its height — the same axis `PreviewCard::HEIGHT_PX` is
/// fixed on — via `ScaledTerminalRenderer`. Any resulting width mismatch
/// (the grid's native aspect vs. the card body's) is trimmed by
/// `ScaledTerminalRenderer::draw`'s own clip to `body_rect`, so this never
/// needs `main_rect` to hand: it derives the scale from the session's own
/// `rows` and the painter's cell metrics, matching the actual pixels the
/// active terminal renders at rather than re-deriving the aspect ratio
/// `build.rs`'s `card_width()` used to size the card. Returns `false`
/// (nothing painted) when `tid` has no live session — e.g. its terminal
/// closed the same frame — so the caller falls back to the fake backdrop.
///
/// Wrapped in a `push_body_clip` layer so the grid's per-cell background
/// `FillRectangle`s honour the card's rounded bottom corners; without
/// this the corner pixels would be square-painted over the card's
/// rounded fill from `PreviewCard::draw_below_body`.
fn paint_card_grid(
    ctx: &ID2D1DeviceContext,
    grid: &mut GridDrawContext<'_>,
    tid: TerminalId,
    body_rect: Rect,
) -> Result<bool, DrawError> {
    let Some(session) = grid.sessions.get(&tid) else {
        return Ok(false);
    };
    let (_, cell_h) = grid.painter.cell_size();
    let lines = session.rows();
    let native_h = lines as f32 * cell_h;
    if native_h <= 0.0 {
        return Ok(false);
    }
    let scale = (body_rect.height / native_h).max(0.01);
    let rows = session.visible_rows();
    let cols = session.cols();
    let radius_px = GalleryPreviewCard::RADIUS.px(body_rect.height);
    push_body_clip(ctx, body_rect, radius_px)?;
    let paint_result =
        ScaledTerminalRenderer::new(body_rect, scale).draw(ctx, grid.painter, &rows, cols, lines);
    pop_body_clip(ctx);
    paint_result?;
    Ok(true)
}

#[allow(clippy::too_many_arguments)]
fn draw_main_terminal_container(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    shadows: &PhaseShadows,
    animations: &AnimationState,
    now: Instant,
    hits: &mut HitTestMap,
    grid: Option<&mut GridDrawContext<'_>>,
    rect: Rect,
    active_terminal: Option<TerminalId>,
    session_name: Option<&str>,
    bell_flash_alpha: Option<f32>,
) -> Result<(), DrawError> {
    let container = MainTerminalContainer::new(rect, session_name.unwrap_or(""));

    hits.push(container.body_rect(), 0.0, WidgetId::MainTerminal);
    let close = container.close_button().rect;
    hits.push(
        close,
        Radius::Full.px(close.height),
        WidgetId::MainTerminalClose,
    );

    container.draw_below_body(ctx, fonts, palette, &shadows.terminal_glow)?;
    let painted = match (grid, active_terminal) {
        (Some(grid), Some(tid)) => paint_active_grid(ctx, grid, tid, container.body_rect())?,
        _ => false,
    };
    if !painted {
        container.backdrop().draw(ctx, fonts, palette)?;
    }

    if let Some(alpha) = bell_flash_alpha
        && alpha > 0.0
    {
        let rt: ID2D1RenderTarget = ctx
            .cast()
            .map_err(|e| DrawError::D2d(format!("cast ID2D1RenderTarget: {e}")))?;
        let brush = unsafe {
            rt.CreateSolidColorBrush(&to_d2d_color(Rgb::new(255, 255, 255), alpha), None)
                .map_err(|e| DrawError::D2d(format!("CreateSolidColorBrush visual bell: {e}")))?
        };
        let body = container.body_rect();
        let d2d_rect = D2D_RECT_F {
            left: body.x,
            top: body.y,
            right: body.right(),
            bottom: body.bottom(),
        };
        let radius_px = MainTerminalContainer::RADIUS.px(body.height);
        push_body_clip(ctx, body, radius_px)?;
        unsafe { ctx.FillRectangle(&d2d_rect, &brush) };
        pop_body_clip(ctx);
    }

    container.draw_above_body(ctx, fonts, palette)?;

    draw_hover_overlay(
        ctx,
        palette,
        close,
        Radius::Full,
        animations.hover_value(WidgetId::MainTerminalClose, now),
    )
}

/// The real terminal grid, painted into `body_rect`. Mirrors the
/// cursor-visibility / composition-overlay logic `App::render` uses today
/// for the pre-P3 fullscreen path — Task 5's cutover replaces that
/// duplicate with a call through here. Returns `false` (nothing painted)
/// when `tid` has no live session, so the caller falls back to the fake
/// backdrop.
///
/// Wrapped in a `push_body_clip` layer so the grid's per-cell background
/// `FillRectangle`s honour the container's rounded bottom corners; see
/// `paint_card_grid` for the sibling wrap and the mechanism.
fn paint_active_grid(
    ctx: &ID2D1DeviceContext,
    grid: &mut GridDrawContext<'_>,
    tid: TerminalId,
    body_rect: Rect,
) -> Result<bool, DrawError> {
    let Some(session) = grid.sessions.get(&tid) else {
        return Ok(false);
    };
    let rows = session.visible_rows();
    let cols = session.cols();
    let lines = session.rows();
    let selection = session.terminal().selection_screen_spans();
    let hide = session.is_scrolled()
        || !session.cursor_visible()
        || (session.cursor_blinking() && !grid.blink_visible);
    let cursor = if hide {
        None
    } else {
        session
            .terminal()
            .viewport_cursor()
            .map(|(col, row)| (col, row, session.cursor_style()))
    };
    let composition_overlay = grid.composition.as_ref().and_then(|state| {
        session.terminal().viewport_cursor().map(|(col, row)| {
            (
                state.text.as_str(),
                state.attrs.as_slice(),
                state.cursor_wchar,
                col,
                row,
            )
        })
    });
    let radius_px = MainTerminalContainer::RADIUS.px(body_rect.height);
    let (cw, ch) = grid.painter.cell_size();
    // Centre the grid inside body_rect's `grid_area` (body_rect shrunk
    // by `BODY_PADDING_PX` on every side) so it clears the card's
    // rounded bottom corners. The floor-rounding remainder is then
    // split evenly on all four sides of the padded area — the visible
    // gap between grid edge and body edge is BODY_PADDING_PX plus at
    // most half a cell.
    let pad = MainTerminalContainer::BODY_PADDING_PX;
    let area_x = body_rect.x + pad;
    let area_y = body_rect.y + pad;
    let area_w = (body_rect.width - pad * 2.0).max(0.0);
    let area_h = (body_rect.height - pad * 2.0).max(0.0);
    let grid_w = cols as f32 * cw;
    let grid_h = lines as f32 * ch;
    let grid_ox = area_x + ((area_w - grid_w) / 2.0).max(0.0);
    let grid_oy = area_y + ((area_h - grid_h) / 2.0).max(0.0);
    push_body_clip(ctx, body_rect, radius_px)?;
    let paint_result = grid
        .painter
        .paint(
            ctx,
            (grid_ox, grid_oy),
            &rows,
            cols,
            lines,
            cursor,
            &selection,
            composition_overlay,
        )
        .map_err(|e| DrawError::D2d(format!("grid paint: {e}")));
    pop_body_clip(ctx);
    paint_result?;
    Ok(true)
}

fn draw_empty_state(
    ctx: &ID2D1DeviceContext,
    palette: &Palette,
    rect: Rect,
) -> Result<(), DrawError> {
    use noriba_gallery::primitives::RoundedRect;
    // Placeholder chrome for "active project has no terminals" (spec
    // §4.1). No copy/CTA yet — Task 9 (NewTerminal) is what would make
    // this state reachable and worth designing further.
    RoundedRect {
        rect,
        radius: Radius::Default,
        fill: Some((palette.surface_card, 1.0)),
        stroke: None,
    }
    .draw(ctx)
}

fn to_d2d_color(rgb: Rgb, alpha: f32) -> D2D1_COLOR_F {
    let [r, g, b, a] = rgb.to_rgba_f32(alpha);
    D2D1_COLOR_F { r, g, b, a }
}

/// Full-viewport dim behind an open modal (spec §9.2): a flat black
/// fill at `0.4 * opacity`, `opacity` being `Modal::scrim_opacity`'s
/// wall-clock fade so the scrim and the modal above it fade in/out
/// together.
fn draw_scrim(ctx: &ID2D1DeviceContext, rect: Rect, opacity: f32) -> Result<(), DrawError> {
    let rt: ID2D1RenderTarget = ctx
        .cast()
        .map_err(|e| DrawError::D2d(format!("cast ID2D1RenderTarget: {e}")))?;
    let alpha = (0.4 * opacity).clamp(0.0, 1.0);
    let brush = unsafe {
        rt.CreateSolidColorBrush(&to_d2d_color(Rgb::new(0, 0, 0), alpha), None)
            .map_err(|e| DrawError::D2d(format!("CreateSolidColorBrush scrim: {e}")))?
    };
    let d2d_rect = D2D_RECT_F {
        left: rect.x,
        top: rect.y,
        right: rect.right(),
        bottom: rect.bottom(),
    };
    unsafe { ctx.FillRectangle(&d2d_rect, &brush) };
    Ok(())
}

fn modal_title(form_view: &ModalFormView) -> &str {
    match form_view {
        ModalFormView::NameEntry { title, .. } => title,
        ModalFormView::Confirm { title, .. } => title,
        ModalFormView::ShellPicker { title, .. } => title,
        ModalFormView::TerminalSettings(view) => &view.title,
    }
}

/// The topmost modal dialog (spec §9.2): background + shadow, title,
/// then either a name-entry text field or a confirm body, plus the
/// footer buttons either form carries. `alpha` is `Modal::scrim_opacity`
/// applied to the frame background and to every piece of drawn text;
/// see the call site in `walk_and_draw` for why the animation's ~4%
/// scale is not also applied here.
fn draw_modal(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    shadow: &ElevationShadow,
    rect: Rect,
    form_view: &ModalFormView,
    alpha: f32,
) -> Result<(), DrawError> {
    shadow.draw(ctx, rect)?;

    // `ModalFrame::CORNER_RADIUS_DIP` (12px) has no matching `Radius`
    // enum preset, so the background is filled directly rather than via
    // `RoundedRect`.
    let rt: ID2D1RenderTarget = ctx
        .cast()
        .map_err(|e| DrawError::D2d(format!("cast ID2D1RenderTarget: {e}")))?;
    let bg_rounded = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: rect.x,
            top: rect.y,
            right: rect.right(),
            bottom: rect.bottom(),
        },
        radiusX: ModalFrame::CORNER_RADIUS_DIP,
        radiusY: ModalFrame::CORNER_RADIUS_DIP,
    };
    let bg_brush = unsafe {
        rt.CreateSolidColorBrush(&to_d2d_color(palette.surface_card, alpha), None)
            .map_err(|e| DrawError::D2d(format!("CreateSolidColorBrush modal bg: {e}")))?
    };
    unsafe { ctx.FillRoundedRectangle(&bg_rounded, &bg_brush) };

    let frame = ModalFrame {
        rect,
        title: modal_title(form_view).to_string(),
    };
    let title_rect = frame.title_rect();
    Text::new(
        Rect::new(
            title_rect.x + ModalFrame::BODY_PADDING_DIP,
            title_rect.y + ModalFrame::TITLE_TOP_PADDING_DIP,
            (title_rect.width - ModalFrame::BODY_PADDING_DIP * 2.0).max(0.0),
            (title_rect.height - ModalFrame::TITLE_TOP_PADDING_DIP).max(0.0),
        ),
        frame.title.clone(),
        TextStyle::HeadlineSm,
        palette.on_surface,
    )
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    match form_view {
        ModalFormView::NameEntry {
            text_field_view,
            buttons,
            error_text,
            ..
        } => {
            draw_modal_text_field(ctx, fonts, palette, text_field_view)?;
            if let Some(msg) = error_text {
                draw_modal_field_error(ctx, fonts, palette, text_field_view, msg)?;
            }
            for button in buttons {
                draw_modal_button(ctx, fonts, palette, button)?;
            }
        }
        ModalFormView::Confirm {
            body_lines,
            buttons,
            ..
        } => {
            draw_modal_body_lines(ctx, fonts, palette, &frame, body_lines, alpha)?;
            for button in buttons {
                draw_modal_button(ctx, fonts, palette, button)?;
            }
        }
        ModalFormView::ShellPicker {
            prompt,
            shell_buttons,
            cancel_button,
            ..
        } => {
            draw_modal_body_lines(
                ctx,
                fonts,
                palette,
                &frame,
                std::slice::from_ref(prompt),
                alpha,
            )?;
            for button in shell_buttons {
                draw_modal_button(ctx, fonts, palette, button)?;
            }
            draw_modal_button(ctx, fonts, palette, cancel_button)?;
        }
        ModalFormView::TerminalSettings(view) => {
            draw_terminal_settings(ctx, fonts, palette, &frame, view, alpha)?;
        }
    }
    Ok(())
}

/// Draws the Terminal Settings modal dialog layout (v0.4.0, spec §3.3).
fn draw_terminal_settings(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    frame: &ModalFrame,
    view: &TerminalSettingsView,
    alpha: f32,
) -> Result<(), DrawError> {
    let rect = frame.rect;
    let x0 = rect.x + ModalFrame::BODY_PADDING_DIP;
    let body_w = rect.width - ModalFrame::BODY_PADDING_DIP * 2.0;

    // ── 1. Font Section ──
    let mut cur_y = rect.y + 46.0;
    Text::new(
        Rect::new(x0, cur_y + 2.0, 90.0, 16.0),
        "Font Family",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    // Current font badge
    RoundedRect {
        rect: view.font_badge_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_mint_subtle, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.primary_teal,
            alpha: 0.6,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;
    Text::new(
        Rect::new(
            view.font_badge_rect.x + 6.0,
            view.font_badge_rect.y + (view.font_badge_rect.height - 14.0) / 2.0,
            view.font_badge_rect.width - 12.0,
            14.0,
        ),
        view.selected_font.clone(),
        TextStyle::LabelSm,
        palette.primary_teal,
    )
    .with_align(TextAlign::Center)
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    Text::new(
        Rect::new(x0 + 320.0, cur_y + 2.0, 180.0, 16.0),
        "Size",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    // Search field
    draw_modal_text_field(ctx, fonts, palette, &view.font_filter)?;

    // Size field
    draw_modal_text_field(ctx, fonts, palette, &view.font_size)?;

    // Minus button
    RoundedRect {
        rect: view.size_minus_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;
    Text::new(
        Rect::new(
            view.size_minus_rect.x,
            view.size_minus_rect.y + (view.size_minus_rect.height - 16.0) / 2.0,
            view.size_minus_rect.width,
            16.0,
        ),
        "-",
        TextStyle::LabelMd,
        palette.on_surface,
    )
    .with_align(TextAlign::Center)
    .with_alpha(alpha)
    .draw(ctx, fonts)?;
    if view.size_minus_focused {
        FocusRing::new(view.size_minus_rect, Radius::Sm).draw(ctx, palette)?;
    }

    // Plus button
    RoundedRect {
        rect: view.size_plus_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;
    Text::new(
        Rect::new(
            view.size_plus_rect.x,
            view.size_plus_rect.y + (view.size_plus_rect.height - 16.0) / 2.0,
            view.size_plus_rect.width,
            16.0,
        ),
        "+",
        TextStyle::LabelMd,
        palette.on_surface,
    )
    .with_align(TextAlign::Center)
    .with_alpha(alpha)
    .draw(ctx, fonts)?;
    if view.size_plus_focused {
        FocusRing::new(view.size_plus_rect, Radius::Sm).draw(ctx, palette)?;
    }

    // Candidate list box
    RoundedRect {
        rect: view.candidate_list_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;

    for (row_rect, font_name, is_selected, _) in &view.candidate_rows {
        if *is_selected {
            RoundedRect {
                rect: *row_rect,
                radius: Radius::Sm,
                fill: Some((palette.surface_mint_subtle, 1.0)),
                stroke: None,
            }
            .draw(ctx)?;
        }
        let text_color = if *is_selected {
            palette.primary_teal
        } else {
            palette.on_surface
        };
        Text::new(
            Rect::new(
                row_rect.x + 8.0,
                row_rect.y + (row_rect.height - 16.0) / 2.0,
                row_rect.width - 16.0,
                16.0,
            ),
            font_name.clone(),
            TextStyle::LabelMd,
            text_color,
        )
        .with_alpha(alpha)
        .draw(ctx, fonts)?;
    }

    // Candidate scrollbar track and thumb
    RoundedRect {
        rect: view.scroll_track_rect,
        radius: Radius::Full,
        fill: Some((palette.canvas_bg, 1.0)),
        stroke: None,
    }
    .draw(ctx)?;

    RoundedRect {
        rect: view.scroll_thumb_rect,
        radius: Radius::Full,
        fill: Some((palette.on_surface_variant, 0.6)),
        stroke: None,
    }
    .draw(ctx)?;

    // ── 2. Cursor Section ──
    cur_y = rect.y + 208.0;
    Text::new(
        Rect::new(x0, cur_y, body_w, 16.0),
        "Cursor",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    for (btn_rect, label, is_active, is_focused, _) in &view.cursor_styles {
        let (fill, stroke, text_color) = if *is_active {
            (
                Some((palette.surface_mint_subtle, 1.0)),
                Some(StrokeSpec {
                    color: palette.primary_teal,
                    alpha: 1.0,
                    width_px: 1.5,
                }),
                palette.primary_teal,
            )
        } else {
            (
                Some((palette.surface_card, 1.0)),
                Some(StrokeSpec {
                    color: palette.outline_variant,
                    alpha: 1.0,
                    width_px: 1.0,
                }),
                palette.on_surface,
            )
        };
        RoundedRect {
            rect: *btn_rect,
            radius: Radius::Sm,
            fill,
            stroke,
        }
        .draw(ctx)?;
        Text::new(
            Rect::new(
                btn_rect.x,
                btn_rect.y + (btn_rect.height - 16.0) / 2.0,
                btn_rect.width,
                16.0,
            ),
            *label,
            TextStyle::LabelMd,
            text_color,
        )
        .with_align(TextAlign::Center)
        .with_alpha(alpha)
        .draw(ctx, fonts)?;
        if *is_focused {
            FocusRing::new(*btn_rect, Radius::Sm).draw(ctx, palette)?;
        }
    }

    // Cursor blink button
    let (blink_rect, blink_label, is_blinking, blink_focused, _) = &view.cursor_blink;
    let (fill, stroke, text_color) = if *is_blinking {
        (
            Some((palette.surface_mint_subtle, 1.0)),
            Some(StrokeSpec {
                color: palette.primary_teal,
                alpha: 1.0,
                width_px: 1.5,
            }),
            palette.primary_teal,
        )
    } else {
        (
            Some((palette.surface_card, 1.0)),
            Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
            palette.on_surface,
        )
    };
    RoundedRect {
        rect: *blink_rect,
        radius: Radius::Sm,
        fill,
        stroke,
    }
    .draw(ctx)?;
    Text::new(
        Rect::new(
            blink_rect.x,
            blink_rect.y + (blink_rect.height - 16.0) / 2.0,
            blink_rect.width,
            16.0,
        ),
        blink_label.clone(),
        TextStyle::LabelMd,
        text_color,
    )
    .with_align(TextAlign::Center)
    .with_alpha(alpha)
    .draw(ctx, fonts)?;
    if *blink_focused {
        FocusRing::new(*blink_rect, Radius::Sm).draw(ctx, palette)?;
    }

    // ── 3. Terminal Color Scheme Section ──
    cur_y = rect.y + 266.0;
    Text::new(
        Rect::new(x0, cur_y, body_w, 16.0),
        "Terminal Color Scheme",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    // Scheme list container
    RoundedRect {
        rect: view.scheme_list_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;

    for (row_rect, display_name, dots, is_selected, _) in &view.scheme_rows {
        if *is_selected {
            RoundedRect {
                rect: *row_rect,
                radius: Radius::Sm,
                fill: Some((palette.surface_mint_subtle, 1.0)),
                stroke: None,
            }
            .draw(ctx)?;
        }
        let text_color = if *is_selected {
            palette.primary_teal
        } else {
            palette.on_surface
        };

        // 3 preview dots
        let dot_diameter = 7.0;
        let dot_gap = 2.0;
        let dot_y = row_rect.y + (row_rect.height - dot_diameter) / 2.0;
        for (d, dot_rgb) in dots.iter().enumerate() {
            let dot_x = row_rect.x + 8.0 + d as f32 * (dot_diameter + dot_gap);
            let dot_rect = Rect::new(dot_x, dot_y, dot_diameter, dot_diameter);
            RoundedRect {
                rect: dot_rect,
                radius: Radius::Full,
                fill: Some((*dot_rgb, 1.0)),
                stroke: None,
            }
            .draw(ctx)?;
        }

        let text_x = row_rect.x + 38.0;
        let text_w = (row_rect.width - 42.0).max(0.0);
        Text::new(
            Rect::new(
                text_x,
                row_rect.y + (row_rect.height - 16.0) / 2.0,
                text_w,
                16.0,
            ),
            *display_name,
            TextStyle::LabelMd,
            text_color,
        )
        .with_alpha(alpha)
        .draw(ctx, fonts)?;
    }

    // Scheme scrollbar track & thumb
    RoundedRect {
        rect: view.scheme_scroll_track_rect,
        radius: Radius::Full,
        fill: Some((palette.canvas_bg, 1.0)),
        stroke: None,
    }
    .draw(ctx)?;

    RoundedRect {
        rect: view.scheme_scroll_thumb_rect,
        radius: Radius::Full,
        fill: Some((palette.on_surface_variant, 0.6)),
        stroke: None,
    }
    .draw(ctx)?;

    if view.scheme_list_focused {
        FocusRing::new(view.scheme_list_rect, Radius::Sm).draw(ctx, palette)?;
    }

    // Scheme palette preview box (right side)
    RoundedRect {
        rect: view.scheme_preview_box_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;

    Text::new(
        Rect::new(
            view.scheme_preview_box_rect.x + 8.0,
            view.scheme_preview_box_rect.y + 6.0,
            164.0,
            14.0,
        ),
        "Palette Preview (16 colors)",
        TextStyle::LabelSm,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    let chip_w = 17.0;
    let chip_h = 16.0;
    let chip_gap = 3.0;
    let chip_x0 = view.scheme_preview_box_rect.x + 10.0;
    let chip_y0 = view.scheme_preview_box_rect.y + 25.0;
    for i in 0..16 {
        let (row, col) = (i / 8, i % 8);
        let cx = chip_x0 + col as f32 * (chip_w + chip_gap);
        let cy = chip_y0 + row as f32 * (chip_h + chip_gap);
        RoundedRect {
            rect: Rect::new(cx, cy, chip_w, chip_h),
            radius: Radius::Sm,
            fill: Some((view.scheme_preview_palette[i], 1.0)),
            stroke: Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 0.5,
                width_px: 0.5,
            }),
        }
        .draw(ctx)?;
    }

    let sample_bg_rect = Rect::new(
        chip_x0,
        chip_y0 + 2.0 * (chip_h + chip_gap) + 4.0,
        157.0,
        18.0,
    );
    RoundedRect {
        rect: sample_bg_rect,
        radius: Radius::Sm,
        fill: Some((view.scheme_preview_bg, 1.0)),
        stroke: None,
    }
    .draw(ctx)?;
    Text::new(
        Rect::new(chip_x0 + 6.0, sample_bg_rect.y + 1.0, 145.0, 16.0),
        "noriba terminal",
        TextStyle::BodySm,
        view.scheme_preview_fg,
    )
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    // ── 4. Drag & Drop and Bell Notification Sections (2-column layout) ──
    cur_y = rect.y + 386.0;
    Text::new(
        Rect::new(x0, cur_y, 230.0, 16.0),
        "Drag & Drop",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    Text::new(
        Rect::new(x0 + 250.0, cur_y, 230.0, 16.0),
        "Bell Notification",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    let (wsl_rect, wsl_label, is_enabled, wsl_focused, _) = &view.wsl_dnd;
    let (fill, stroke, text_color) = if *is_enabled {
        (
            Some((palette.surface_mint_subtle, 1.0)),
            Some(StrokeSpec {
                color: palette.primary_teal,
                alpha: 1.0,
                width_px: 1.5,
            }),
            palette.primary_teal,
        )
    } else {
        (
            Some((palette.surface_card, 1.0)),
            Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
            palette.on_surface_variant,
        )
    };
    RoundedRect {
        rect: *wsl_rect,
        radius: Radius::Sm,
        fill,
        stroke,
    }
    .draw(ctx)?;
    Text::new(
        Rect::new(
            wsl_rect.x,
            wsl_rect.y + (wsl_rect.height - 16.0) / 2.0,
            wsl_rect.width,
            16.0,
        ),
        wsl_label.clone(),
        TextStyle::LabelMd,
        text_color,
    )
    .with_align(TextAlign::Center)
    .with_alpha(alpha)
    .draw(ctx, fonts)?;
    if *wsl_focused {
        FocusRing::new(*wsl_rect, Radius::Sm).draw(ctx, palette)?;
    }

    let (bell_rect, bell_label, is_bell_active, bell_focused, _) = &view.bell_mode;
    let (bell_fill, bell_stroke, bell_text_color) = if *is_bell_active {
        (
            Some((palette.surface_mint_subtle, 1.0)),
            Some(StrokeSpec {
                color: palette.primary_teal,
                alpha: 1.0,
                width_px: 1.5,
            }),
            palette.primary_teal,
        )
    } else {
        (
            Some((palette.surface_card, 1.0)),
            Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
            palette.on_surface_variant,
        )
    };
    RoundedRect {
        rect: *bell_rect,
        radius: Radius::Sm,
        fill: bell_fill,
        stroke: bell_stroke,
    }
    .draw(ctx)?;
    Text::new(
        Rect::new(
            bell_rect.x,
            bell_rect.y + (bell_rect.height - 16.0) / 2.0,
            bell_rect.width,
            16.0,
        ),
        bell_label.clone(),
        TextStyle::LabelMd,
        bell_text_color,
    )
    .with_align(TextAlign::Center)
    .with_alpha(alpha)
    .draw(ctx, fonts)?;
    if *bell_focused {
        FocusRing::new(*bell_rect, Radius::Sm).draw(ctx, palette)?;
    }

    // ── 5. Footer Buttons ──
    draw_modal_button(ctx, fonts, palette, &view.cancel_button)?;
    draw_modal_button(ctx, fonts, palette, &view.save_button)?;

    Ok(())
}

/// Draws a modal's name-entry field by rebuilding a throwaway
/// `noriba_gallery::primitives::TextField` from the render-time
/// `TextFieldView` snapshot and reusing its own `draw` — the two share
/// every field `TextField::draw` reads (`rect`/`text`/`cursor_pos`/
/// `selection`/`focused`/`placeholder`/`ime`). `TextField::draw` has no
/// alpha parameter, so this always paints at full opacity even while the
/// surrounding frame is still fading in — an acceptable trade-off given
/// the fade is ~140ms.
fn draw_modal_text_field(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    view: &TextFieldView,
) -> Result<(), DrawError> {
    let field = GalleryTextField {
        rect: view.rect,
        text: view.text.clone(),
        cursor_pos: view.cursor_pos,
        selection: view.selection.clone(),
        focused: view.focused,
        placeholder: view.placeholder.clone(),
        ime: view.ime.clone(),
        max_len: None,
        scroll_offset_dip: view.scroll_offset_dip,
    };
    let metrics = BodyMdFontMetrics(fonts);
    field.draw(ctx, fonts, palette, &metrics)?;
    if view.focused {
        FocusRing::new(view.rect, Radius::Sm).draw(ctx, palette)?;
    }
    Ok(())
}

/// Draws a name-conflict validation message below the modal's text
/// field (Manual QA finding B7) so a disabled Create/Save button has a
/// visible reason rather than just silently refusing to enable.
fn draw_modal_field_error(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    text_field_view: &TextFieldView,
    message: &str,
) -> Result<(), DrawError> {
    let line_h = TextStyle::BodyMd.line_height_px();
    Text::new(
        Rect::new(
            text_field_view.rect.x,
            text_field_view.rect.bottom() + 6.0,
            text_field_view.rect.width,
            line_h,
        ),
        message.to_string(),
        TextStyle::BodyMd,
        palette.danger,
    )
    .draw(ctx, fonts)?;
    Ok(())
}

/// Draws one modal footer button (spec §9.2 `ModalButton`) by rebuilding
/// a throwaway `noriba_gallery::primitives::ModalButton` from the
/// render-time `ButtonView` snapshot — mirrors `draw_modal_text_field`'s
/// approach. `ModalButton` has no `draw` of its own (Task 1 only gave it
/// `fill_color`/`text_color`/`hit_test`), so this composes `RoundedRect`
/// + `Text` directly instead.
fn draw_modal_button(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    button: &ButtonView,
) -> Result<(), DrawError> {
    let btn = ModalButton {
        rect: button.rect,
        label: button.label.clone(),
        kind: button.kind,
        enabled: button.enabled,
        focused: button.focused,
        interaction: if button.enabled {
            InteractionState::Idle
        } else {
            InteractionState::Disabled
        },
    };
    // Secondary buttons have no fill contrast against the modal
    // background (both are `surface_card`), so unlike Primary/Destructive
    // they need a stroke drawn unconditionally — not just when the
    // FocusRing happens to be covering the same button.
    let stroke = match btn.kind {
        ModalButtonKind::Secondary => Some(StrokeSpec {
            color: palette.primary_teal,
            alpha: 1.0,
            width_px: 2.0,
        }),
        ModalButtonKind::Primary | ModalButtonKind::Destructive => None,
    };
    RoundedRect {
        rect: btn.rect,
        radius: Radius::Sm,
        fill: Some((btn.fill_color(palette), if btn.enabled { 1.0 } else { 0.5 })),
        stroke,
    }
    .draw(ctx)?;

    let line_h = TextStyle::LabelLg.line_height_px();
    Text::new(
        Rect::new(
            btn.rect.x,
            btn.rect.y + (btn.rect.height - line_h) / 2.0,
            btn.rect.width,
            line_h,
        ),
        btn.label.clone(),
        TextStyle::LabelLg,
        btn.text_color(palette),
    )
    .with_align(TextAlign::Center)
    .draw(ctx, fonts)?;

    if btn.focused {
        FocusRing::new(btn.rect, Radius::Sm).draw(ctx, palette)?;
    }
    Ok(())
}

/// Draws a confirm modal's body copy (spec §9.2), one `Text` per line
/// starting just below the frame's title, inside its `body_rect`.
fn draw_modal_body_lines(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    frame: &ModalFrame,
    body_lines: &[String],
    alpha: f32,
) -> Result<(), DrawError> {
    let body = frame.body_rect();
    let line_h = TextStyle::BodyMd.line_height_px();
    let mut y = body.y + ModalFrame::BODY_PADDING_DIP;
    for line in body_lines {
        Text::new(
            Rect::new(
                body.x + ModalFrame::BODY_PADDING_DIP,
                y,
                (body.width - ModalFrame::BODY_PADDING_DIP * 2.0).max(0.0),
                line_h,
            ),
            line.clone(),
            TextStyle::BodyMd,
            palette.on_surface,
        )
        .with_alpha(alpha)
        .draw(ctx, fonts)?;
        y += line_h + 4.0;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ids::TerminalId;

    fn fixture_tree() -> WidgetTree {
        let root_rect = Rect::new(0.0, 0.0, 1200.0, 800.0);
        WidgetTree {
            root_rect,
            nodes: vec![
                WidgetNode::Sidebar {
                    rect: Rect::new(0.0, 0.0, 288.0, 800.0),
                    project_rows: vec![ProjectRow {
                        pid: crate::state::ids::ProjectId::new(),
                        rect: Rect::new(0.0, 52.0, 264.0, 32.0),
                        name: "General".into(),
                        terminal_count: 1,
                        expanded: true,
                        terminals: vec![TerminalRow {
                            tid: TerminalId::new(),
                            rect: Rect::new(0.0, 88.0, 240.0, 34.0),
                            name: "PowerShell".into(),
                            active: true,
                            has_unread_bell: false,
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
                },
                WidgetNode::Empty {
                    rect: Rect::new(294.0, 0.0, 906.0, 800.0),
                },
            ],
        }
    }

    /// `walk_and_draw` needs a live `ID2D1DeviceContext`, which unit tests
    /// cannot construct — so this test walks the fixture tree itself and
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
                | WidgetNode::ToastOverlay { .. } => {
                    unreachable!("fixture_tree does not emit Scrim/Modal/ToastOverlay nodes")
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
}
