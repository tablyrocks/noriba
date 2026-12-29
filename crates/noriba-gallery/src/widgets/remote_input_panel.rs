//! v0.5.17: the reply panel that floats under a remote terminal's `⌨ Type`
//! header button (spec §2.2, mockup C). `RemoteInputPanelLayout` is the single
//! source of every part's rect (the app's hit map, click routing and IME caret
//! all read it); `RemoteInputPopover` paints one frame of it. The sixteen key
//! buttons sit in two or three rows, placed by the `KeyRow` tables. Pure
//! Canvas drawing, so it compiles and draws on every target.

use crate::primitives::{
    BodyMdCaretMetrics, ElevationShadow, IconName, ModalButton, ModalButtonKind, Rect, RoundedRect,
    StrokeSpec, Text, TextAlign, TextField,
};
use crate::tokens::{Palette, Radius, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::{
    DotSurface, IconButton, IconButtonSize, IconButtonVariant, StatusLabel, draw_status_label,
};
use noriba_render::Canvas;

/// The key buttons' labels, in wire order (`InputKey::ALL`), like the layout's `keys`; where
/// each button sits is up to the `KeyRow` tables.
pub const REMOTE_INPUT_KEY_LABELS: [&str; 16] = [
    "↑",
    "↓",
    "←",
    "→",
    "Enter",
    "Esc",
    "Tab",
    "Ctrl+C",
    "PgUp",
    "PgDn",
    "Scroll ▲",
    "Scroll ▼",
    "BS",
    "Del",
    "Home",
    "End",
];

/// Indices (wire order) of the keys an older peer cannot take.
pub const REMOTE_INPUT_EDIT_KEYS: std::ops::Range<usize> = 12..16;

/// The send button's label.
pub const REMOTE_INPUT_SEND_LABEL: &str = "Send";

/// One key row: its column weights (a column no cell covers stays blank)
/// and its cells as (key index in wire order, first column, columns covered).
struct KeyRow {
    cols: &'static [f32],
    cells: &'static [(usize, usize, usize)],
}

/// Two rows share these columns, so the up / down pairs line up.
const WIDE_COLS: [f32; 12] = [1.2, 1.2, 1.2, 1.2, 1.7, 0.2, 1.45, 1.0, 1.45, 0.2, 1.5, 2.4];
const WIDE_ROWS: [KeyRow; 2] = [
    KeyRow {
        cols: &WIDE_COLS,
        // Esc Tab BS Del Enter | Home Up End | PgUp Scroll-up
        cells: &[
            (5, 0, 1),
            (6, 1, 1),
            (12, 2, 1),
            (13, 3, 1),
            (4, 4, 1),
            (14, 6, 1),
            (0, 7, 1),
            (15, 8, 1),
            (8, 10, 1),
            (10, 11, 1),
        ],
    },
    KeyRow {
        cols: &WIDE_COLS,
        // Ctrl+C (two columns) | Left Down Right | PgDn Scroll-down
        cells: &[
            (7, 0, 2),
            (2, 6, 1),
            (1, 7, 1),
            (3, 8, 1),
            (9, 10, 1),
            (11, 11, 1),
        ],
    },
];

/// The columns of the lower two of the three rows.
const NARROW_COLS: [f32; 8] = [1.9, 0.2, 1.4, 0.95, 1.4, 0.2, 1.45, 2.3];
const NARROW_ROWS: [KeyRow; 3] = [
    KeyRow {
        cols: &[1.2, 1.2, 1.2, 1.2, 1.7],
        // Esc Tab BS Del Enter
        cells: &[(5, 0, 1), (6, 1, 1), (12, 2, 1), (13, 3, 1), (4, 4, 1)],
    },
    KeyRow {
        cols: &NARROW_COLS,
        // Home Up End | PgUp Scroll-up
        cells: &[(14, 2, 1), (0, 3, 1), (15, 4, 1), (8, 6, 1), (10, 7, 1)],
    },
    KeyRow {
        cols: &NARROW_COLS,
        // Ctrl+C | Left Down Right | PgDn Scroll-down
        cells: &[
            (7, 0, 1),
            (2, 2, 1),
            (1, 3, 1),
            (3, 4, 1),
            (9, 6, 1),
            (11, 7, 1),
        ],
    },
];

/// The sixteen key rects in wire order for `rows`, the first row at `top`.
fn place_keys(rows: &[KeyRow], inner_x: f32, inner_w: f32, top: f32) -> [Rect; 16] {
    // One unit for every row, so a key keeps its size from row to row.
    let unit = rows
        .iter()
        .map(|row| {
            let gaps = RemoteInputPanelLayout::KEY_GAP_PX * (row.cols.len() - 1) as f32;
            (inner_w - gaps).max(0.0) / row.cols.iter().sum::<f32>()
        })
        .fold(RemoteInputPanelLayout::KEY_UNIT_MAX_PX, f32::min);
    let mut keys = [Rect::default(); 16];
    let mut y = top;
    for row in rows {
        let mut starts = Vec::with_capacity(row.cols.len());
        let mut x = inner_x;
        for weight in row.cols {
            starts.push((x, unit * weight));
            x += unit * weight + RemoteInputPanelLayout::KEY_GAP_PX;
        }
        for &(key, first, span) in row.cells {
            let (x0, _) = starts[first];
            let (x1, w1) = starts[first + span - 1];
            keys[key] = Rect::new(x0, y, x1 + w1 - x0, RemoteInputPanelLayout::KEY_HEIGHT_PX);
        }
        y += RemoteInputPanelLayout::KEY_HEIGHT_PX + RemoteInputPanelLayout::ROW_GAP_PX;
    }
    keys
}

/// Every part of the panel, in the same coordinates as the anchor.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RemoteInputPanelLayout {
    pub frame: Rect,
    /// The one-line text field.
    pub field: Rect,
    /// The key buttons, in wire order (`InputKey::ALL`, as `REMOTE_INPUT_KEY_LABELS`).
    pub keys: [Rect; 16],
    pub send: Rect,
    /// The close button.
    pub close: Rect,
    /// The one line that says how the last reply went (or why none can go).
    pub status: Rect,
    /// How many rows the key buttons take (2 or 3).
    pub key_rows: usize,
}

