//! Settings modal Network tab preview (#375): the named peers, one row per
//! state of the spec's 5.5, the name field with its validation error, and
//! the lookup port with its state. A third preview shows 12 names scrolled
//! part-way, with the scrollbar (spec 5.6, v4). The real tab
//! (`noriba-gui` `settings_network.rs`) draws the same positions and colours.

use super::settings_tabs::draw_settings_tab_strip;
use super::showcase::{ShowcaseButton, draw_showcase_button};
use super::*;
use crate::primitives::{Icon, IconName};

/// The three previews: the lookup port listening, then taken by another
/// program, then 12 names scrolled part-way.
pub(super) const NETWORK_SECTION_LABELS: [&str; 3] = [
    "Settings — Network (Modal Tab, #375, port Listening)",
    "Settings — Network (Modal Tab, #375, port Cannot use)",
    "Settings — Network (Modal Tab, #375, 12 names, scrolled)",
];

/// Rows the list frame shows before it scrolls (the real tab's `VISIBLE_ROWS`).
const VISIBLE_ROWS: usize = 8;

/// What one preview shows: its rows, how far the list is scrolled, the
/// selected row (an index into `rows`) and the lookup port's state.
pub(super) struct NetworkPreview {
    rows: Vec<&'static PeerRow>,
    scroll_top: usize,
    selected: Option<usize>,
    port_unavailable: bool,
}

impl NetworkPreview {
    /// The preview of `NETWORK_SECTION_LABELS[section]`.
    pub(super) fn section(section: usize) -> Self {
        match section {
            0 | 1 => Self {
                rows: PEER_ROWS.iter().collect(),
                scroll_top: 0,
                selected: None,
                port_unavailable: section == 1,
            },
            _ => {
                // 12 names: the seven states, four more saved names, and the unsaved one last (a name added in
                // the modal is appended). Scrolled 2 of at most 4, with one row selected.
                let mut rows: Vec<&PeerRow> = PEER_ROWS[..7].iter().chain(&MORE_ROWS).collect();
                rows.push(&PEER_ROWS[7]);
                Self {
                    rows,
                    scroll_top: 2,
                    selected: Some(5),
                    port_unavailable: false,
                }
            }
        }
    }
}

/// How a state line is coloured; every colour comes from the palette.
#[derive(Clone, Copy)]
enum Tone {
    /// A state with no verdict (looking up, this PC).
    Normal,
    /// A name that is not saved yet: the dim grey of spec 5.6.
    Dim,
    Error,
    Warning,
    Success,
}

/// One peer row: name, its state text (glyph included) and tone, and the
/// resolved IPv4s shown small under the name.
struct PeerRow {
    name: &'static str,
    state: &'static str,
    tone: Tone,
    ips: &'static str,
    /// A second small dim line in the state column (the `Route-Refused:`
    /// reason of spec 5.5), empty for none.
    note: &'static str,
}

/// Every state of the spec's 5.5 once, then a name that is not saved yet.
const PEER_ROWS: [PeerRow; 8] = [
    PeerRow {
        name: "new-pc.tail1a2b.ts.net",
        state: "◌ Looking up…",
        tone: Tone::Normal,
        ips: "",
        note: "",
    },
    PeerRow {
        name: "typo-pc.tail1a2b.ts.net",
        state: "✕ Name not found",
        tone: Tone::Error,
        ips: "",
        note: "",
    },
    PeerRow {
        name: "home-pc.tail1a2b.ts.net",
        state: "This PC",
        tone: Tone::Normal,
        ips: "100.120.19.84",
        note: "",
    },
    PeerRow {
        name: "laptop.tail1a2b.ts.net",
        state: "✕ Not through a tunnel",
        tone: Tone::Error,
        ips: "100.101.2.3",
        note: "",
    },
    PeerRow {
        name: "100.64.7.9",
        state: "○ No answer",
        tone: Tone::Warning,
        ips: "100.64.7.9",
        note: "",
    },
    PeerRow {
        name: "build-pc.tail1a2b.ts.net",
        state: "◐ Found, not connected",
        tone: Tone::Warning,
        ips: "100.88.4.20",
        note: "route leaves the tunnel",
    },
    PeerRow {
        name: "work-pc.tail1a2b.ts.net",
        state: "● Connected (2 projects)",
        tone: Tone::Success,
        ips: "100.77.5.1, 100.77.5.2",
        note: "",
    },
    PeerRow {
        name: "draft-pc.tail1a2b.ts.net",
        state: "Not saved",
        tone: Tone::Dim,
        ips: "",
        note: "",
    },
];

