//! #375: the Edit project modal's "Other PCs" list (spec 5.9). Every position comes from `PeerListView`, built to
//! match the gallery mockup (`noriba-gallery` `edit_project.rs`), whose look this draws.

use super::settings_network::tone_color;
use super::*;
use crate::widget_tree::node::{PeerListView, PeerRowView};

/// Width of the state column, DIP.
const STATE_W: f32 = 190.0;

/// Draws the heading, the frame, the empty text or the visible rows, and the scrollbar.
pub(super) fn draw_project_peers(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    view: &PeerListView,
    alpha: f32,
) {
    Text::new(
        view.heading_rect,
        "Other PCs",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(canvas, fonts);
    let list = view.list_rect;
    RoundedRect {
        rect: list,
        radius: Radius::Sm,
        fill: Some((palette.surface, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(canvas);
    for (i, line) in view.empty_lines.iter().enumerate() {
        Text::new(
            Rect::new(
                list.x + 12.0,
                list.y + 12.0 + i as f32 * 20.0,
                list.width - 24.0,
                18.0,
            ),
            *line,
            TextStyle::BodyMd,
            palette.on_surface_variant,
        )
        .with_alpha(0.8 * alpha)
        .draw(canvas, fonts);
    }
    for row in &view.rows {
        draw_row(canvas, fonts, palette, view, row, alpha);
    }
    if view.scrollable {
        RoundedRect {
            rect: view.scroll_track_rect,
            radius: Radius::Full,
            fill: Some((palette.canvas, 1.0)),
            stroke: None,
        }
        .draw(canvas);
        RoundedRect {
            rect: view.scroll_thumb_rect,
            radius: Radius::Full,
            fill: Some((palette.on_surface_variant, 0.6)),
            stroke: None,
        }
        .draw(canvas);
    }
    if view.focused {
        FocusRing::new(list, Radius::Sm).draw(canvas, palette);
    }
}

/// One row: the name with how the PC was found under it, the state right-aligned with its reason under it.
fn draw_row(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    view: &PeerListView,
    row: &PeerRowView,
    alpha: f32,
) {
    if row.selected {
        RoundedRect {
            rect: row.rect,
            radius: Radius::Sm,
            fill: Some((palette.surface_subtle, 1.0)),
            stroke: None,
        }
        .draw(canvas);
    }
    // The scrollbar takes the right edge: the state column ends before it.
    let gutter = if view.scrollable { 10.0 } else { 0.0 };
    let x = view.list_rect.x + 10.0;
    let top = row.rect.y;
    let state_x = view.list_rect.right() - 10.0 - gutter - STATE_W;
    let name_alpha = if row.dim { 0.6 } else { 1.0 };
    Text::new(
        Rect::new(x, top + 3.0, state_x - x - 4.0, 18.0),
        row.name.clone(),
        TextStyle::BodyMd,
        palette.on_surface,
    )
    .with_alpha(name_alpha * alpha)
    .draw(canvas, fonts);
    Text::new(
        Rect::new(x, top + 20.0, state_x - x - 4.0, 14.0),
        row.found_via,
        TextStyle::BodySm,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(canvas, fonts);
    let (state_color, state_alpha) = tone_color(palette, row.tone);
    Text::new(
        Rect::new(state_x, top + 3.0, STATE_W, 18.0),
        row.state.clone(),
        TextStyle::LabelMd,
        state_color,
    )
    .with_alpha(state_alpha * alpha)
    .with_align(TextAlign::Trailing)
    .draw(canvas, fonts);
    if let Some(reason) = &row.reason {
        // Wider than the state column: the reason sits on the row's second line, past the short "via" text.
        Text::new(
            Rect::new(state_x - 60.0, top + 20.0, STATE_W + 60.0, 14.0),
            reason.clone(),
            TextStyle::BodySm,
            palette.on_surface_variant,
        )
        .with_alpha(0.6 * alpha)
        .with_align(TextAlign::Trailing)
        .draw(canvas, fonts);
    }
}