impl RemoteInputPanelLayout {
    /// Never narrower than this while the viewport allows it.
    pub const MIN_WIDTH_PX: f32 = 360.0;
    /// Share of the viewport's width the panel takes (mockup C: 62 %).
    pub const WIDTH_RATIO: f32 = 0.62;
    pub const PAD_PX: f32 = 12.0;
    pub const ROW_GAP_PX: f32 = 8.0;
    /// Gap between the anchor's bottom and the panel's top.
    pub const ANCHOR_GAP_PX: f32 = 6.0;
    pub const FIELD_HEIGHT_PX: f32 = 36.0;
    pub const SEND_WIDTH_PX: f32 = 72.0;
    pub const KEY_HEIGHT_PX: f32 = 28.0;
    pub const KEY_GAP_PX: f32 = 6.0;
    /// The widest a weight-1 key gets on a wide panel.
    pub const KEY_UNIT_MAX_PX: f32 = 48.0;
    pub const STATUS_STYLE: TextStyle = TextStyle::LabelSm;
    pub const STATUS_HEIGHT_PX: f32 = 16.0;
    /// A panel at least this wide puts its keys in two rows; a narrower one in three.
    pub const TWO_ROW_MIN_WIDTH_PX: f32 = 520.0;

    /// The panel's height with `key_rows` rows of keys, the viewport allowing.
    pub const fn height_px(key_rows: usize) -> f32 {
        Self::PAD_PX * 2.0
            + Self::FIELD_HEIGHT_PX
            + Self::ROW_GAP_PX
            + (Self::KEY_HEIGHT_PX + Self::ROW_GAP_PX) * key_rows as f32
            + Self::STATUS_HEIGHT_PX
    }

