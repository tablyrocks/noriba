//! The v0.5.17 remote reply panel on the Widgets page: a remote terminal's
//! header with its `⌨ Type` button, and the panel in the states the app
//! shows (closed, sent, composing, blocked for an old peer). Kept apart from
//! `widget_sections` to keep that file under the size limit.

use crate::primitives::{CompositionSnapshot, ElevationShadow, Rect, Text, TextField};
use crate::tokens::{Palette, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::viewer::sections::{CANVAS_PAD_X, CAPTION_HEIGHT, SECTION_GAP, draw_caption};
use crate::widgets::{
    BadgeKind, HeaderAction, LabelPart, MainTerminalContainer, RemoteInputPanelLayout,
    RemoteInputPopover, StatusLabel, StatusTone,
};
use noriba_render::Canvas;

/// One sample: its note line, then the terminal card.
const NOTE_H: f32 = 20.0;
const CARD_W: f32 = 560.0;
const CARD_H: f32 = 200.0;
const CELL_GAP: f32 = 16.0;
const CELL_H: f32 = NOTE_H + CARD_H + CELL_GAP;
const SAMPLE_COUNT: usize = 4;

/// The height of the section when every sample sits in its own row (the
/// tallest case; the page height is hand-maintained from it).
pub const MAX_HEIGHT: f32 = CAPTION_HEIGHT + CELL_H * SAMPLE_COUNT as f32 + SECTION_GAP;

/// The remote header text, as `remote_status_label` words it.
const HEADER: &str = "AKICHI · claude · updated 2s ago";
const HEADER_OLD_PEER: &str = "AKICHI · claude · read-only · updated 2s ago";

/// An open panel's content; a sample without one shows the closed header.
struct OpenPanel {
    field: TextField,
    enabled: bool,
    status: Option<StatusLabel>,
}

fn field(text: &str, preedit: Option<&str>) -> TextField {
    let mut f = TextField::new(Rect::default(), text);
    f.focused = true;
    f.max_len = None;
    f.ime = preedit.map(|p| CompositionSnapshot {
        text: p.to_string(),
        attrs: vec![0; p.chars().count()],
        cursor_wchar: p.chars().count(),
    });
    f
}

/// Draws the section and returns the height it used.
pub fn draw_remote_input_section(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    elevation_shadows: &[ElevationShadow],
    canvas_width: f32,
    top_y: f32,
) -> f32 {
    let glow = &elevation_shadows[2];
    let level2 = &elevation_shadows[1];
    draw_caption(
        canvas,
        fonts,
        palette,
        top_y,
        "Remote reply panel v0.5.17 — closed | sent | composing | old peer",
    );
    let y0 = top_y + CAPTION_HEIGHT;

    let samples: [(&str, &str, Option<OpenPanel>); SAMPLE_COUNT] = [
        (
            "1. header with the reply button, panel closed",
            HEADER,
            None,
        ),
        (
            "2. panel open, reply delivered",
            HEADER,
            Some(OpenPanel {
                field: field("プッシュしてください", None),
                enabled: true,
                status: Some(StatusLabel::plain(
                    "Delivered".to_string(),
                    StatusTone::Success,
                )),
            }),
        ),
        (
            "3. panel open, IME composing (preedit underlined)",
            HEADER,
            Some(OpenPanel {
                field: field("", Some("ぷっしゅ")),
                enabled: true,
                status: None,
            }),
        ),
        (
            "4. panel open, peer too old: keys and send disabled",
            HEADER_OLD_PEER,
            Some(OpenPanel {
                field: field("プッシュしてください", None),
                enabled: false,
                status: Some(StatusLabel::plain(
                    "Can't send: the remote noriba is too old (needs v0.5.17+)".to_string(),
                    StatusTone::Waiting,
                )),
            }),
        ),
    ];

    let content_w = canvas_width - CANVAS_PAD_X * 2.0;
    let columns = (((content_w + CELL_GAP) / (CARD_W + CELL_GAP)).floor() as usize).max(1);
    for (i, (note, header, sample)) in samples.iter().enumerate() {
        let x = CANVAS_PAD_X + (i % columns) as f32 * (CARD_W + CELL_GAP);
        let y = y0 + (i / columns) as f32 * CELL_H;
        Text::new(
            Rect::new(x, y, CARD_W, NOTE_H),
            *note,
            TextStyle::BodySm,
            palette.on_surface_variant,
        )
        .draw(canvas, fonts);
        let card = Rect::new(x, y + NOTE_H, CARD_W, CARD_H);
        draw_sample(canvas, fonts, palette, glow, level2, card, header, sample);
    }

    let rows = samples.len().div_ceil(columns);
    CAPTION_HEIGHT + CELL_H * rows as f32 + SECTION_GAP
}

#[allow(clippy::too_many_arguments)]
fn draw_sample(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    glow: &ElevationShadow,
    level2: &ElevationShadow,
    card: Rect,
    header: &str,
    sample: &Option<OpenPanel>,
) {
    let open = sample.is_some();
    let container = MainTerminalContainer::new(card, "claude")
        .with_header_action(HeaderAction::Reply)
        .with_reply_open(open)
        .with_status_label(Some(StatusLabel::new(
            vec![
                LabelPart::Mark(BadgeKind::RemoteWindows),
                LabelPart::Text(header.to_string()),
            ],
            StatusTone::Running,
        )));
    container.draw_below_body(canvas, fonts, palette, glow);

    // A Claude Code choice prompt as the remote screen.
    let body = container.grid_area_rect();
    let style = TextStyle::CodeBody;
    let line_h = style.line_height_px();
    for (i, (text, color)) in [
        ("Push しますか？", palette.terminal_fg),
        ("❯ 1. はい", palette.terminal_accent_1),
        ("  2. いいえ", palette.terminal_fg),
    ]
    .into_iter()
    .enumerate()
    {
        Text::new(
            Rect::new(body.x, body.y + i as f32 * line_h, body.width, line_h),
            text,
            style,
            color,
        )
        .draw(canvas, fonts);
    }
    container.draw_above_body(canvas, fonts, palette);

    if let Some(OpenPanel {
        field,
        enabled,
        status,
    }) = sample
    {
        let layout = RemoteInputPanelLayout::new(container.reply_button().rect, card);
        let mut field = field.clone();
        field.rect = layout.field;
        RemoteInputPopover {
            layout: &layout,
            field: &field,
            keys_enabled: *enabled,
            edit_keys_enabled: true,
            send_enabled: *enabled && !field.text.is_empty(),
            status: status.as_ref(),
        }
        .draw(canvas, fonts, palette, level2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_fits_inside_every_sample_card() {
        let card = Rect::new(0.0, 0.0, CARD_W, CARD_H);
        let c = MainTerminalContainer::new(card, "claude").with_header_action(HeaderAction::Reply);
        let l = RemoteInputPanelLayout::new(c.reply_button().rect, card);
        assert!(l.frame.bottom() <= card.bottom());
        assert!(l.frame.right() <= card.right());
    }
}
