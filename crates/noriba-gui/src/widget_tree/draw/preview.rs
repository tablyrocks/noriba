use super::*;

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
    let badges = TerminalBadges {
        spinner: card.is_running,
        bell: card.has_unread_bell,
        failed: card.has_unread_failure,
        dead: card.is_dead,
    };
    let widget = GalleryPreviewCard::new(card.rect, card.name.clone())
        .with_state(state)
        .with_gradient_alpha(gradient_alpha)
        .with_badges(badges)
        .with_status_overlay(card.status_overlay.clone())
        .with_spinner_phase(card.spinner_phase);

    widget.draw_below_body(ctx, fonts, palette, &shadows.level1)?;
    let painted = match grid {
        Some(grid) => paint_card_grid(ctx, grid, card.tid, widget.grid_area_rect())?,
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
/// Wrapped in a `push_body_clip` layer so the grid's per-cell background
/// `FillRectangle`s honour the card's rounded bottom corners; without
/// this the corner pixels would be square-painted over the card's
/// rounded fill from `PreviewCard::draw_below_body`.
fn paint_card_grid(
    ctx: &ID2D1DeviceContext,
    grid: &mut GridDrawContext<'_>,
    tid: TerminalId,
    grid_area_rect: Rect,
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
    let scale = (grid_area_rect.height / native_h).max(0.01);
    let rows = session.visible_rows();
    let cols = session.cols();
    let radius_px = GalleryPreviewCard::RADIUS.px(grid_area_rect.height);
    push_body_clip(ctx, grid_area_rect, radius_px)?;
    let paint_result = ScaledTerminalRenderer::new(grid_area_rect, scale).draw(
        ctx,
        grid.painter,
        &rows,
        cols,
        lines,
    );
    pop_body_clip(ctx);
    paint_result?;
    Ok(true)
}
