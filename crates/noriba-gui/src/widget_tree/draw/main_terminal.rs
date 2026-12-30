use super::*;
use crate::shortcut::ShortcutScheme;
use noriba_gallery::widgets::{PreviewsButton, ProjectHeader, SPIN_PERIOD};
use noriba_render::grid::CompositionView;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_main_terminal_container(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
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
    header_action: HeaderAction,
    reply_open: bool,
    previews_button: Option<PreviewsButton>,
    held: Option<usize>,
) {
    let container = MainTerminalContainer::new(rect, session_name.unwrap_or(""))
        .with_status_label(status_label)
        // #272: the header's working dot spins (it never bounces).
        .with_spin(
            animations
                .sidebar_motion
                .then(|| animations.motion_phase(now, SPIN_PERIOD)),
        )
        .with_header_action(header_action)
        .with_reply_open(reply_open)
        .with_previews_button(previews_button)
        .with_previews_label(previews_label(previews_button))
        .with_held(held);

    hits.push(container.body_rect(), 0.0, WidgetId::MainTerminal);
    let close = container.close_button().rect;
    let reply = container.reply_button().rect;
    match (header_action, active_terminal) {
        (HeaderAction::Close, _) => hits.push(
            close,
            Radius::Full.px(close.height),
            WidgetId::MainTerminalClose,
        ),
        (HeaderAction::Reply, Some(tid)) => hits.push(
            reply,
            Radius::Full.px(reply.height),
            WidgetId::RemoteInputButton(tid),
        ),
        (HeaderAction::Recover, Some(tid)) => {
            let rec = container.dead_reconnect_button().rect;
            hits.push(
                rec,
                Radius::Full.px(rec.height),
                WidgetId::HeaderReconnectButton(tid),
            );
            let cl = container.dead_close_button().rect;
            hits.push(
                cl,
                Radius::Full.px(cl.height),
                WidgetId::HeaderCloseTerminalButton(tid),
            );
        }
        _ => {}
    }
    // #438: `None` unless deliveries are held. The hourglass is a hit without an action.
    let deliver = container.deliver_button().map(|b| b.rect);
    if let (Some(r), Some(icon), Some(tid)) = (deliver, container.held_icon_rect(), active_terminal)
    {
        hits.push(
            r,
            Radius::Full.px(r.height),
            WidgetId::HeaderDeliverButton(tid),
        );
        hits.push(icon, 0.0, WidgetId::HeaderHeldIcon(tid));
    }
    let previews = container.previews_button().map(|b| b.rect);
    if let Some(r) = previews {
        hits.push(r, Radius::Full.px(r.height), WidgetId::MainTerminalPreviews);
    }

    container.draw_below_body(canvas, fonts, palette, &shadows.terminal_glow);
    let painted = match (grid, active_terminal) {
        (Some(grid), Some(tid)) => paint_active_grid(canvas, grid, tid, container.body_rect()),
        _ => false,
    };
    if !painted {
        container.backdrop().draw(canvas, fonts, palette);
    }

    if let Some(alpha) = bell_flash_alpha
        && alpha > 0.0
    {
        let color = to_color(palette.bell_flash, alpha);
        let body = container.body_rect();
        let radius_px = MainTerminalContainer::RADIUS.px(body.height);
        canvas.push_clip(ClipShape::BottomRounded {
            bounds: Bounds::from(body),
            radius: radius_px,
        });
        canvas.fill_rect(Bounds::from(body), color);
        canvas.pop_clip();
    }

    container.draw_above_body(canvas, fonts, palette);

    match (header_action, active_terminal) {
        (HeaderAction::Close, _) => draw_hover_overlay(
            canvas,
            palette,
            close,
            Radius::Full,
            animations.hover_value(WidgetId::MainTerminalClose, now),
        ),
        (HeaderAction::Reply, Some(tid)) => draw_hover_overlay(
            canvas,
            palette,
            reply,
            Radius::Full,
            animations.hover_value(WidgetId::RemoteInputButton(tid), now),
        ),
        (HeaderAction::Recover, Some(tid)) => {
            for (r, id) in [
                (
                    container.dead_reconnect_button().rect,
                    WidgetId::HeaderReconnectButton(tid),
                ),
                (
                    container.dead_close_button().rect,
                    WidgetId::HeaderCloseTerminalButton(tid),
                ),
            ] {
                draw_hover_overlay(
                    canvas,
                    palette,
                    r,
                    Radius::Full,
                    animations.hover_value(id, now),
                );
            }
        }
        _ => {}
    }
    if let (Some(r), Some(tid)) = (deliver, active_terminal) {
        draw_hover_overlay(
            canvas,
            palette,
            r,
            Radius::Full,
            animations.hover_value(WidgetId::HeaderDeliverButton(tid), now),
        );
    }
    if let Some(r) = previews {
        draw_hover_overlay(
            canvas,
            palette,
            r,
            Radius::Full,
            animations.hover_value(WidgetId::MainTerminalPreviews, now),
        );
    }
}

