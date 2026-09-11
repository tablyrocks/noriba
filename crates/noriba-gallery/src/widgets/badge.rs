//! Small count-badge pill (spec §3.2 #3). Rendered as a mint-tinted
//! pill with a JetBrains Mono LabelSm bold digit inside. Width is
//! caller-supplied; `preferred_width` gives a sensible minimum for a
//! given digit count.

use crate::primitives::Rect;

#[derive(Debug, Clone, Copy)]
pub struct Badge {
    pub rect: Rect,
    pub count: u32,
}

impl Badge {
    /// Nominal badge height (spec §6.3 — small pill, matches LabelSm
    /// line-height with vertical breathing room).
    pub const HEIGHT_PX: f32 = 20.0;

    pub fn new(rect: Rect, count: u32) -> Self {
        Self { rect, count }
    }

    /// Minimum width to fit `count` at LabelSm mono size, with 8px h-pad
    /// on each side. Kept as a static helper so a parent widget can size
    /// its layout row before it knows the actual `Badge` `Rect` (e.g.
    /// ProjectNode allocating trailing space for the badge).
    pub fn preferred_width(count: u32) -> f32 {
        let digits = if count == 0 {
            1
        } else {
            count.checked_ilog10().unwrap_or(0) + 1
        };
        // JetBrains Mono LabelSm (11px, 500 weight) ≈ 7px per digit.
        16.0 + digits as f32 * 7.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferred_width_grows_with_digits() {
        assert!(Badge::preferred_width(9) < Badge::preferred_width(10));
        assert!(Badge::preferred_width(99) < Badge::preferred_width(100));
    }

    #[test]
    fn preferred_width_for_zero_is_single_digit_wide() {
        assert_eq!(Badge::preferred_width(0), Badge::preferred_width(1));
    }

    #[test]
    fn preferred_width_at_least_covers_horizontal_padding() {
        // 16px of padding + at least one digit worth of glyph.
        assert!(Badge::preferred_width(1) > 16.0);
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, RoundedRect, Text};
    use crate::tokens::{Palette, Radius, TextStyle};
    use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

    impl Badge {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            // 1) Mint-subtle chip.
            RoundedRect {
                rect: self.rect,
                radius: Radius::Full,
                fill: Some((palette.surface_mint_subtle, 1.0)),
                stroke: None,
            }
            .draw(ctx)?;

            // 2) Centered digit glyph. DirectWrite handles alignment via
            //    the text_format the caller stored on FontLoader; here we
            //    just size the rect vertically to the badge's height and
            //    trust the LabelSm line-height to sit visually centered.
            let label = format!("{}", self.count);
            let text_rect = Rect::new(
                self.rect.x,
                self.rect.y + (self.rect.height - TextStyle::LabelSm.line_height_px()) / 2.0,
                self.rect.width,
                TextStyle::LabelSm.line_height_px(),
            );
            let text = Text::new(text_rect, label, TextStyle::LabelSm, palette.primary_teal);
            text.draw(ctx, fonts, dpi_scale)
        }
    }
}
