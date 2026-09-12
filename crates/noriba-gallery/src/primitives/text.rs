//! Text drawing primitive. Wraps DirectWrite `DrawText` with a
//! FontLoader-resolved IDWriteTextFormat for a given TextStyle.

use crate::primitives::Rect;
use crate::tokens::{Rgb, TextStyle};

#[derive(Debug, Clone)]
pub struct Text {
    pub rect: Rect,
    pub content: String,
    pub style: TextStyle,
    pub color: Rgb,
    pub alpha: f32,
}

impl Text {
    pub fn new(rect: Rect, content: impl Into<String>, style: TextStyle, color: Rgb) -> Self {
        Self {
            rect,
            content: content.into(),
            style,
            color,
            alpha: 1.0,
        }
    }

    pub fn with_alpha(mut self, alpha: f32) -> Self {
        self.alpha = alpha;
        self
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::DrawError;
    use crate::text_layout::{TextMeasure, middle_truncate};
    use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, ID2D1DeviceContext,
        ID2D1RenderTarget,
    };
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_MEASURING_MODE_NATURAL, DWRITE_WORD_WRAPPING_NO_WRAP,
    };
    use windows::core::{HSTRING, Interface};

    impl Text {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            // Truncation compares a DIP-space measurement against a
            // DIP-space rect, so the drawn format has to be at the same
            // scale. P2 passes 1.0 everywhere; P2.5 moves DPI into Direct2D
            // and removes this parameter entirely.
            debug_assert!(
                (dpi_scale - 1.0).abs() < f32::EPSILON,
                "Text::draw measures in DIPs; a dpi_scale other than 1.0 would \
                 make truncation disagree with what is drawn (see P2.5)"
            );

            let format = fonts
                .text_format(self.style, dpi_scale)
                .map_err(|e| DrawError::D2d(format!("text_format: {e}")))?;
            // Single-line UI text never wraps: a second line would be drawn
            // outside the one-line-tall layout rect this widget reserved.
            unsafe {
                format
                    .SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)
                    .map_err(|e| DrawError::D2d(format!("SetWordWrapping: {e}")))?;
            }

            // Elide from the middle if it does not fit. `middle_truncate`
            // takes the measurement as a closure so its logic stays testable
            // off-Windows; this is the only place the two are joined.
            let shown = middle_truncate(&self.content, self.rect.width, |candidate| {
                fonts.measure(self.style, candidate)
            });

            let rt: ID2D1RenderTarget = ctx
                .cast()
                .map_err(|e| DrawError::D2d(format!("cast ID2D1RenderTarget: {e}")))?;
            let [r, g, b, a] = self.color.to_rgba_f32(self.alpha);
            let brush = unsafe {
                rt.CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a }, None)
                    .map_err(|e| DrawError::D2d(format!("CreateSolidColorBrush text: {e}")))?
            };
            let wide = HSTRING::from(&shown);
            let layout_rect = D2D_RECT_F {
                left: self.rect.x,
                top: self.rect.y,
                right: self.rect.right(),
                bottom: self.rect.bottom(),
            };
            unsafe {
                ctx.DrawText(
                    &wide,
                    &format,
                    &layout_rect,
                    &brush,
                    // CLIP is the backstop: truncation should already fit,
                    // but nothing may ever paint outside its own rect.
                    D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::Rgb;

    #[test]
    fn new_defaults_alpha_to_one() {
        let t = Text::new(
            Rect::new(0.0, 0.0, 100.0, 20.0),
            "hello",
            TextStyle::BodyMd,
            Rgb::new(0, 0, 0),
        );
        assert_eq!(t.alpha, 1.0);
        assert_eq!(t.content, "hello");
    }

    #[test]
    fn with_alpha_overrides() {
        let t = Text::new(
            Rect::new(0.0, 0.0, 100.0, 20.0),
            "x",
            TextStyle::BodyMd,
            Rgb::new(0, 0, 0),
        )
        .with_alpha(0.5);
        assert_eq!(t.alpha, 0.5);
    }
}
