//! A dark, terminal-looking backdrop for the preview and main terminal
//! cards (spec §5).
//!
//! Not a renderer. Its only job is to give the card chrome — header strip,
//! close button, accent bar, border, glow — something to be judged
//! against. Real grid rendering belongs to `noriba-render`, which cannot
//! be nested inside another frame until P2.5 splits frame ownership out of
//! it; the previous attempt at reimplementing the cell loop here produced
//! a worse renderer and a hardcoded cell width that overlapped its own
//! lines.
//!
//! **Precondition:** the caller MUST have already painted the body's
//! background (typically as part of the card's own `RoundedRect` fill).
//! Previously this widget also filled the body with a plain rectangle,
//! which was redundant with the caller's fill AND squared off the card's
//! rounded bottom corners (fix/card-bottom-corners, 2026-09-14). The
//! caller's rounded fill is what gives the bottom corners the right
//! shape; this widget only draws sample lines on top of it.

use crate::primitives::Rect;
use crate::tokens::TextStyle;

/// Which palette colour a sample line is drawn in. Three tones is enough
/// to read as terminal output without pretending to be SGR support.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackdropTone {
    Body,
    Mint,
    Sky,
}

/// Canned output.
///
/// Every line is kept to 22 graphemes or fewer so it fits the NARROWEST
/// consumer without eliding. The standalone `PreviewCard` in the gallery
/// is 180px wide, leaving 164px inside the padding; at `LabelSm` (11px
/// JetBrains Mono, 6.6px advance) that is ~24 characters. `Text` elides
/// from the middle now, and a mid-string ellipsis in terminal output
/// would read as a rendering fault rather than as design.
///
/// The focused terminal is far wider and will show these short lines with
/// room to spare — which is what real log output looks like anyway.
const SAMPLE: &[(&str, BackdropTone)] = &[
    ("$ pnpm dev", BackdropTone::Body),
    ("ready on :3000", BackdropTone::Mint),
    ("env loaded .env.local", BackdropTone::Body),
    ("compiled in 412ms", BackdropTone::Body),
    ("GET /api/v1/cart 200", BackdropTone::Sky),
    ("GET /api/session 200", BackdropTone::Sky),
    ("compiled /checkout", BackdropTone::Body),
    ("fast refresh enabled", BackdropTone::Body),
];

#[derive(Debug, Clone, Copy)]
pub struct TerminalBackdrop {
    pub rect: Rect,
    /// Size is chosen by style, not by a transform. `LabelSm` for a preview
    /// card, `CodeBody` for the focused terminal — this widget issues no
    /// `SetTransform`, so nothing here can collide with a future global DPI
    /// transform. (`ScaledTerminalRenderer` is the one deliberate exception
    /// in the crate; its module doc says why.)
    pub style: TextStyle,
}

impl TerminalBackdrop {
    pub const PAD_PX: f32 = 8.0;

    pub fn new(rect: Rect, style: TextStyle) -> Self {
        Self { rect, style }
    }

    /// How many sample lines fit, capped by how many exist.
    pub fn visible_lines(&self) -> usize {
        let usable = (self.rect.height - Self::PAD_PX * 2.0).max(0.0);
        let per_line = self.style.line_height_px().max(1.0);
        ((usable / per_line).floor() as usize).min(SAMPLE.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taller_backdrop_shows_at_least_as_many_lines() {
        let short = TerminalBackdrop::new(Rect::new(0.0, 0.0, 200.0, 40.0), TextStyle::LabelSm);
        let tall = TerminalBackdrop::new(Rect::new(0.0, 0.0, 200.0, 200.0), TextStyle::LabelSm);
        assert!(tall.visible_lines() >= short.visible_lines());
    }

    #[test]
    fn line_count_never_exceeds_the_sample() {
        let huge = TerminalBackdrop::new(Rect::new(0.0, 0.0, 200.0, 10_000.0), TextStyle::LabelSm);
        assert_eq!(huge.visible_lines(), SAMPLE.len());
    }

    #[test]
    fn a_backdrop_smaller_than_its_padding_shows_nothing() {
        let tiny = TerminalBackdrop::new(Rect::new(0.0, 0.0, 200.0, 4.0), TextStyle::LabelSm);
        assert_eq!(tiny.visible_lines(), 0);
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::LegacyFontLoader;
    use crate::primitives::{DrawError, Text};
    use crate::tokens::{Palette, Rgb};
    use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, ID2D1DeviceContext,
    };

    fn tone_color(tone: BackdropTone, palette: &Palette) -> Rgb {
        match tone {
            BackdropTone::Body => palette.terminal_fg,
            BackdropTone::Mint => palette.syntax_mint,
            BackdropTone::Sky => palette.syntax_sky,
        }
    }

    impl TerminalBackdrop {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &LegacyFontLoader,
            palette: &Palette,
        ) -> Result<(), DrawError> {
            let clip = D2D_RECT_F {
                left: self.rect.x,
                top: self.rect.y,
                right: self.rect.right(),
                bottom: self.rect.bottom(),
            };
            // Clip guards the sample lines from horizontal overflow if a
            // future sample were widened. The body's background colour is
            // NOT painted here — the caller's own rounded card fill
            // provides it, and painting a plain rectangle here would square
            // off the card's rounded bottom corners (see module doc).
            // PushAxisAlignedClip / PopAxisAlignedClip return `()`.
            unsafe {
                ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }

            let line_h = self.style.line_height_px();
            let mut result = Ok(());
            for (index, (text, tone)) in SAMPLE.iter().take(self.visible_lines()).enumerate() {
                let line = Rect::new(
                    self.rect.x + Self::PAD_PX,
                    self.rect.y + Self::PAD_PX + index as f32 * line_h,
                    (self.rect.width - Self::PAD_PX * 2.0).max(0.0),
                    line_h,
                );
                result =
                    Text::new(line, *text, self.style, tone_color(*tone, palette)).draw(ctx, fonts);
                if result.is_err() {
                    break;
                }
            }
            unsafe { ctx.PopAxisAlignedClip() };
            result
        }
    }
}
