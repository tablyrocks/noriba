//! "Edit project" modal preview (#375, spec 5.9): the project dialog's Name and
//! Passcode fields as today's NameEntry draws them, then an "Other PCs" list
//! with the project-layer state of every PC (spec 5.5). The list frame holds
//! 4 rows and scrolls inside itself, like the Network tab's. The real modal
//! (`noriba-gui`) draws the same positions and colours.

use super::showcase::{ShowcaseButton, draw_showcase_button, generate_button};
use super::*;

/// The three previews: four states with a fifth row below the frame (scrollbar),
/// the dimmed PC-layer row beside a merged row, and the empty list.
pub(super) const EDIT_PROJECT_SECTION_LABELS: [&str; 3] = [
    "Edit project — Other PCs (#375, 5 PCs, scrolled)",
    "Edit project — Other PCs (#375, PC-layer row and merged row)",
    "Edit project — Other PCs (#375, empty)",
];

/// Size of the Edit project preview, DIP: wider than the 400 DIP project dialog
/// because the longest tailnet name and the longest state share one row.
pub(super) const EDIT_PROJECT_SIZE: (f32, f32) = (580.0, 400.0);

/// Rows the list frame shows before it scrolls.
const VISIBLE_ROWS: usize = 4;
const ROW_HEIGHT: f32 = 36.0;

/// The empty list's text (spec 5.9), as the three lines it is drawn in: one line
/// is wider than the frame and would be elided. Joined with a space they are the spec's sentence.
pub(super) const EMPTY_LINES: [&str; 3] = [
    "No other PC yet.",
    "Add PCs in Settings > Network,",
    "or run noriba on the same LAN.",
];

/// How a state is coloured; every colour comes from the palette.
#[derive(Clone, Copy)]
enum Tone {
    Normal,
    /// The PC layer's state shown grey in the project's list (spec 5.5).
    Dim,
    Error,
    Warning,
    Success,
}

/// One PC of the list: name, how it was found, its project-layer state (glyph
/// included) and tone, and a small reason under the state.
struct PcRow {
    name: &'static str,
    found_via: &'static str,
    state: &'static str,
    tone: Tone,
    reason: &'static str,
}

const CONNECTED: PcRow = PcRow {
    name: "yoichiromacbook-pro.tail0e5b8f.ts.net",
    found_via: "via name",
    state: "● Connected",
    tone: Tone::Success,
    reason: "",
};
const MISMATCH: PcRow = PcRow {
    name: "akichi.tail0e5b8f.ts.net",
    found_via: "via name",
    state: "✕ Passcode doesn't match?",
    tone: Tone::Error,
    reason: "",
};
const CANNOT_CONNECT: PcRow = PcRow {
    name: "penkichi-7190",
    found_via: "on this LAN",
    state: "○ Can't connect",
    tone: Tone::Warning,
    reason: "waiting after too many tries",
};
const NOT_THERE: PcRow = PcRow {
    name: "dandy-old.tail0e5b8f.ts.net",
    found_via: "via name",
    state: "— Not on that PC",
    tone: Tone::Normal,
    reason: "",
};
const CONNECTING: PcRow = PcRow {
    name: "build-pc.tail0e5b8f.ts.net",
    found_via: "via name",
    state: "◌ Connecting…",
    tone: Tone::Normal,
    reason: "",
};
/// One PC found both ways, merged after the handshake (spec 5.9).
const MERGED: PcRow = PcRow {
    name: "yoichiromacbook-pro.tail0e5b8f.ts.net",
    found_via: "via name · on this LAN",
    state: "● Connected",
    tone: Tone::Success,
    reason: "",
};
/// A name's PC that does not answer: the PC layer's state, grey. The reason
/// line points to the tab that shows the details (a static preview has no tooltip).
const NO_ANSWER: PcRow = PcRow {
    name: "100.64.7.9",
    found_via: "via name",
    state: "○ No answer",
    tone: Tone::Dim,
    reason: "see Settings > Network",
};
const LAN_CONNECTING: PcRow = PcRow {
    name: "penkichi-7190",
    found_via: "on this LAN",
    state: "◌ Connecting…",
    tone: Tone::Normal,
    reason: "",
};

