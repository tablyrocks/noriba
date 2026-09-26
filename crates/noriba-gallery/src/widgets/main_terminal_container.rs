//! The focused terminal window (spec §3.2 #12). Same dark card language
//! as PreviewCard but at full resolution, with a taller header carrying
//! the session name as a teal pill.

use crate::primitives::{IconName, InteractionState, Rect, hit_test_rounded_rect};
use crate::text_layout::TextMeasure;
use crate::tokens::{Radius, TextStyle};
use crate::widgets::{IconButton, IconButtonSize, IconButtonVariant, TerminalBackdrop};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainTerminalContainerHit {
    Close,
    /// The terminal viewport — P3 routes clicks here into selection /
    /// mouse-reporting.
    Body,
}

/// v0.4.6: one line of status text drawn in the header, 8px right of the
/// `name_pill`, derived from `SessionStatus` by `noriba-gui`'s
/// `main_terminal_status_label` (that conversion cannot live here —
/// `SessionStatus` lives in `noriba-gui`, and the dependency direction
/// only runs `noriba-gui` -> `noriba-gallery`, never the reverse; see
/// `PreviewStatusOverlay`'s identical split).
#[derive(Debug, Clone, PartialEq)]
pub struct StatusLabel {
    pub text: String,
    pub color: (u8, u8, u8, u8),
}

#[derive(Debug, Clone)]
pub struct MainTerminalContainer {
    pub rect: Rect,
    pub session_name: String,
    pub close_state: InteractionState,
    /// v0.4.6: header status label. `None` hides it entirely.
    pub status_label: Option<StatusLabel>,
}

impl MainTerminalContainer {
    /// Mockup's `h-11`.
    pub const HEADER_HEIGHT_PX: f32 = 44.0;
    pub const PAD_X: f32 = 16.0;
    pub const NAME_PILL_HEIGHT_PX: f32 = 26.0;
    pub const NAME_PILL_PAD_X: f32 = 12.0;
    pub const RADIUS: Radius = Radius::Default;
    pub const NAME_STYLE: TextStyle = TextStyle::LabelMd;
    /// Uniform inset from `body_rect` on every side used to keep the
    /// terminal grid clear of the card's rounded bottom corners.
    /// A rectangular grid whose bottom-left / bottom-right corners fall
    /// inside a radius-R rounded rect must be inset by at least
    /// `R * (1 - 1/√2) ≈ 0.293 · R`; with `RADIUS::Default` = 20 DIP
    /// that lower bound is ≈ 5.86 DIP. 10 DIP leaves visual and
    /// glyph-antialias margin above the touch-the-arc point, on all
    /// four sides for consistent breathing room (the top edge is
    /// geometrically flush with the header but paying the same padding
    /// there matches the sides).
    pub const BODY_PADDING_PX: f32 = 10.0;

    /// Gap between `name_pill`'s right edge and the status label's left edge.
    pub const STATUS_LABEL_GAP_PX: f32 = 8.0;
    pub const STATUS_LABEL_STYLE: TextStyle = TextStyle::LabelSm;

    pub fn new(rect: Rect, session_name: impl Into<String>) -> Self {
        Self {
            rect,
            session_name: session_name.into(),
            close_state: InteractionState::Idle,
            status_label: None,
        }
    }

    pub fn with_close_state(mut self, state: InteractionState) -> Self {
        self.close_state = state;
        self
    }

    /// v0.4.6: sets the header status label. `None` hides it.
    pub fn with_status_label(mut self, label: Option<StatusLabel>) -> Self {
        self.status_label = label;
        self
    }

    pub fn header_rect(&self) -> Rect {
        Rect::new(
            self.rect.x,
            self.rect.y,
            self.rect.width,
            Self::HEADER_HEIGHT_PX,
        )
    }

    pub fn body_rect(&self) -> Rect {
        Rect::new(
            self.rect.x,
            self.rect.y + Self::HEADER_HEIGHT_PX,
            self.rect.width,
            (self.rect.height - Self::HEADER_HEIGHT_PX).max(0.0),
        )
    }

