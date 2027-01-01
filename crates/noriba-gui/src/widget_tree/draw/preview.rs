use super::*;
use crate::state::remote::badge_for_os;
use crate::widget_tree::node::PreviewDragNode;
use noriba_gallery::widgets::{BOUNCE_PERIOD, DotMotion, PreviewRow, SPIN_PERIOD};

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
pub(super) fn draw_preview_carousel(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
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
    row: &PreviewRow,
    drag: Option<&PreviewDragNode>,
    prev_enabled: bool,
    next_enabled: bool,
) {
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
        if card.remote.is_none() {
            let close = GalleryPreviewCard::new(card.rect, card.name.clone())
                .close_button()
                .rect;
            hits.push(
                close,
                Radius::Full.px(close.height),
                WidgetId::CloseTerminalButton(card.tid),
            );
        }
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
        .draw(canvas, fonts, palette);
    IconButton::new(next_rect, IconName::ChevronRight)
        .with_size(IconButtonSize::Sm)
        .with_variant(IconButtonVariant::Ghost)
        .with_state(nav_state(next_enabled))
        .draw(canvas, fonts, palette);
    if prev_enabled {
        draw_hover_overlay(
            canvas,
            palette,
            prev_rect,
            Radius::Full,
            animations.hover_value(WidgetId::CarouselPrev, now),
        );
    }
    if next_enabled {
        draw_hover_overlay(
            canvas,
            palette,
            next_rect,
            Radius::Full,
            animations.hover_value(WidgetId::CarouselNext, now),
        );
    }

    // The viewport clip has generous headroom so each card's Level 1
    // shadow and border stroke are not sheared off at the edges (#161),
    // matching the gallery widget's own viewport clip.
    let clip = Bounds {
        left: viewport_rect.x - GalleryPreviewCarousel::NAV_GAP_PX,
        top: viewport_rect.y - 24.0,
        right: viewport_rect.right() + GalleryPreviewCarousel::NAV_GAP_PX,
        bottom: viewport_rect.bottom() + 24.0,
    };
    canvas.push_clip(ClipShape::Rect {
        bounds: clip,
        antialiased: true,
    });
    for card in cards {
        if card.rect.right() < viewport_rect.x || card.rect.x > viewport_rect.right() {
            continue;
        }
        draw_preview_card(
            canvas,
            fonts,
            palette,
            shadows,
            animations,
            now,
            grid.as_deref_mut(),
            card,
        );
    }
    // #476: the floating card is no hit target; the drag owns the mouse.
    if let Some(drag) = drag {
        row.draw_drag_marks(canvas, palette, &drag.view);
        draw_preview_card(
            canvas, fonts, palette, shadows, animations, now, grid, &drag.card,
        );
    }
    canvas.pop_clip();
}