    /// The panel under `anchor` (the header's reply button), its right edge on
    /// the anchor's right edge, kept inside `viewport` (the main terminal's
    /// card): narrower and shifted left when the viewport is too narrow, moved
    /// up when it is too short.
    pub fn new(anchor: Rect, viewport: Rect) -> Self {
        let width = (viewport.width * Self::WIDTH_RATIO)
            .max(Self::MIN_WIDTH_PX)
            .min(viewport.width)
            .max(0.0);
        let key_rows = if width >= Self::TWO_ROW_MIN_WIDTH_PX {
            2
        } else {
            3
        };
        let height = Self::height_px(key_rows).min(viewport.height).max(0.0);
        let right = anchor.right().min(viewport.right());
        let x = (right - width).max(viewport.x);
        let top = anchor.bottom() + Self::ANCHOR_GAP_PX;
        let y = top.min(viewport.bottom() - height).max(viewport.y);
        let frame = Rect::new(x, y, width, height);

        let pad = Self::PAD_PX;
        let inner_x = frame.x + pad;
        let inner_w = (frame.width - pad * 2.0).max(0.0);

        // Row 1: field, send, close.
        let row1_y = frame.y + pad;
        let close_dim = IconButtonSize::Sm.dim_px().min(inner_w);
        let close = Rect::new(
            inner_x + inner_w - close_dim,
            row1_y + (Self::FIELD_HEIGHT_PX - close_dim) / 2.0,
            close_dim,
            close_dim,
        );
        let send_w = Self::SEND_WIDTH_PX.min((inner_w - close_dim - Self::ROW_GAP_PX).max(0.0));
        let send = Rect::new(
            (close.x - Self::ROW_GAP_PX - send_w).max(inner_x),
            row1_y,
            send_w,
            Self::FIELD_HEIGHT_PX,
        );
        let field = Rect::new(
            inner_x,
            row1_y,
            (send.x - Self::ROW_GAP_PX - inner_x).max(0.0),
            Self::FIELD_HEIGHT_PX,
        );

        // The key rows.
        let row2_y = row1_y + Self::FIELD_HEIGHT_PX + Self::ROW_GAP_PX;
        let rows: &[KeyRow] = if key_rows == 2 {
            &WIDE_ROWS
        } else {
            &NARROW_ROWS
        };
        let keys = place_keys(rows, inner_x, inner_w, row2_y);

        // The status line, under the keys.
        let status_y = row2_y + (Self::KEY_HEIGHT_PX + Self::ROW_GAP_PX) * key_rows as f32;
        let status = Rect::new(inner_x, status_y, inner_w, Self::STATUS_HEIGHT_PX);

        Self {
            frame,
            field,
            keys,
            send,
            close,
            status,
            key_rows,
        }
    }
}

/// One frame of the panel. `field` is drawn as it is: its owner keeps its
/// rect equal to `layout.field`.
pub struct RemoteInputPopover<'a> {
    pub layout: &'a RemoteInputPanelLayout,
    pub field: &'a TextField,
    /// `false` greys the key buttons (the peer cannot take replies).
    pub keys_enabled: bool,
    /// `false` greys the `REMOTE_INPUT_EDIT_KEYS` buttons, which `keys_enabled` does not cover.
    pub edit_keys_enabled: bool,
    /// `false` greys the send button (no replies, or an empty field).
    pub send_enabled: bool,
    pub status: Option<&'a StatusLabel>,
}

