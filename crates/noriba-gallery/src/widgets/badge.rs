//! Small count-badge pill (spec §3.2 #3). Rendered as a mint-tinted
//! pill with a JetBrains Mono LabelSm bold digit inside. Width is
//! caller-supplied; `preferred_width` gives a sensible minimum for a
//! given digit count.

use crate::primitives::Rect;
use crate::text_layout::TextMeasure;
use crate::tokens::TextStyle;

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

    /// Minimum width to fit `count`, with 8px of horizontal padding on each
    /// side. Measured rather than estimated: a badge that under-sizes its
    /// own digits would elide them.
    pub fn preferred_width(count: u32, m: &dyn TextMeasure) -> f32 {
        16.0 + m.measure(TextStyle::LabelSm, &count.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_layout::FixedAdvance;

    #[test]
    fn preferred_width_grows_with_digits() {
        let m = FixedAdvance::new(7.0);
        assert!(Badge::preferred_width(9, &m) < Badge::preferred_width(10, &m));
        assert!(Badge::preferred_width(99, &m) < Badge::preferred_width(100, &m));
    }

    #[test]
    fn preferred_width_for_zero_is_single_digit_wide() {
        let m = FixedAdvance::new(7.0);
        assert_eq!(Badge::preferred_width(0, &m), Badge::preferred_width(1, &m));
    }

    #[test]
    fn preferred_width_at_least_covers_horizontal_padding() {
        // 16px of padding + at least one digit worth of glyph.
        let m = FixedAdvance::new(7.0);
        assert!(Badge::preferred_width(1, &m) > 16.0);
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::legacy::{legacy, legacy_ctx};
    use crate::primitives::{RoundedRect, Text};
    use crate::tokens::{Palette, Radius};
    use crate::ui_fonts::UiFonts;
    use noriba_render::Canvas;

    impl Badge {
        pub fn draw(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
            let ctx = legacy_ctx(canvas);
            // 1) Mint-subtle chip.
            legacy(
                canvas,
                RoundedRect {
                    rect: self.rect,
                    radius: Radius::Full,
                    fill: Some((palette.surface_mint_subtle, 1.0)),
                    stroke: None,
                }
                .draw(&ctx),
            );

            // 2) Digit, centred by positioning. DirectWrite lays text out
            //    from the leading edge and neither `Text` nor
            //    `LegacyFontLoader::text_format` sets an alignment, so a
            //    full-width rect puts the digit against the left edge.
            //    Measuring and centring the rect is what actually centres
            //    it — and it is cheap now that measurement is real.
            let label = format!("{}", self.count);
            let label_w = fonts.measure(TextStyle::LabelSm, &label);
            let lh = TextStyle::LabelSm.line_height_px();
            let text_rect = Rect::new(
                self.rect.x + (self.rect.width - label_w).max(0.0) / 2.0,
                self.rect.y + (self.rect.height - lh) / 2.0,
                label_w.min(self.rect.width),
                lh,
            );
            let text = Text::new(text_rect, label, TextStyle::LabelSm, palette.primary_teal);
            legacy(canvas, text.draw(&ctx, fonts.legacy()));
        }
    }
}
