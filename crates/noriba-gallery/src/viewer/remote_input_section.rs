//! The v0.5.17 remote reply panel on the Widgets page: a remote terminal's
//! header with its `⌨ Type` button, and the panel in the states the app
//! shows (closed, sent, composing, blocked for an old peer, three key rows,
//! no edit keys for a peer older than v1.1.0). Kept apart from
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
const CELL_GAP: f32 = 16.0;

/// Each sample's card (width, height), in drawing order.
/// A card wide enough for two key rows, and one that needs three.
const WIDE_CARD: (f32, f32) = (900.0, 240.0);
const NARROW_CARD: (f32, f32) = (560.0, 260.0);

/// Each sample's card (width, height), in drawing order.
const CARD_SIZES: [(f32, f32); 6] = [
    WIDE_CARD,
    WIDE_CARD,
    WIDE_CARD,
    WIDE_CARD,
    NARROW_CARD,
    NARROW_CARD,
];

/// The height of the section when every sample sits in its own row (the
/// tallest case; the page height is hand-maintained from it).
pub const MAX_HEIGHT: f32 = {
    let mut height = CAPTION_HEIGHT + SECTION_GAP;
    let mut i = 0;
    while i < CARD_SIZES.len() {
        height += NOTE_H + CARD_SIZES[i].1 + CELL_GAP;
        i += 1;
    }
    height
};

/// The remote header text, as `remote_status_label` words it.
const HEADER: &str = "AKICHI · claude · updated 2s ago";
const HEADER_OLD_PEER: &str = "AKICHI · claude · read-only · updated 2s ago";

/// An open panel's content; a sample without one shows the closed header.
struct OpenPanel {
    field: TextField,
    enabled: bool,
    edit_enabled: bool,
    status: Option<StatusLabel>,
}

/// A note line, the header text and the card with or without the panel.
struct Sample {
    note: &'static str,
    header: &'static str,
    card_w: f32,
    card_h: f32,
    panel: Option<OpenPanel>,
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

fn samples() -> [Sample; CARD_SIZES.len()] {
    let contents: [(&str, &str, Option<OpenPanel>); CARD_SIZES.len()] = [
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
                edit_enabled: true,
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
                edit_enabled: true,
                status: None,
            }),
        ),
        (
            "4. panel open, peer too old: keys and send disabled",
            HEADER_OLD_PEER,
            Some(OpenPanel {
                field: field("プッシュしてください", None),
                enabled: false,
                edit_enabled: false,
                status: Some(StatusLabel::plain(
                    "Can't send: the remote noriba is too old (needs v0.5.17+)".to_string(),
                    StatusTone::Waiting,
                )),
            }),
        ),
        (
            "5. narrow card: three key rows",
            HEADER,
            Some(OpenPanel {
                field: field("プッシュしてください", None),
                enabled: true,
                edit_enabled: true,
                status: Some(StatusLabel::plain(
                    "Delivered".to_string(),
                    StatusTone::Success,
                )),
            }),
        ),
        (
            "6. peer older than v1.1.0: BS / Del / Home / End disabled",
            HEADER,
            Some(OpenPanel {
                field: field("プッシュしてください", None),
                enabled: true,
                edit_enabled: false,
                status: Some(StatusLabel::plain(
                    "BS / Del / Home / End need v1.1.0+".to_string(),
                    StatusTone::Waiting,
                )),
            }),
        ),
    ];
    let mut sizes = CARD_SIZES.into_iter();
    contents.map(|(note, header, panel)| {
        let (card_w, card_h) = sizes.next().expect("one size per sample");
        Sample {
            note,
            header,
            card_w,
            card_h,
            panel,
        }
    })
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
        "Remote reply panel — closed | sent | composing | old peer | three rows | no edit keys",
    );
    let y0 = top_y + CAPTION_HEIGHT;

    // Left to right, wrapping when the next card does not fit.
    let right = canvas_width - CANVAS_PAD_X;
    let (mut x, mut y, mut row_h) = (CANVAS_PAD_X, y0, 0.0_f32);
    for sample in &samples() {
        if x > CANVAS_PAD_X && x + sample.card_w > right {
            x = CANVAS_PAD_X;
            y += row_h;
            row_h = 0.0;
        }
        Text::new(
            Rect::new(x, y, sample.card_w, NOTE_H),
            sample.note,
            TextStyle::BodySm,
            palette.on_surface_variant,
        )
        .draw(canvas, fonts);
        let card = Rect::new(x, y + NOTE_H, sample.card_w, sample.card_h);
        draw_sample(
            canvas,
            fonts,
            palette,
            glow,
            level2,
            card,
            sample.header,
            &sample.panel,
        );
        x += sample.card_w + CELL_GAP;
        row_h = row_h.max(NOTE_H + sample.card_h + CELL_GAP);
    }

    y + row_h - top_y + SECTION_GAP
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
        edit_enabled,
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
            edit_keys_enabled: *edit_enabled,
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
        let mut row_counts = Vec::new();
        for sample in samples() {
            let card = Rect::new(0.0, 0.0, sample.card_w, sample.card_h);
            let c =
                MainTerminalContainer::new(card, "claude").with_header_action(HeaderAction::Reply);
            let l = RemoteInputPanelLayout::new(c.reply_button().rect, card);
            let note = sample.note;
            assert!(l.frame.x >= card.x && l.frame.y >= card.y, "{note}");
            assert!(l.frame.right() <= card.right(), "{note}");
            assert!(l.frame.bottom() <= card.bottom(), "{note}");
            // A card too short would squeeze the panel instead of overflowing.
            assert_eq!(
                l.frame.height,
                RemoteInputPanelLayout::height_px(l.key_rows),
                "{note}"
            );
            row_counts.push(l.key_rows);
        }
        assert!(row_counts.contains(&2), "no two-row sample");
        assert!(row_counts.contains(&3), "no three-row sample");
    }
}