/// The rows of `EDIT_PROJECT_SECTION_LABELS[section]`.
fn rows(section: usize) -> Vec<&'static PcRow> {
    match section {
        0 => vec![
            &CONNECTED,
            &MISMATCH,
            &CANNOT_CONNECT,
            &NOT_THERE,
            &CONNECTING,
        ],
        1 => vec![&MERGED, &NO_ANSWER, &LAN_CONNECTING, &NOT_THERE],
        _ => Vec::new(),
    }
}

/// The text colour and alpha of a tone. A `Tone::Dim` row also dims its name (the caller checks the tone).
fn tone_color(palette: &Palette, tone: Tone) -> (Rgb, f32) {
    match tone {
        Tone::Normal => (palette.on_surface_variant, 1.0),
        Tone::Dim => (palette.on_surface_variant, 0.6),
        Tone::Error => (palette.error, 1.0),
        Tone::Warning => (palette.attention, 1.0),
        Tone::Success => (palette.status_success, 1.0),
    }
}

/// Draws the Edit project modal of `EDIT_PROJECT_SECTION_LABELS[section]` in
/// `rect` (`EDIT_PROJECT_SIZE`).
pub(super) fn draw_edit_project_mockup(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    shadow: &ElevationShadow,
    rect: Rect,
    section: usize,
) {
    Text::new(
        Rect::new(rect.x, rect.y - LABEL_HEIGHT, rect.width, LABEL_HEIGHT),
        EDIT_PROJECT_SECTION_LABELS[section],
        TextStyle::LabelLg,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);
    shadow.draw(canvas, rect);
    canvas.fill_rounded_rect(
        Bounds {
            left: rect.x,
            top: rect.y,
            right: rect.right(),
            bottom: rect.bottom(),
        },
        ModalFrame::CORNER_RADIUS_DIP,
        &Paint::Solid(to_color(palette.surface, 1.0)),
    );
    let frame = ModalFrame {
        rect,
        title: "Edit project".to_string(),
    };
    let title_rect = frame.title_rect();
    Text::new(
        Rect::new(
            title_rect.x + ModalFrame::BODY_PADDING_DIP,
            title_rect.y + ModalFrame::TITLE_TOP_PADDING_DIP,
            (title_rect.width - ModalFrame::BODY_PADDING_DIP * 2.0).max(0.0),
            (title_rect.height - ModalFrame::TITLE_TOP_PADDING_DIP).max(0.0),
        ),
        frame.title.clone(),
        TextStyle::HeadlineSm,
        palette.on_surface,
    )
    .draw(canvas, fonts);

    // Name and Passcode: the NameEntry layout of `showcase.rs`.
    let body = frame.body_rect();
    let x0 = body.x + ModalFrame::BODY_PADDING_DIP;
    let body_w = (body.width - ModalFrame::BODY_PADDING_DIP * 2.0).max(0.0);
    let name_y = body.y + ModalFrame::BODY_PADDING_DIP;
    let pass_y = name_y + 40.0;
    let metrics = BodyMdCaretMetrics(fonts);
    TextField::new(Rect::new(x0, name_y, body_w, 32.0), "test")
        .draw(canvas, fonts, palette, &metrics);
    let generate_w = 88.0;
    let generate_gap = 8.0;
    let mut passcode = TextField::new(
        Rect::new(x0, pass_y, body_w - generate_w - generate_gap, 32.0),
        "passcode",
    );
    passcode.masked = true;
    passcode.draw(canvas, fonts, palette, &metrics);
    draw_showcase_button(
        canvas,
        fonts,
        palette,
        &generate_button(),
        Rect::new(x0 + body_w - generate_w, pass_y, generate_w, 32.0),
    );

    // The "Other PCs" list in a frame that holds `VISIBLE_ROWS`.
    let label_y = pass_y + 32.0 + 12.0;
    Text::new(
        Rect::new(x0, label_y, body_w, 16.0),
        "Other PCs",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);
    let list_rect = Rect::new(
        x0,
        label_y + 20.0,
        body_w,
        VISIBLE_ROWS as f32 * ROW_HEIGHT + 8.0,
    );
    RoundedRect {
        rect: list_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(canvas);

    let rows = rows(section);
    if rows.is_empty() {
        for (i, line) in EMPTY_LINES.iter().enumerate() {
            Text::new(
                Rect::new(
                    list_rect.x + 12.0,
                    list_rect.y + 12.0 + i as f32 * 20.0,
                    list_rect.width - 24.0,
                    18.0,
                ),
                *line,
                TextStyle::BodyMd,
                palette.on_surface_variant,
            )
            .with_alpha(0.8)
            .draw(canvas, fonts);
        }
    }
    let total = rows.len();
    let scrollable = total > VISIBLE_ROWS;
    let gutter = if scrollable { 10.0 } else { 0.0 };
    let state_w = 190.0;
    let state_x = list_rect.right() - 10.0 - gutter - state_w;
    for (i, row) in rows.iter().take(VISIBLE_ROWS).enumerate() {
        let top = list_rect.y + 4.0 + i as f32 * ROW_HEIGHT;
        let (state_color, state_alpha) = tone_color(palette, row.tone);
        let name_alpha = if matches!(row.tone, Tone::Dim) {
            0.6
        } else {
            1.0
        };
        Text::new(
            Rect::new(x0 + 10.0, top + 3.0, state_x - x0 - 14.0, 18.0),
            row.name,
            TextStyle::BodyMd,
            palette.on_surface,
        )
        .with_alpha(name_alpha)
        .draw(canvas, fonts);
        Text::new(
            Rect::new(x0 + 10.0, top + 20.0, state_x - x0 - 14.0, 14.0),
            row.found_via,
            TextStyle::BodySm,
            palette.on_surface_variant,
        )
        .draw(canvas, fonts);
        Text::new(
            Rect::new(state_x, top + 3.0, state_w, 18.0),
            row.state,
            TextStyle::LabelMd,
            state_color,
        )
        .with_alpha(state_alpha)
        .with_align(TextAlign::Trailing)
        .draw(canvas, fonts);
        if !row.reason.is_empty() {
            Text::new(
                // Wider than the state column: the reason sits on the row's second line, past the short "via" text.
                Rect::new(state_x - 60.0, top + 20.0, state_w + 60.0, 14.0),
                row.reason,
                TextStyle::BodySm,
                palette.on_surface_variant,
            )
            .with_alpha(0.6)
            .with_align(TextAlign::Trailing)
            .draw(canvas, fonts);
        }
    }
    if scrollable {
        let track = Rect::new(
            list_rect.right() - 8.0,
            list_rect.y + 4.0,
            4.0,
            list_rect.height - 8.0,
        );
        RoundedRect {
            rect: track,
            radius: Radius::Full,
            fill: Some((palette.canvas, 1.0)),
            stroke: None,
        }
        .draw(canvas);
        let thumb_h = (track.height * VISIBLE_ROWS as f32 / total as f32).clamp(16.0, track.height);
        RoundedRect {
            rect: Rect::new(track.x, track.y, track.width, thumb_h),
            radius: Radius::Full,
            fill: Some((palette.on_surface_variant, 0.6)),
            stroke: None,
        }
        .draw(canvas);
    }

    // Footer: Cancel and Save, as every project dialog.
    let buttons = frame.footer_button_rects(2);
    for (label, kind, r) in [
        ("Cancel", ModalButtonKind::Secondary, buttons[0]),
        ("Save", ModalButtonKind::Primary, buttons[1]),
    ] {
        draw_showcase_button(
            canvas,
            fonts,
            palette,
            &ShowcaseButton {
                label: label.into(),
                kind,
                enabled: true,
                focused: false,
            },
            r,
        );
    }
}
