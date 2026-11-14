//! The in-app browser samples on the Widgets page (#169, spec §5.4 / §6.4):
//! every state of the browser header, the `[file | web]` switch on both
//! headers, the three notices and the body messages. Kept apart from
//! `widget_sections` to keep that file under the size limit.

use crate::primitives::{ElevationShadow, Rect, Text};
use crate::tokens::{Palette, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::viewer::sections::{CANVAS_PAD_X, CAPTION_HEIGHT, SECTION_GAP, draw_caption};
use crate::widgets::{
    BrowserHeader, HeaderSecurity, HeaderUrl, PaneFace, StatusTone, ViewerContainer,
};
use noriba_render::Canvas;

const CARD_W: f32 = 580.0;
const CARD_H: f32 = 120.0;
const LABEL_H: f32 = 22.0;
const ROW_GAP: f32 = 20.0;
const COL_GAP: f32 = 32.0;
const ROWS: usize = 7;

/// The height of the section (the page height is hand-maintained from it).
pub const HEIGHT: f32 = CAPTION_HEIGHT + (LABEL_H + CARD_H + ROW_GAP) * ROWS as f32 + SECTION_GAP;

/// The page text of a missing WebView2 Runtime, shown in the body.
const RUNTIME_MISSING: &str = "Update the WebView2 Runtime to open web pages";

fn url(scheme: &str, subdomain: &str, registrable: &str, port: &str, rest: &str) -> HeaderUrl {
    HeaderUrl {
        scheme: scheme.into(),
        subdomain: subdomain.into(),
        registrable: registrable.into(),
        port: port.into(),
        rest: rest.into(),
    }
}

fn docs() -> HeaderUrl {
    url(
        "https://",
        "",
        "docs.rs",
        "",
        "/noriba-viewer/latest/noriba_viewer/",
    )
}

/// One sample: its caption, its card width and the header it draws
/// (`None` draws the file card with the pane switch instead).
struct Sample {
    label: &'static str,
    width: f32,
    header: Option<BrowserHeader>,
}

fn card(width: f32, u: HeaderUrl) -> BrowserHeader {
    BrowserHeader::new(Rect::new(0.0, 0.0, width, CARD_H), u)
}

fn samples() -> Vec<Sample> {
    let long = url(
        "https://",
        "",
        "example.com",
        "",
        "/articles/2026/11/a-very-long-title-that-keeps-going/part-3?ref=feed&utm_source=newsletter",
    );
    let spoof = url(
        "https://",
        "accounts.google.com.verify-session.",
        "example.net",
        "",
        "/verify/abcdef/ghijkl",
    );
    let sample = |label, width, header| Sample {
        label,
        width,
        header: Some(header),
    };
    vec![
        sample(
            "Loading: stop glyph, back disabled",
            CARD_W,
            card(CARD_W, long).with_loading(true).with_nav(false, false),
        ),
        sample(
            "Idle: back and forward enabled",
            CARD_W,
            card(CARD_W, docs()).with_nav(true, true),
        ),
        sample(
            "http://localhost:3000: open lock + Not secure",
            CARD_W,
            card(
                CARD_W,
                url("http://", "", "localhost", ":3000", "/dashboard"),
            )
            .with_security(HeaderSecurity::NotSecure)
            .with_nav(true, false),
        ),
        sample(
            "Spoofing subdomain: example.net stays whole",
            CARD_W,
            card(CARD_W, spoof.clone()).with_nav(true, false),
        ),
        sample(
            "Punycode host (xn--) shown as the engine parsed it",
            CARD_W,
            card(
                CARD_W,
                url("https://", "", "xn--pple-43d.com", "", "/sign-in"),
            ),
        ),
        sample(
            "Last navigation did not parse: no lock, muted URL",
            CARD_W,
            card(CARD_W, docs())
                .with_security(HeaderSecurity::Other)
                .with_nav(true, false),
        ),
        sample(
            "Notice strip: download saved + action + close",
            CARD_W,
            card(CARD_W, docs())
                .with_status(
                    Some("Saved report.pdf".into()),
                    Some("Show in folder".into()),
                )
                .with_status_tone(StatusTone::Success),
        ),
        sample(
            "Notice strip: blocked link + close",
            CARD_W,
            card(CARD_W, docs())
                .with_status(Some("Blocked a link to another app".into()), None)
                .with_status_tone(StatusTone::Waiting),
        ),
        sample(
            "Page crashed: no strip, body text + Reload button",
            CARD_W,
            card(CARD_W, docs())
                .with_body_text(Some("Page crashed".into()))
                .with_body_action(Some("Reload".into())),
        ),
        sample(
            "Copied: the URL field is highlighted, no text",
            CARD_W,
            card(CARD_W, docs()).with_url_highlight(true),
        ),
        sample(
            "Web pane in front, pane switch (480 DIP)",
            480.0,
            card(480.0, spoof.clone()).with_pane_switch(Some(PaneFace::Web)),
        ),
        Sample {
            label: "File pane in front, pane switch (480 DIP)",
            width: 480.0,
            header: None,
        },
        sample(
            "Narrow (400 DIP) with a notice strip: the header does not move",
            400.0,
            card(400.0, spoof)
                .with_pane_switch(Some(PaneFace::Web))
                .with_status(
                    Some("Saved report.pdf".into()),
                    Some("Show in folder".into()),
                )
                .with_status_tone(StatusTone::Success),
        ),
        sample(
            "WebView2 Runtime missing: body text",
            CARD_W,
            card(CARD_W, docs()).with_body_text(Some(RUNTIME_MISSING.into())),
        ),
    ]
}

pub fn draw_browser_section(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    glow: &ElevationShadow,
    y: f32,
) -> f32 {
    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "BrowserHeader: in-app browser card, every state (#169)",
    );
    let top = y + CAPTION_HEIGHT;
    for (i, s) in samples().into_iter().enumerate() {
        let (row, col) = (i / 2, i % 2);
        let x = CANVAS_PAD_X + col as f32 * (CARD_W + COL_GAP);
        let row_y = top + row as f32 * (LABEL_H + CARD_H + ROW_GAP);
        Text::new(
            Rect::new(x, row_y, CARD_W, LABEL_H),
            s.label,
            TextStyle::LabelLg,
            palette.on_surface_variant,
        )
        .draw(canvas, fonts);
        let rect = Rect::new(x, row_y + LABEL_H, s.width, CARD_H);
        match s.header {
            Some(mut h) => {
                h.rect = rect;
                h.draw(canvas, fonts, palette, glow);
            }
            None => ViewerContainer::new(rect, "README.md")
                .with_pane_switch(Some(PaneFace::File))
                .draw(canvas, fonts, palette, glow),
        }
    }
    HEIGHT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_samples_fill_the_rows_the_height_counts() {
        assert!(samples().len() <= ROWS * 2);
        assert!(samples().len() > (ROWS - 1) * 2);
    }

    #[test]
    fn every_sample_fits_its_column() {
        assert!(samples().iter().all(|s| s.width <= CARD_W));
    }
}