impl RemoteInputPopover<'_> {
    pub const RADIUS: Radius = Radius::Sm;

    /// `shadow` is the baked `Elevation::Level2` shadow the modals use.
    pub fn draw(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        shadow: &ElevationShadow,
    ) {
        let l = self.layout;
        shadow.draw(canvas, l.frame);
        RoundedRect {
            rect: l.frame,
            radius: Self::RADIUS,
            fill: Some((palette.surface, 1.0)),
            stroke: Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
        }
        .draw(canvas);

        self.field
            .draw(canvas, fonts, palette, &BodyMdCaretMetrics(fonts));

        for (i, (rect, label)) in l.keys.iter().zip(REMOTE_INPUT_KEY_LABELS).enumerate() {
            let enabled = if REMOTE_INPUT_EDIT_KEYS.contains(&i) {
                self.edit_keys_enabled
            } else {
                self.keys_enabled
            };
            draw_button(
                canvas,
                fonts,
                palette,
                &button(*rect, label, ModalButtonKind::Secondary, enabled),
            );
        }
        draw_button(
            canvas,
            fonts,
            palette,
            &button(
                l.send,
                REMOTE_INPUT_SEND_LABEL,
                ModalButtonKind::Primary,
                self.send_enabled,
            ),
        );
        IconButton::new(l.close, IconName::Close)
            .with_size(IconButtonSize::Sm)
            .with_variant(IconButtonVariant::Ghost)
            .with_tint(palette.on_surface)
            .draw(canvas, fonts, palette);

        if let Some(status) = self.status {
            draw_status_label(
                canvas,
                fonts,
                palette,
                l.status,
                status,
                RemoteInputPanelLayout::STATUS_STYLE,
                DotSurface::Panel,
                None,
            );
        }
    }
}

fn button(rect: Rect, label: &str, kind: ModalButtonKind, enabled: bool) -> ModalButton {
    ModalButton {
        rect,
        label: label.to_string(),
        kind,
        enabled,
        focused: false,
        interaction: Default::default(),
    }
}

