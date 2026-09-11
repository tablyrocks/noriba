//! The focused terminal window (spec §3.2 #12). Same dark card language
//! as PreviewCard but at full resolution, with a taller header carrying
//! the session name as a teal pill.

use crate::primitives::{IconName, InteractionState, Rect, hit_test_rounded_rect};
use crate::tokens::{Radius, TextStyle};
use crate::widgets::{
    IconButton, IconButtonSize, IconButtonVariant, ScaledTerminalRenderer, approx_text_width,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainTerminalContainerHit {
    Close,
    /// The terminal viewport — P3 routes clicks here into selection /
    /// mouse-reporting.
    Body,
}

#[derive(Debug, Clone)]
pub struct MainTerminalContainer {
    pub rect: Rect,
    pub session_name: String,
    pub close_state: InteractionState,
}

impl MainTerminalContainer {
    /// Mockup's `h-11`.
    pub const HEADER_HEIGHT_PX: f32 = 44.0;
    pub const PAD_X: f32 = 16.0;
    pub const NAME_PILL_HEIGHT_PX: f32 = 26.0;
    pub const NAME_PILL_PAD_X: f32 = 12.0;
    pub const RADIUS: Radius = Radius::Default;
    pub const NAME_STYLE: TextStyle = TextStyle::LabelMd;

    pub fn new(rect: Rect, session_name: impl Into<String>) -> Self {
        Self {
            rect,
            session_name: session_name.into(),
            close_state: InteractionState::Idle,
        }
    }

    pub fn with_close_state(mut self, state: InteractionState) -> Self {
        self.close_state = state;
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

    pub fn name_pill_rect(&self) -> Rect {
        let header = self.header_rect();
        let width =
            approx_text_width(Self::NAME_STYLE, &self.session_name) + Self::NAME_PILL_PAD_X * 2.0;
        Rect::new(
            header.x + Self::PAD_X,
            header.y + (header.height - Self::NAME_PILL_HEIGHT_PX) / 2.0,
            width,
            Self::NAME_PILL_HEIGHT_PX,
        )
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

    /// Full resolution — this is the focused terminal.
    pub fn terminal_renderer(&self) -> ScaledTerminalRenderer {
        ScaledTerminalRenderer::new(self.body_rect(), 1.0)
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
        let c = container();
        let pill = c.name_pill_rect();
        let text = approx_text_width(MainTerminalContainer::NAME_STYLE, "Next.js :3000");
        assert_eq!(
            pill.width,
            text + MainTerminalContainer::NAME_PILL_PAD_X * 2.0
        );
        assert_eq!(pill.x, MainTerminalContainer::PAD_X);
    }

    #[test]
    fn close_button_sits_at_the_right_of_the_header() {
        let c = container();
        let b = c.close_button().rect;
        assert_eq!(b.right(), 900.0 - MainTerminalContainer::PAD_X);
        assert!(b.y >= c.header_rect().y && b.bottom() <= c.header_rect().bottom());
    }

    #[test]
    fn terminal_renderer_is_unscaled_and_fills_the_body() {
        let c = container();
        assert_eq!(c.terminal_renderer().scale, 1.0);
        assert_eq!(c.terminal_renderer().rect, c.body_rect());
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
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, ElevationShadow, RoundedRect, StrokeSpec, Text};
    use crate::tokens::Palette;
    use crate::widgets::FakeGridSample;
    use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, ID2D1DeviceContext,
    };

    impl MainTerminalContainer {
        /// Same clip-then-paint-the-whole-card idiom as PreviewCard, so
        /// the header band inherits the container's rounded top corners.
        fn draw_header_band(
            &self,
            ctx: &ID2D1DeviceContext,
            palette: &Palette,
        ) -> Result<(), DrawError> {
            let header = self.header_rect();
            let clip = D2D_RECT_F {
                left: header.x,
                top: header.y,
                right: header.right(),
                bottom: header.bottom(),
            };
            unsafe { ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
            let result = RoundedRect {
                rect: self.rect,
                radius: Self::RADIUS,
                fill: Some((palette.terminal_header, 1.0)),
                stroke: None,
            }
            .draw(ctx);
            unsafe { ctx.PopAxisAlignedClip() };
            result
        }

        /// `glow` must be an `Elevation::TerminalGlow` shadow baked at
        /// `Radius::Default` (20px) before the frame started.
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            sample: &FakeGridSample,
            glow: &ElevationShadow,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            glow.draw(ctx, self.rect)?;
            RoundedRect {
                rect: self.rect,
                radius: Self::RADIUS,
                fill: Some((palette.terminal_bg, 1.0)),
                stroke: None,
            }
            .draw(ctx)?;

            self.terminal_renderer()
                .draw(ctx, fonts, palette, sample, dpi_scale)?;

            self.draw_header_band(ctx, palette)?;

            // Session-name pill: dark teal chip with a teal hairline,
            // matching the mockup's `bg-teal-950/80 border-teal-500/40`.
            let pill = self.name_pill_rect();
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
            .draw(ctx, fonts, dpi_scale)?;

            self.close_button()
                .with_tint(palette.terminal_fg)
                .draw(ctx, fonts, palette, dpi_scale)?;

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
    }
}