/// The badges a carousel card shows, shared by drawing and by the motion
/// scan (`tree_has_bounce` / `tree_has_spin`).
pub(crate) fn preview_card_badges(card: &PreviewCardLayout) -> TerminalBadges {
    TerminalBadges {
        running: card.is_running,
        agent_idle: card.is_agent_idle,
        process: card.is_process,
        attention: card.attention,
        bell: card.has_unread_bell,
        failed: card.has_unread_failure,
        dead: card.is_dead,
        viewer_unseen: card.has_unseen_viewer,
        messaging_badge: card.messaging_badge,
        remote: card.remote.map(|m| badge_for_os(m.os)),
        stale: card.remote.is_some_and(|m| m.stale),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_preview_card(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    shadows: &PhaseShadows,
    animations: &AnimationState,
    now: Instant,
    grid: Option<&mut GridDrawContext<'_>>,
    card: &PreviewCardLayout,
) {
    let state = if card.active {
        InteractionState::Active
    } else {
        InteractionState::Idle
    };
    let gradient_alpha = animations.gradient_value(card.tid, now);
    let badges = preview_card_badges(card);
    let widget = GalleryPreviewCard::new(card.rect, card.name.clone())
        .with_state(state)
        .with_gradient_alpha(gradient_alpha)
        .with_badges(badges)
        .with_closable(card.remote.is_none())
        // #158: the same bounce phase the sidebar rows use, only for an appealing
        // card; #272: the spin phase for every card (only a working agent uses it).
        .with_motion(DotMotion {
            bounce: (animations.sidebar_motion && card.appeal)
                .then(|| animations.motion_phase(now, BOUNCE_PERIOD)),
            spin: animations
                .sidebar_motion
                .then(|| animations.motion_phase(now, SPIN_PERIOD)),
        });

    widget.draw_below_body(canvas, fonts, palette, &shadows.level1);
    let painted = match grid {
        Some(grid) => paint_card_grid(canvas, grid, card.tid, widget.grid_area_rect()),
        None => false,
    };
    if !painted {
        widget.backdrop().draw(canvas, fonts, palette);
    }
    widget.draw_above_body(canvas, fonts, palette);

    draw_hover_overlay(
        canvas,
        palette,
        card.rect,
        GalleryPreviewCard::RADIUS,
        animations.hover_value(WidgetId::PreviewCard(card.tid), now),
    );
    if widget.is_closable() {
        let close = widget.close_button().rect;
        draw_hover_overlay(
            canvas,
            palette,
            close,
            Radius::Full,
            animations.hover_value(WidgetId::CloseTerminalButton(card.tid), now),
        )
    }
}

/// A miniature of the session's live grid, shrunk to fit `grid_area_rect`
/// exactly along its height — the same axis `PreviewCard::HEIGHT_PX` is
/// fixed on — via `ScaledTerminalRenderer`. Any resulting width mismatch
/// (the grid's native aspect vs. the card body's) is trimmed by
/// `ScaledTerminalRenderer::draw`'s own clip to `grid_area_rect`, so this
/// never needs `main_rect` to hand: it derives the scale from the
/// session's own `rows` and the painter's cell metrics, matching the
/// actual pixels the active terminal renders at rather than re-deriving
/// the aspect ratio `build.rs`'s `card_width()` used to size the card.
/// Returns `false` (nothing painted) when `tid` has no live session —
/// e.g. its terminal closed the same frame — so the caller falls back to
/// the fake backdrop.
///
/// `grid_area_rect` is `PreviewCard::body_rect()` shrunk from the top by
/// `OVERLAY_STRIP_HEIGHT_PX` while a status overlay (v0.4.6) is showing,
/// so the strip never covers terminal content; its bottom edge always
/// matches `body_rect`'s, so the rounded-corner math below stays correct.
///
/// Wrapped in a `ClipShape::BottomRounded` clip so the grid's per-cell background
/// `FillRectangle`s honour the card's rounded bottom corners; without
/// this the corner pixels would be square-painted over the card's
/// rounded fill from `PreviewCard::draw_below_body`.
///
/// v0.5.10: inside that clip the grid goes through
/// `Canvas::draw_cached_layer` with the card's request from
/// `GridDrawContext::preview_layers` (`App::plan_preview_cards`), so a
/// frame that does not refresh the card shows its kept image.
fn paint_card_grid(
    canvas: &mut dyn Canvas,
    grid: &mut GridDrawContext<'_>,
    tid: TerminalId,
    grid_area_rect: Rect,
) -> bool {
    let Some(session) = grid.sessions.get(&tid) else {
        // #87: a remote card is drawn directly (no cached layer).
        let Some(remote) = grid.remote.get(tid) else {
            return false;
        };
        canvas.push_clip(ClipShape::BottomRounded {
            bounds: Bounds::from(grid_area_rect),
            radius: GalleryPreviewCard::RADIUS.px(grid_area_rect.height),
        });
        let painted = super::remote::paint_remote_grid(canvas, grid, remote, grid_area_rect);
        canvas.pop_clip();
        return painted;
    };
    let (_, cell_h) = grid.painter.cell_size();
    let lines = session.rows();
    let native_h = lines as f32 * cell_h;
    if native_h <= 0.0 {
        return false;
    }
    let scale = (grid_area_rect.height / native_h).max(0.01);
    let rows = session.visible_rows();
    let cols = session.cols();
    let radius_px = GalleryPreviewCard::RADIUS.px(grid_area_rect.height);
    canvas.push_clip(ClipShape::BottomRounded {
        bounds: Bounds::from(grid_area_rect),
        radius: radius_px,
    });
    let renderer = ScaledTerminalRenderer::new(grid_area_rect, scale);
    let painter = &mut *grid.painter;
    let mut draw = |c: &mut dyn Canvas| renderer.draw(c, painter, &rows, cols, lines);
    // v0.5.10: the grid is drawn into (or shown from) the card's kept image;
    // the canvas sits at identity here, as `draw_cached_layer` requires.
    match grid.preview_layers.get(&tid) {
        Some(&req) => canvas.draw_cached_layer(req, Bounds::from(grid_area_rect), &mut draw),
        None => draw(canvas),
    }
    canvas.pop_clip();
    true
}
