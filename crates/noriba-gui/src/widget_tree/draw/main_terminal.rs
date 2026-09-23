use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_main_terminal_container(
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
    status_label: Option<StatusLabel>,
) -> Result<(), DrawError> {
    let container = MainTerminalContainer::new(rect, session_name.unwrap_or(""))
        .with_status_label(status_label);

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
            grid.window_focused,
            &selection,
            composition_overlay,
        )
        .map_err(|e| DrawError::D2d(format!("grid paint: {e}")));
    pop_body_clip(ctx);
    paint_result?;
    Ok(true)
}

pub(super) fn draw_empty_state(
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