    /// `body_rect` shrunk by `BODY_PADDING_PX` on every side — the
    /// safe zone the terminal grid should paint into so it clears the
    /// card's rounded bottom corners. Callers size cols/rows to this
    /// rect and centre the grid inside it, not inside the raw
    /// `body_rect`; the leftover strip between the two is visible as
    /// the card's own dark fill and softens the transition from
    /// header pill to grid content.
    pub fn grid_area_rect(&self) -> Rect {
        let body = self.body_rect();
        let pad = Self::BODY_PADDING_PX;
        Rect::new(
            body.x + pad,
            body.y + pad,
            (body.width - pad * 2.0).max(0.0),
            (body.height - pad * 2.0).max(0.0),
        )
    }

    pub fn name_pill_rect(&self, m: &dyn TextMeasure) -> Rect {
        let header = self.header_rect();
        let pill_x = header.x + Self::PAD_X;
        // Cap the pill so it can never overlap the close button — leave
        // one `PAD_X` gap between the pill's right edge and the close
        // button's left edge. Without this cap the pill would inherit
        // the raw text width and, for a long session name (typical of
        // `C:\WINDOWS\System32\WindowsPowerShell\v1.0\powershell.exe`)
        // against a narrow container (e.g. after a splitter drag right),
        // spill past the close button and, at the extreme, out of the
        // container itself. `Text` inside the pill elides to its own
        // rect so shrinking the pill also shrinks the visible text.
        let close_x = self.close_button().rect.x;
        let available = (close_x - pill_x - Self::PAD_X).max(0.0);
        let natural = m.measure(Self::NAME_STYLE, &self.session_name) + Self::NAME_PILL_PAD_X * 2.0;
        let width = natural.min(available);
        Rect::new(
            pill_x,
            header.y + (header.height - Self::NAME_PILL_HEIGHT_PX) / 2.0,
            width,
            Self::NAME_PILL_HEIGHT_PX,
        )
    }

    /// v0.4.6: `Some` only while `status_label` is set — positioned
    /// `STATUS_LABEL_GAP_PX` to the right of `name_pill_rect`, vertically
    /// centred with it, and clamped so it never collides with the close
    /// button (mirrors `name_pill_rect`'s own clamp against the close
    /// button).
    pub fn status_label_rect(&self, m: &dyn TextMeasure) -> Option<Rect> {
        let label = self.status_label.as_ref()?;
        let pill = self.name_pill_rect(m);
        let close_x = self.close_button().rect.x;
        let x = pill.right() + Self::STATUS_LABEL_GAP_PX;
        let available = (close_x - Self::PAD_X - x).max(0.0);
        let width = m
            .measure(Self::STATUS_LABEL_STYLE, &label.text)
            .min(available);
        let lh = Self::STATUS_LABEL_STYLE.line_height_px();
        Some(Rect::new(x, pill.y + (pill.height - lh) / 2.0, width, lh))
    }

    pub fn close_button(&self) -> IconButton {
        let header = self.header_rect();
        let dim = IconButtonSize::Sm.dim_px();
        IconButton::new(
            Rect::new(
                header.right() - Self::PAD_X - dim,
                header.y + (header.height - dim) / 2.0,
                dim,
                dim,
            ),
            IconName::Close,
        )
        .with_size(IconButtonSize::Sm)
        .with_variant(IconButtonVariant::Ghost)
        .with_state(self.close_state)
    }