/// Four more saved names, for the preview with a scrolling list.
const MORE_ROWS: [PeerRow; 4] = [
    PeerRow {
        name: "backup-pc.tail1a2b.ts.net",
        state: "● Connected (1 project)",
        tone: Tone::Success,
        ips: "100.90.1.7",
        note: "",
    },
    PeerRow {
        name: "100.64.0.12",
        state: "○ No answer",
        tone: Tone::Warning,
        ips: "100.64.0.12",
        note: "",
    },
    PeerRow {
        name: "nas.tail1a2b.ts.net",
        state: "◌ Looking up…",
        tone: Tone::Normal,
        ips: "",
        note: "",
    },
    PeerRow {
        name: "old-pc.tail1a2b.ts.net",
        state: "✕ Name not found",
        tone: Tone::Error,
        ips: "",
        note: "",
    },
];

const ROW_HEIGHT: f32 = 36.0;

/// The text colour and alpha of a tone.
fn tone_color(palette: &Palette, tone: Tone) -> (Rgb, f32) {
    match tone {
        Tone::Normal => (palette.on_surface_variant, 1.0),
        Tone::Dim => (palette.on_surface_variant, 0.6),
        Tone::Error => (palette.error, 1.0),
        Tone::Warning => (palette.attention, 1.0),
        Tone::Success => (palette.status_success, 1.0),
    }
}

