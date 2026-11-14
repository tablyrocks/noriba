//! #169: the body of the noriba-browser link confirmation. The drawing is the
//! gallery's `draw_browser_confirm_body`, the same code the approved sample
//! uses, so the app and the sample cannot drift apart.

use noriba_gallery::widgets::{BrowserConfirmBody, draw_browser_confirm_body};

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
    let (intro, url_lines) = body_lines
        .split_first()
        .map_or(("", &[][..]), |(a, b)| (a.as_str(), b));
    let host: Vec<(String, String)> = host
        .iter()
        .map(|l| (l.dim.clone(), l.strong.clone()))
        .collect();
    draw_browser_confirm_body(
        canvas,
        fonts,
        palette,
        frame.body_rect(),
        &BrowserConfirmBody {
            intro,
            host: &host,
            url_lines,
        },
        alpha,
    );
}