/// A compact `ModalButton`: its own fill and text colours, an outline for the
/// secondary kind (whose fill is the panel's), dimmed while disabled.
fn draw_button(canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette, b: &ModalButton) {
    let alpha = if b.enabled { 1.0 } else { 0.4 };
    let stroke = (b.kind == ModalButtonKind::Secondary).then_some(StrokeSpec {
        color: palette.outline,
        alpha,
        width_px: 1.0,
    });
    RoundedRect {
        rect: b.rect,
        radius: Radius::Sm,
        fill: Some((b.fill_color(palette), alpha)),
        stroke,
    }
    .draw(canvas);
    let style = TextStyle::LabelMd;
    let lh = style.line_height_px();
    Text::new(
        Rect::new(
            b.rect.x,
            b.rect.y + (b.rect.height - lh) / 2.0,
            b.rect.width,
            lh,
        ),
        b.label.clone(),
        style,
        b.text_color(palette),
    )
    .with_alpha(alpha)
    .with_align(TextAlign::Center)
    .draw(canvas, fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(anchor: Rect, viewport: Rect) -> RemoteInputPanelLayout {
        RemoteInputPanelLayout::new(anchor, viewport)
    }

    fn inside(inner: Rect, outer: Rect) -> bool {
        inner.x >= outer.x - 0.01
            && inner.y >= outer.y - 0.01
            && inner.right() <= outer.right() + 0.01
            && inner.bottom() <= outer.bottom() + 0.01
    }

    #[test]
    fn the_panel_sits_under_its_button_and_inside_the_viewport() {
        let viewport = Rect::new(300.0, 60.0, 900.0, 600.0);
        let anchor = Rect::new(1100.0, 68.0, 84.0, 28.0);
        let l = layout(anchor, viewport);
        assert!((l.frame.right() - anchor.right()).abs() < 0.01);
        assert!(l.frame.y >= anchor.bottom());
        assert!(inside(l.frame, viewport));
        assert!(l.frame.width >= RemoteInputPanelLayout::MIN_WIDTH_PX);
        assert!((l.frame.width - 900.0 * RemoteInputPanelLayout::WIDTH_RATIO).abs() < 0.01);
        for part in [l.field, l.send, l.close, l.status]
            .into_iter()
            .chain(l.keys)
        {
            assert!(inside(part, l.frame), "{part:?} outside {:?}", l.frame);
        }

        // A narrow viewport: the minimum width no longer fits, so the panel
        // shrinks to the viewport instead of spilling out of it.
        let narrow = Rect::new(300.0, 60.0, 320.0, 600.0);
        let anchor = Rect::new(520.0, 68.0, 84.0, 28.0);
        let l = layout(anchor, narrow);
        assert!(inside(l.frame, narrow), "{:?} in {narrow:?}", l.frame);
        assert!(l.frame.y >= anchor.bottom());

        // A short viewport: the panel moves up rather than out of the bottom.
        let short = Rect::new(0.0, 0.0, 900.0, 120.0);
        let anchor = Rect::new(800.0, 60.0, 84.0, 28.0);
        let l = layout(anchor, short);
        assert!(inside(l.frame, short), "{:?} in {short:?}", l.frame);
    }

    fn panel(width: f32) -> RemoteInputPanelLayout {
        // A viewport whose 62 % is `width` (or the minimum when narrower).
        let viewport = Rect::new(0.0, 0.0, width / RemoteInputPanelLayout::WIDTH_RATIO, 600.0);
        layout(Rect::new(viewport.width - 100.0, 8.0, 84.0, 28.0), viewport)
    }

    fn apart(a: Rect, b: Rect) -> bool {
        a.right() <= b.x + 0.01
            || b.right() <= a.x + 0.01
            || a.bottom() <= b.y + 0.01
            || b.bottom() <= a.y + 0.01
    }

    #[test]
    fn the_sixteen_keys_do_not_overlap_at_any_width() {
        // One viewport narrower than the minimum, then panel widths around the breakpoint.
        let squeezed = layout(
            Rect::new(100.0, 8.0, 84.0, 28.0),
            Rect::new(0.0, 0.0, 200.0, 600.0),
        );
        let widths = [360.0, 519.0, 520.0, 744.0, 992.0];
        for l in std::iter::once(squeezed).chain(widths.map(panel)) {
            let width = l.frame.width;
            for (i, a) in l.keys.iter().enumerate() {
                assert!(a.width > 0.0 && a.height > 0.0, "key {i} at {width}");
                assert!(inside(*a, l.frame), "key {i} outside at {width}");
                for b in &l.keys[i + 1..] {
                    assert!(apart(*a, *b), "{a:?} overlaps {b:?} at {width}");
                }
                for other in [l.field, l.send, l.close, l.status] {
                    assert!(apart(*a, other), "{a:?} overlaps {other:?} at {width}");
                }
            }
        }
    }

    #[test]
    fn a_panel_of_520_px_has_two_key_rows_and_a_narrower_one_three() {
        let wide = panel(520.0);
        assert_eq!(wide.key_rows, 2);
        assert!((wide.frame.height - 156.0).abs() < 0.01);
        let narrow = panel(519.0);
        assert_eq!(narrow.key_rows, 3);
        assert!((narrow.frame.height - 192.0).abs() < 0.01);
        assert_eq!(panel(360.0).key_rows, 3);
        for l in [wide, narrow] {
            let rows: std::collections::BTreeSet<i32> = l.keys.iter().map(|k| k.y as i32).collect();
            assert_eq!(rows.len(), l.key_rows);
            let last_row = l.keys.iter().map(|k| k.y).fold(0.0, f32::max);
            assert!(l.status.y >= last_row + RemoteInputPanelLayout::KEY_HEIGHT_PX);
        }
    }

    #[test]
    fn pairs_share_a_column_and_ctrl_c_sits_on_the_bottom_row() {
        for l in [panel(744.0), panel(520.0), panel(360.0)] {
            // (upper, lower): Up/Down, PageUp/PageDown, ScrollUp/ScrollDown, Home/Left, End/Right.
            for (upper, lower) in [(0, 1), (8, 9), (10, 11), (14, 2), (15, 3)] {
                assert!((l.keys[upper].x - l.keys[lower].x).abs() < 0.01);
                assert!((l.keys[upper].width - l.keys[lower].width).abs() < 0.01);
                assert!(l.keys[upper].y < l.keys[lower].y);
            }
            let bottom = l.keys.iter().map(|k| k.y).fold(0.0, f32::max);
            assert!(
                (l.keys[7].y - bottom).abs() < 0.01,
                "Ctrl+C on the bottom row"
            );
            // Ctrl+C is the leftmost key of its row, apart from the erase keys' row.
            assert!(l.keys[7].x <= l.keys[2].x);
            assert!(l.keys[12].y < l.keys[7].y && l.keys[13].y < l.keys[7].y);
        }
    }

    #[test]
    fn every_label_has_room_from_the_minimum_width_up() {
        // Each label's width as `UiFonts::measure` gives it at LabelMd
        // (JetBrains Mono 500, 12 px) over DirectWrite, rounded up, plus 2 px.
        const NEED: [f32; 16] = [
            10.0, 10.0, 10.0, 10.0, 38.0, 24.0, 24.0, 46.0, 31.0, 31.0, 60.0, 60.0, 17.0, 24.0,
            31.0, 24.0,
        ];
        for l in [panel(360.0), panel(519.0), panel(520.0), panel(744.0)] {
            for (i, key) in l.keys.iter().enumerate() {
                assert!(
                    key.width >= NEED[i],
                    "key {i}: {} < {} at {}",
                    key.width,
                    NEED[i],
                    l.frame.width
                );
            }
        }
    }

    #[test]
    fn each_table_places_every_key_exactly_once() {
        for rows in [&WIDE_ROWS[..], &NARROW_ROWS[..]] {
            let mut placed: Vec<usize> = rows
                .iter()
                .flat_map(|row| row.cells.iter().map(|cell| cell.0))
                .collect();
            placed.sort_unstable();
            assert_eq!(placed, (0..16).collect::<Vec<_>>());
        }
    }

    struct FakeShadows;

    impl noriba_render::ShadowFactory for FakeShadows {
        fn create_shadow(
            &mut self,
            _spec: &noriba_render::ShadowSpec,
        ) -> Result<noriba_render::ShadowId, noriba_render::RenderError> {
            Ok(noriba_render::ShadowId(1))
        }
    }

    #[test]
    fn each_enabled_flag_greys_only_its_own_keys() {
        use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};

        let fonts = UiFonts::new(std::rc::Rc::new(FakeFontLoader::new())).expect("ui fonts");
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        let shadow = ElevationShadow::new_baked(
            &mut FakeShadows,
            crate::tokens::Elevation::Level2,
            8.0,
            &palette,
        )
        .expect("bake");
        let l = panel(744.0);
        let field = TextField::new(l.field, "");
        for (keys, edit) in [(true, false), (false, true)] {
            let mut canvas = RecordingCanvas::new(1.0);
            RemoteInputPopover {
                layout: &l,
                field: &field,
                keys_enabled: keys,
                edit_keys_enabled: edit,
                send_enabled: true,
                status: None,
            }
            .draw(&mut canvas, &fonts, &palette, &shadow);
            for (i, label) in REMOTE_INPUT_KEY_LABELS.iter().enumerate() {
                let alpha = canvas
                    .cmds
                    .iter()
                    .find_map(|cmd| match cmd {
                        DrawCmd::Text { text, color, .. } if text == label => Some(color.a),
                        _ => None,
                    })
                    .expect(label);
                // Backspace, Delete, Home, End: written out, not read from the constant.
                let enabled = if (12..16).contains(&i) { edit } else { keys };
                assert_eq!(alpha > 0.9, enabled, "{label}: alpha {alpha}");
            }
        }
    }
}