/// Draws a visual showcase of the Settings modal on its Network tab
/// (540x600 DIP): the `preview`'s rows from its scroll offset, in a frame
/// that holds `VISIBLE_ROWS`.
pub(super) fn draw_terminal_settings_network_mockup(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    shadow: &ElevationShadow,
    rect: Rect,
    label: &str,
    preview: &NetworkPreview,
) {
    let port_unavailable = preview.port_unavailable;
    Text::new(
        Rect::new(rect.x, rect.y - LABEL_HEIGHT, rect.width, LABEL_HEIGHT),
        label,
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
        title: "Settings".to_string(),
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

    let x0 = rect.x + ModalFrame::BODY_PADDING_DIP;
    let body_w = rect.width - ModalFrame::BODY_PADDING_DIP * 2.0;

    draw_settings_tab_strip(canvas, fonts, palette, x0, rect.y + 44.0, 4);

    // ── 1. The peer list ──
    Text::new(
        Rect::new(x0, rect.y + 82.0, body_w, 16.0),
        "Other PCs (found without mDNS, e.g. over Tailscale)",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);

    let list_rect = Rect::new(
        x0,
        rect.y + 104.0,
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

    // More rows than the frame holds: the scrollbar takes the right edge
    // and the rows (and their ✕) make room for it.
    let total = preview.rows.len();
    let scrollable = total > VISIBLE_ROWS;
    let gutter = if scrollable { 10.0 } else { 0.0 };
    let remove_size = 24.0;
    let remove_x = list_rect.right() - 8.0 - gutter - remove_size;
    let state_w = 190.0;
    let first = preview.scroll_top.min(total.saturating_sub(VISIBLE_ROWS));
    for (i, row) in preview.rows[first..(first + VISIBLE_ROWS).min(total)]
        .iter()
        .enumerate()
    {
        let top = list_rect.y + 4.0 + i as f32 * ROW_HEIGHT;
        if preview.selected == Some(first + i) {
            RoundedRect {
                rect: Rect::new(
                    list_rect.x + 3.0,
                    top,
                    list_rect.width - 6.0 - gutter,
                    ROW_HEIGHT,
                ),
                radius: Radius::Sm,
                fill: Some((palette.surface_subtle, 1.0)),
                stroke: None,
            }
            .draw(canvas);
        }
        Text::new(
            Rect::new(x0 + 10.0, top + 3.0, 240.0, 18.0),
            row.name,
            TextStyle::BodyMd,
            palette.on_surface,
        )
        .draw(canvas, fonts);
        if !row.ips.is_empty() {
            Text::new(
                Rect::new(x0 + 10.0, top + 20.0, 240.0, 14.0),
                row.ips,
                TextStyle::BodySm,
                palette.on_surface_variant,
            )
            .draw(canvas, fonts);
        }
        // The state text and the ✕ button share one vertical centre (row top + 18).
        let (state_color, state_alpha) = tone_color(palette, row.tone);
        Text::new(
            Rect::new(remove_x - 8.0 - state_w, top + 9.0, state_w, 18.0),
            row.state,
            TextStyle::LabelMd,
            state_color,
        )
        .with_alpha(state_alpha)
        .with_align(TextAlign::Trailing)
        .draw(canvas, fonts);
        if !row.note.is_empty() {
            Text::new(
                Rect::new(remove_x - 8.0 - state_w, top + 22.0, state_w, 14.0),
                row.note,
                TextStyle::BodySm,
                palette.on_surface_variant,
            )
            .with_alpha(0.6)
            .with_align(TextAlign::Trailing)
            .draw(canvas, fonts);
        }
        // The ✕ button: a small outlined square with the close icon.
        let remove_rect = Rect::new(remove_x, top + 6.0, remove_size, remove_size);
        RoundedRect {
            rect: remove_rect,
            radius: Radius::Sm,
            fill: Some((palette.surface, 1.0)),
            stroke: Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
        }
        .draw(canvas);
        Icon::new(
            remove_rect,
            IconName::Close,
            16.0,
            palette.on_surface_variant,
        )
        .draw(canvas, fonts);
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
        let thumb_y =
            track.y + (track.height - thumb_h) * (first as f32 / (total - VISIBLE_ROWS) as f32);
        RoundedRect {
            rect: Rect::new(track.x, thumb_y, track.width, thumb_h),
            radius: Radius::Full,
            fill: Some((palette.on_surface_variant, 0.6)),
            stroke: None,
        }
        .draw(canvas);
    }

    // ── 2. The name field + Add, with the validation error under it ──
    let field_y = list_rect.bottom() + 10.0;
    let add_w = 80.0;
    let mut field = TextField::new(
        Rect::new(x0, field_y, body_w - add_w - 8.0, 28.0),
        "bad name!",
    );
    field.placeholder = "host name or IPv4 address".into();
    field.draw(canvas, fonts, palette, &BodyMdCaretMetrics(fonts));
    draw_showcase_button(
        canvas,
        fonts,
        palette,
        &ShowcaseButton {
            label: "Add".into(),
            kind: ModalButtonKind::Secondary,
            enabled: true,
            focused: false,
        },
        Rect::new(x0 + body_w - add_w, field_y, add_w, 28.0),
    );
    Text::new(
        Rect::new(x0, field_y + 32.0, body_w, 16.0),
        "Not a host name or IPv4 address",
        TextStyle::BodySm,
        palette.error,
    )
    .draw(canvas, fonts);

    // ── 3. The lookup port and its state ──
    // Laid out from the footer upwards so a longer list cannot push the
    // hint onto the footer; the assert keeps the gap under the error line.
    let footer_top = rect.bottom() - ModalFrame::FOOTER_HEIGHT_DIP;
    let hint_y = footer_top - 8.0 - 16.0;
    let port_field_y = hint_y - 6.0 - 28.0;
    let port_label_y = port_field_y - 20.0;
    debug_assert!(
        port_label_y >= field_y + 32.0 + 16.0 + 4.0,
        "the port block collides with the name field's error line"
    );
    Text::new(
        Rect::new(x0, port_label_y, body_w, 16.0),
        "Lookup port",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);
    let port_field = TextField::new(Rect::new(x0, port_field_y, 90.0, 28.0), "41100");
    port_field.draw(canvas, fonts, palette, &BodyMdCaretMetrics(fonts));
    let (port_state, port_tone) = if port_unavailable {
        ("Cannot use this port", Tone::Error)
    } else {
        ("Listening", Tone::Success)
    };
    let (port_color, port_alpha) = tone_color(palette, port_tone);
    Text::new(
        Rect::new(x0 + 102.0, port_field_y + 6.0, body_w - 102.0, 16.0),
        port_state,
        TextStyle::LabelMd,
        port_color,
    )
    .with_alpha(port_alpha)
    .draw(canvas, fonts);
    Text::new(
        Rect::new(x0, hint_y, body_w, 16.0),
        "Use the same port on every PC.",
        TextStyle::BodySm,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);

    // ── 4. Footer Buttons ──
    let footer_y = rect.y + rect.height - ModalFrame::FOOTER_HEIGHT_DIP
        + (ModalFrame::FOOTER_HEIGHT_DIP - 32.0) / 2.0;
    let save_rect = Rect::new(rect.x + rect.width - 20.0 - 96.0, footer_y, 96.0, 32.0);
    let cancel_rect = Rect::new(save_rect.x - 8.0 - 96.0, footer_y, 96.0, 32.0);
    for (label, kind, r) in [
        ("Cancel", ModalButtonKind::Secondary, cancel_rect),
        ("Save", ModalButtonKind::Primary, save_rect),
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