/// #241: the New Terminal button's tooltip, naming the platform's shortcut
/// (`ProjectHeader::NEW_TERMINAL_LABEL` is the Windows one).
pub(crate) fn new_terminal_label(scheme: ShortcutScheme) -> &'static str {
    match scheme {
        ShortcutScheme::Mac => "New Terminal (⌘T)",
        ShortcutScheme::Windows => ProjectHeader::NEW_TERMINAL_LABEL,
    }
}

/// #139: the previews button's tooltip, naming the platform's shortcut.
pub(crate) fn previews_label(button: Option<PreviewsButton>) -> &'static str {
    let mac = ShortcutScheme::current() == ShortcutScheme::Mac;
    match (button, mac) {
        (Some(PreviewsButton::Show), true) => "Show previews (⌘P)",
        (Some(PreviewsButton::Show), false) => "Show previews (Ctrl+Shift+P)",
        (_, true) => "Hide previews (⌘P)",
        (_, false) => "Hide previews (Ctrl+Shift+P)",
    }
}

/// The real terminal grid, painted into `body_rect`. Mirrors the
/// cursor-visibility / composition-overlay logic `App::render` uses today
/// for the pre-P3 fullscreen path — Task 5's cutover replaces that
/// duplicate with a call through here. Returns `false` (nothing painted)
/// when `tid` has no live session, so the caller falls back to the fake
/// backdrop.
///
/// Wrapped in a `ClipShape::BottomRounded` clip so the grid's per-cell background
/// `FillRectangle`s honour the container's rounded bottom corners; see
/// `paint_card_grid` for the sibling wrap and the mechanism.
fn paint_active_grid(
    canvas: &mut dyn Canvas,
    grid: &mut GridDrawContext<'_>,
    tid: TerminalId,
    body_rect: Rect,
) -> bool {
    let Some(session) = grid.sessions.get(&tid) else {
        return paint_remote_active(canvas, grid, tid, body_rect);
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
        session
            .terminal()
            .viewport_cursor()
            .map(|(col, row)| CompositionView {
                text: state.text.as_str(),
                attrs: state.attrs.as_slice(),
                clauses: state.clauses.as_slice(),
                cursor_wchar: state.cursor_wchar,
                col,
                row,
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
    canvas.push_clip(ClipShape::BottomRounded {
        bounds: Bounds::from(body_rect),
        radius: radius_px,
    });
    grid.painter.paint(
        canvas,
        (grid_ox, grid_oy),
        &rows,
        cols,
        lines,
        cursor,
        grid.window_focused,
        &selection,
        composition_overlay,
        grid.link_underline,
    );
    canvas.pop_clip();
    true
}

/// #87: the active terminal is a remote one. Same padded area and rounded
/// bottom clip as the local grid, but top-left aligned (no centring: a
/// remote screen keeps the peer's own size when it fits).
fn paint_remote_active(
    canvas: &mut dyn Canvas,
    grid: &mut GridDrawContext<'_>,
    tid: TerminalId,
    body_rect: Rect,
) -> bool {
    let Some(remote) = grid.remote.get(tid) else {
        return false;
    };
    let pad = MainTerminalContainer::BODY_PADDING_PX;
    let area = Rect::new(
        body_rect.x + pad,
        body_rect.y + pad,
        (body_rect.width - pad * 2.0).max(0.0),
        (body_rect.height - pad * 2.0).max(0.0),
    );
    canvas.push_clip(ClipShape::BottomRounded {
        bounds: Bounds::from(body_rect),
        radius: MainTerminalContainer::RADIUS.px(body_rect.height),
    });
    let painted = super::remote::paint_remote_grid(canvas, grid, remote, area);
    canvas.pop_clip();
    painted
}

pub(super) fn draw_empty_state(canvas: &mut dyn Canvas, palette: &Palette, rect: Rect) {
    use noriba_gallery::primitives::RoundedRect;
    // Placeholder chrome for "active project has no terminals" (spec
    // §4.1). No copy/CTA yet — Task 9 (NewTerminal) is what would make
    // this state reachable and worth designing further.
    RoundedRect {
        rect,
        radius: Radius::Default,
        fill: Some((palette.surface, 1.0)),
        stroke: None,
    }
    .draw(canvas);
}
