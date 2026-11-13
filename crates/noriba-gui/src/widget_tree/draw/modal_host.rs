//! #169: the body of the noriba-browser link confirmation, laid out like the
//! approved gallery sample (`noriba-gallery` modal_sections): the intro, the
//! destination host as a headline (subdomain dim, registrable domain
//! emphasized, wrapped over as many lines as it needs and never elided), then
//! the whole URL dim in monospace.

use noriba_gallery::primitives::{Text, TruncateMode};
use noriba_gallery::text_layout::TextMeasure;

use super::*;
use crate::widget_tree::node::HostLineView;

/// Draws `body_lines[0]` (the intro), the `host` headline, then the remaining
/// body lines (the URL) in monospace, inside the frame's body.
pub(super) fn draw_modal_body_with_host(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    frame: &ModalFrame,
    body_lines: &[String],
    host: &[HostLineView],
    alpha: f32,
) {
    let body = frame.body_rect();
    let x = body.x + ModalFrame::BODY_PADDING_DIP;
    let w = (body.width - ModalFrame::BODY_PADDING_DIP * 2.0).max(0.0);
    let mut y = body.y + ModalFrame::BODY_PADDING_DIP;
    let line_h = TextStyle::BodyMd.line_height_px();
    let (intro, url_lines) = body_lines
        .split_first()
        .map_or((None, &[][..]), |(a, b)| (Some(a), b));
    if let Some(intro) = intro {
        Text::new(
            Rect::new(x, y, w, line_h),
            intro.clone(),
            TextStyle::BodyMd,
            palette.on_surface,
        )
        .with_alpha(alpha)
        .draw(canvas, fonts);
        y += line_h + 4.0;
    }
    let host_style = TextStyle::HeadlineSm;
    let host_h = host_style.line_height_px();
    for line in host {
        let mut hx = x;
        for (piece, color) in [
            (&line.dim, palette.outline),
            (&line.strong, palette.on_surface),
        ] {
            if piece.is_empty() {
                continue;
            }
            let pw = fonts.measure(host_style, piece) + 1.0;
            // Never wider than what is left of the body: a line is wrapped
            // to fit, so this only guards a font that measures wider.
            let clipped = pw.min((x + w - hx).max(0.0));
            Text::new(
                Rect::new(hx, y, clipped, host_h),
                piece.clone(),
                host_style,
                color,
            )
            .with_truncate(TruncateMode::None)
            .with_alpha(alpha)
            .draw(canvas, fonts);
            hx += pw - 1.0;
        }
        y += host_h;
    }
    y += 8.0;
    let mono_h = TextStyle::CodeBody.line_height_px();
    for line in url_lines {
        Text::new(
            Rect::new(x, y, w, mono_h),
            line.clone(),
            TextStyle::CodeBody,
            palette.on_surface_variant,
        )
        .with_alpha(alpha)
        .draw(canvas, fonts);
        y += mono_h + 4.0;
    }
}
