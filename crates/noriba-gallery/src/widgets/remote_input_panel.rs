//! v0.5.17: the reply panel that floats under a remote terminal's `⌨ Type`
//! header button (spec §2.2, mockup C). `RemoteInputPanelLayout` is the single
//! source of every part's rect (the app's hit map, click routing and IME caret
//! all read it); `RemoteInputPopover` paints one frame of it. Pure Canvas
//! drawing, so it compiles and draws on every target.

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

/// The key buttons' labels, in button order (↑ ↓ ← → Enter Esc Tab Ctrl+C PgUp PgDn Scroll ▲ Scroll ▼).
pub const REMOTE_INPUT_KEY_LABELS: [&str; 12] = [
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
];

/// The send button's label.
pub const REMOTE_INPUT_SEND_LABEL: &str = "Send";

/// Relative widths of the key buttons:
/// Row 1 (8 keys): the arrows are narrow, the named keys get room for their label.
const ROW1_WEIGHTS: [f32; 8] = [1.0, 1.0, 1.0, 1.0, 1.6, 1.2, 1.2, 1.8];
/// Row 2 (4 keys): PageUp/PageDown, and slightly wider scroll buttons.
const ROW2_WEIGHTS: [f32; 4] = [1.0, 1.0, 1.2, 1.2];

/// Every part of the panel, in the same coordinates as the anchor.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RemoteInputPanelLayout {
    pub frame: Rect,
    /// The one-line text field.
    pub field: Rect,
    /// The key buttons, in `REMOTE_INPUT_KEY_LABELS` order.
    pub keys: [Rect; 12],
    pub send: Rect,
    /// The close button.
    pub close: Rect,
    /// The one line that says how the last reply went (or why none can go).
    pub status: Rect,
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
    pub const HEIGHT_PX: f32 = Self::PAD_PX * 2.0
        + Self::FIELD_HEIGHT_PX
        + Self::ROW_GAP_PX
        + Self::KEY_HEIGHT_PX
        + Self::ROW_GAP_PX
        + Self::KEY_HEIGHT_PX
        + Self::ROW_GAP_PX
        + Self::STATUS_HEIGHT_PX;

    /// The panel under `anchor` (the header's reply button), its right edge on
    /// the anchor's right edge, kept inside `viewport` (the main terminal's
    /// card): narrower and shifted left when the viewport is too narrow, moved
    /// up when it is too short.
    pub fn new(anchor: Rect, viewport: Rect) -> Self {
        let width = (viewport.width * Self::WIDTH_RATIO)
            .max(Self::MIN_WIDTH_PX)
            .min(viewport.width)
            .max(0.0);
        let height = Self::HEIGHT_PX.min(viewport.height).max(0.0);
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

        // Row 2: the eight upper keys, left to right.
        let row2_y = row1_y + Self::FIELD_HEIGHT_PX + Self::ROW_GAP_PX;
        let gaps1 = Self::KEY_GAP_PX * (ROW1_WEIGHTS.len() - 1) as f32;
        let total_weight1: f32 = ROW1_WEIGHTS.iter().sum();
        let unit1 = ((inner_w - gaps1).max(0.0) / total_weight1).min(Self::KEY_UNIT_MAX_PX);
        let mut keys = [Rect::default(); 12];
        let mut kx1 = inner_x;
        for (slot, weight) in keys[..8].iter_mut().zip(ROW1_WEIGHTS) {
            *slot = Rect::new(kx1, row2_y, unit1 * weight, Self::KEY_HEIGHT_PX);
            kx1 += unit1 * weight + Self::KEY_GAP_PX;
        }

        // Row 3: the four lower keys, left to right.
        let row3_y = row2_y + Self::KEY_HEIGHT_PX + Self::ROW_GAP_PX;
        let gaps2 = Self::KEY_GAP_PX * (ROW2_WEIGHTS.len() - 1) as f32;
        let total_weight2: f32 = ROW2_WEIGHTS.iter().sum();
        let unit2 = ((inner_w - gaps2).max(0.0) / total_weight2).min(Self::KEY_UNIT_MAX_PX * 2.0);
        let mut kx2 = inner_x;
        for (slot, weight) in keys[8..12].iter_mut().zip(ROW2_WEIGHTS) {
            *slot = Rect::new(kx2, row3_y, unit2 * weight, Self::KEY_HEIGHT_PX);
            kx2 += unit2 * weight + Self::KEY_GAP_PX;
        }

        // Row 4: the status line.
        let row4_y = row3_y + Self::KEY_HEIGHT_PX + Self::ROW_GAP_PX;
        let status = Rect::new(inner_x, row4_y, inner_w, Self::STATUS_HEIGHT_PX);

        Self {
            frame,
            field,
            keys,
            send,
            close,
            status,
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

        for (rect, label) in l.keys.iter().zip(REMOTE_INPUT_KEY_LABELS) {
            draw_button(
                canvas,
                fonts,
                palette,
                &button(*rect, label, ModalButtonKind::Secondary, self.keys_enabled),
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

    #[test]
    fn the_twelve_key_buttons_do_not_overlap_and_sit_in_two_rows() {
        for width in [200.0, 360.0, 580.0, 1600.0] {
            let viewport = Rect::new(0.0, 0.0, width, 600.0);
            let anchor = Rect::new(width - 100.0, 8.0, 84.0, 28.0);
            let l = layout(anchor, viewport);
            assert_eq!(l.keys.len(), 12);
            for key in &l.keys[..8] {
                assert!((key.y - l.keys[0].y).abs() < 0.01, "upper row on row2_y");
            }
            for key in &l.keys[8..12] {
                assert!((key.y - l.keys[8].y).abs() < 0.01, "lower row on row3_y");
            }
            assert!(
                l.keys[8].y >= l.keys[0].bottom() + RemoteInputPanelLayout::ROW_GAP_PX - 0.01,
                "lower row below upper row"
            );
            assert!(
                l.status.y >= l.keys[8].bottom() + RemoteInputPanelLayout::ROW_GAP_PX - 0.01,
                "status below lower row"
            );

            for (i, a) in l.keys.iter().enumerate() {
                assert!(a.width > 0.0 && a.height > 0.0);
                for b in &l.keys[i + 1..] {
                    let apart = a.right() <= b.x + 0.01
                        || b.right() <= a.x + 0.01
                        || a.bottom() <= b.y + 0.01
                        || b.bottom() <= a.y + 0.01;
                    assert!(apart, "{a:?} overlaps {b:?} at width {width}");
                }
                for other in [l.field, l.send, l.close, l.status] {
                    let apart = a.right() <= other.x + 0.01
                        || other.right() <= a.x + 0.01
                        || a.bottom() <= other.y + 0.01
                        || other.bottom() <= a.y + 0.01;
                    assert!(apart, "{a:?} overlaps {other:?} at width {width}");
                }
            }
        }
    }
}