    pub fn backdrop(&self) -> TerminalBackdrop {
        TerminalBackdrop::new(self.body_rect(), TextStyle::CodeBody)
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<MainTerminalContainerHit> {
        let close = self.close_button().rect;
        if hit_test_rounded_rect(&close, Radius::Full.px(close.height), point) {
            return Some(MainTerminalContainerHit::Close);
        }
        let body = self.body_rect();
        if point.0 >= body.x
            && point.0 <= body.right()
            && point.1 >= body.y
            && point.1 <= body.bottom()
        {
            return Some(MainTerminalContainerHit::Body);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_layout::FixedAdvance;

    fn container() -> MainTerminalContainer {
        MainTerminalContainer::new(Rect::new(0.0, 0.0, 900.0, 500.0), "Next.js :3000")
    }

    #[test]
    fn header_and_body_tile_the_container() {
        let c = container();
        assert_eq!(
            c.header_rect().height,
            MainTerminalContainer::HEADER_HEIGHT_PX
        );
        assert_eq!(c.header_rect().bottom(), c.body_rect().y);
        assert_eq!(c.body_rect().bottom(), c.rect.bottom());
    }

    #[test]
    fn name_pill_hugs_the_label_with_padding_on_both_sides() {
        let m = FixedAdvance::new(10.0);
        let c = container();
        let pill = c.name_pill_rect(&m);
        let text = m.measure(MainTerminalContainer::NAME_STYLE, "Next.js :3000");
        assert_eq!(
            pill.width,
            text + MainTerminalContainer::NAME_PILL_PAD_X * 2.0
        );
        assert_eq!(pill.x, MainTerminalContainer::PAD_X);
    }

    #[test]
    fn name_pill_clamps_when_it_would_collide_with_the_close_button() {
        // A narrow container with a session name longer than the header
        // can fit. Without the clamp the pill's raw text-width would
        // extend past — or right through — the close button; with the
        // clamp it stops one PAD_X short of the close button's left
        // edge. Regression for the splitter-drag overflow (2026-09-15).
        let m = FixedAdvance::new(10.0);
        let narrow = MainTerminalContainer::new(
            Rect::new(0.0, 0.0, 300.0, 500.0),
            "C:\\WINDOWS\\System32\\WindowsPowerShell\\v1.0\\powershell.exe",
        );
        let pill = narrow.name_pill_rect(&m);
        let close_x = narrow.close_button().rect.x;
        assert!(pill.right() <= close_x - MainTerminalContainer::PAD_X + 0.01);
    }

    #[test]
    fn close_button_sits_at_the_right_of_the_header() {
        let c = container();
        let b = c.close_button().rect;
        assert_eq!(b.right(), 900.0 - MainTerminalContainer::PAD_X);
        assert!(b.y >= c.header_rect().y && b.bottom() <= c.header_rect().bottom());
    }

    #[test]
    fn backdrop_fills_the_body() {
        let c = container();
        assert_eq!(c.backdrop().rect, c.body_rect());
    }

    #[test]
    fn hit_test_close_beats_body_and_the_header_is_inert() {
        let c = container();
        let b = c.close_button().rect;
        assert_eq!(
            c.hit_test((b.x + b.width / 2.0, b.y + b.height / 2.0)),
            Some(MainTerminalContainerHit::Close)
        );
        assert_eq!(
            c.hit_test((400.0, 300.0)),
            Some(MainTerminalContainerHit::Body)
        );
        // Header, but not on the close button: nothing to click.
        assert_eq!(c.hit_test((400.0, 10.0)), None);
    }

    #[test]
    fn status_label_rect_is_none_without_a_label() {
        assert!(
            container()
                .status_label_rect(&FixedAdvance::new(10.0))
                .is_none()
        );
    }

    #[test]
    fn status_label_rect_sits_gap_right_of_the_name_pill_and_is_vertically_centred() {
        let m = FixedAdvance::new(10.0);
        let c = container().with_status_label(Some(StatusLabel {
            text: "running".into(),
            color: (0, 0, 0, 255),
        }));
        let pill = c.name_pill_rect(&m);
        let label = c.status_label_rect(&m).expect("label rect present");
        assert_eq!(
            label.x,
            pill.right() + MainTerminalContainer::STATUS_LABEL_GAP_PX
        );
        assert_eq!(
            label.y + label.height / 2.0,
            pill.y + pill.height / 2.0,
            "label vertically centred on the pill"
        );
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::legacy::legacy_ctx;
    use crate::primitives::{DrawError, ElevationShadow, RoundedRect, StrokeSpec, Text};
    use crate::tokens::{Palette, Rgb};
    use crate::ui_fonts::UiFonts;
    use noriba_render::Canvas;

    impl MainTerminalContainer {
        /// Shadow + card fill + header band — everything that must be
        /// painted BEFORE the body (real grid or fake backdrop). Split out
        /// so `noriba-gui`'s P3 draw walk can inject `GridPainter`'s real
        /// grid between this and `draw_above_body` (see `draw` below for
        /// the gallery's own fake-grid composition of the same halves).
        ///
        /// `glow` must be an `Elevation::TerminalGlow` shadow baked at
        /// `Radius::Default` (20px) before the frame started.
        pub fn draw_below_body(
            &self,
            canvas: &mut dyn Canvas,
            _fonts: &UiFonts,
            palette: &Palette,
            glow: &ElevationShadow,
        ) -> Result<(), DrawError> {
            // Bridge (Task 10 -> Task 11): the body still draws through the
            // legacy D2D hatch.
            let ctx = &legacy_ctx(canvas);
            glow.draw(ctx, self.rect)?;
            RoundedRect {
                rect: self.rect,
                radius: Self::RADIUS,
                fill: Some((palette.terminal_bg, 1.0)),
                stroke: None,
            }
            .draw(ctx)?;

            // Same clip-then-paint-the-whole-card idiom as PreviewCard, so
            // the header band inherits the container's rounded top corners.
            crate::widgets::draw_clipped_header_band(
                canvas,
                self.rect,
                self.header_rect(),
                Self::RADIUS,
                palette.terminal_header,
            );
            Ok(())
        }

        /// Name pill + close button + border — everything painted AFTER
        /// the body, over whatever grid `draw_below_body`'s caller drew
        /// in between.
        pub fn draw_above_body(
            &self,
            canvas: &mut dyn Canvas,
            fonts: &UiFonts,
            palette: &Palette,
        ) -> Result<(), DrawError> {
            // Bridge (Task 10 -> Task 11): the body still draws through the
            // legacy D2D hatch; only the migrated children take `canvas` / `ui`.
            let ctx = &legacy_ctx(canvas);
            let ui = fonts;
            let fonts = ui.legacy();
            // Session-name pill: dark teal chip with a teal hairline,
            // matching the mockup's `bg-teal-950/80 border-teal-500/40`.
            let pill = self.name_pill_rect(fonts);
            RoundedRect {
                rect: pill,
                radius: Radius::Full,
                fill: Some((palette.on_teal, 0.8)),
                stroke: Some(StrokeSpec {
                    color: palette.primary_teal,
                    alpha: 0.4,
                    width_px: 1.0,
                }),
            }
            .draw(ctx)?;
            let lh = Self::NAME_STYLE.line_height_px();
            Text::new(
                Rect::new(
                    pill.x + Self::NAME_PILL_PAD_X,
                    pill.y + (pill.height - lh) / 2.0,
                    (pill.width - Self::NAME_PILL_PAD_X * 2.0).max(0.0),
                    lh,
                ),
                self.session_name.clone(),
                Self::NAME_STYLE,
                palette.primary_teal_soft,
            )
            .draw(ctx, fonts)?;

            if let (Some(label), Some(label_rect)) =
                (&self.status_label, self.status_label_rect(fonts))
            {
                let (r, g, b, _) = label.color;
                Text::new(
                    label_rect,
                    label.text.clone(),
                    Self::STATUS_LABEL_STYLE,
                    Rgb::new(r, g, b),
                )
                .draw(ctx, fonts)?;
            }

            self.close_button()
                .with_tint(palette.terminal_fg)
                .draw(canvas, ui, palette);

            // Border last so it sits over both the band and the grid.
            RoundedRect {
                rect: self.rect,
                radius: Self::RADIUS,
                fill: None,
                stroke: Some(StrokeSpec {
                    color: palette.terminal_border,
                    alpha: 1.0,
                    width_px: 1.0,
                }),
            }
            .draw(ctx)?;
            Ok(())
        }

        /// `glow` must be an `Elevation::TerminalGlow` shadow baked at
        /// `Radius::Default` (20px) before the frame started. Convenience
        /// wrapper used by the gallery bin, which has no real grid to
        /// inject — it draws the same fake `TerminalBackdrop` P2 always
        /// drew between the two halves.
        pub fn draw(
            &self,
            canvas: &mut dyn Canvas,
            fonts: &UiFonts,
            palette: &Palette,
            glow: &ElevationShadow,
        ) -> Result<(), DrawError> {
            self.draw_below_body(canvas, fonts, palette, glow)?;
            self.backdrop()
                .draw(&legacy_ctx(canvas), fonts.legacy(), palette)?;
            self.draw_above_body(canvas, fonts, palette)
        }
    }
}
