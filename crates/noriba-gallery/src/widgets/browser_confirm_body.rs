//! #169: the body of the noriba-browser link confirmation, drawn once for both
//! the gallery sample and the app: the intro, the destination host as a
//! headline (subdomain dim, registrable domain emphasized, wrapped over as many
//! lines as it needs and never elided), then the whole URL dim in monospace.

use noriba_render::{Canvas, Rect};

use crate::primitives::{Text, TruncateMode};
use crate::text_layout::TextMeasure;
use crate::tokens::{Palette, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::ModalFrame;

/// What the link confirmation's body says.
pub struct BrowserConfirmBody<'a> {
    pub intro: &'a str,
    /// `(dim, strong)` per headline line (`target_wrap::wrap_host`).
    pub host: &'a [(String, String)],
    pub url_lines: &'a [String],
}

/// Draws the link confirmation's body inside `body` (the frame's body rect).
pub fn draw_browser_confirm_body(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    body: Rect,
    content: &BrowserConfirmBody<'_>,
    alpha: f32,
) {
    let BrowserConfirmBody {
        intro,
        host,
        url_lines,
    } = *content;
    let x = body.x + ModalFrame::BODY_PADDING_DIP;
    let w = (body.width - ModalFrame::BODY_PADDING_DIP * 2.0).max(0.0);
    let mut y = body.y + ModalFrame::BODY_PADDING_DIP;
    let line_h = TextStyle::BodyMd.line_height_px();
    Text::new(
        Rect::new(x, y, w, line_h),
        intro,
        TextStyle::BodyMd,
        palette.on_surface,
    )
    .with_alpha(alpha)
    .draw(canvas, fonts);
    y += line_h + 4.0;
    let host_style = TextStyle::HeadlineSm;
    let host_h = host_style.line_height_px();
    for (dim, strong) in host {
        let mut hx = x;
        for (piece, color) in [(dim, palette.outline), (strong, palette.on_surface)] {
            if piece.is_empty() {
                continue;
            }
            let pw = fonts.measure(host_style, piece) + 1.0;
            // Clipped to the body: a line is wrapped to fit, so this only
            // guards a font that measures wider.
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
