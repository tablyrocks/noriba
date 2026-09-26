//! Text drawing primitive. Wraps DirectWrite `DrawText` with a
//! LegacyFontLoader-resolved IDWriteTextFormat for a given TextStyle.

use crate::primitives::Rect;
use crate::tokens::{Rgb, TextStyle};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Leading,
    Center,
    Trailing,
}

/// How `Text::draw` handles content wider than `rect`. `Middle` (the
/// long-standing default, spec's elision rule for terminal/project names)
/// elides with `…`; `None` draws the content as-is, relying on the
/// caller to clip and/or scroll — used by `TextField`, whose content is
/// live-edited text rather than a display label (Manual QA finding B8:
/// eliding a text field mid-edit as "…" is disorienting).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TruncateMode {
    #[default]
    Middle,
    None,
}

#[derive(Debug, Clone)]
pub struct Text {
    pub rect: Rect,
    pub content: String,
    pub style: TextStyle,
    pub color: Rgb,
    pub alpha: f32,
    pub align: TextAlign,
    pub truncate: TruncateMode,
}

impl Text {
    pub fn new(rect: Rect, content: impl Into<String>, style: TextStyle, color: Rgb) -> Self {
        Self {
            rect,
            content: content.into(),
            style,
            color,
            alpha: 1.0,
            align: TextAlign::default(),
            truncate: TruncateMode::default(),
        }
    }

    pub fn with_alpha(mut self, alpha: f32) -> Self {
        self.alpha = alpha;
        self
    }

    pub fn with_align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    pub fn centered(self) -> Self {
        self.with_align(TextAlign::Center)
    }

    pub fn with_truncate(mut self, truncate: TruncateMode) -> Self {
        self.truncate = truncate;
        self
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::LegacyFontLoader;
    use crate::primitives::DrawError;
    use crate::text_layout::{TextMeasure, middle_truncate};
    use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, ID2D1DeviceContext,
        ID2D1RenderTarget,
    };
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_MEASURING_MODE_NATURAL, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
        DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_WORD_WRAPPING_NO_WRAP,
    };
    use windows::core::{HSTRING, Interface};

    impl Text {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &LegacyFontLoader,
        ) -> Result<(), DrawError> {
            // Measurement and drawing are both in DIPs and the device
            // context's DPI does the physical scaling, so there is no
            // scale for the two to disagree about. The debug_assert that
            // used to guard this is gone with the parameter.
            let format = fonts
                .text_format(self.style)
                .map_err(|e| DrawError::D2d(format!("text_format: {e}")))?;
            // Single-line UI text never wraps: a second line would be drawn
            // outside the one-line-tall layout rect this widget reserved.
            unsafe {
                format
                    .SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)
                    .map_err(|e| DrawError::D2d(format!("SetWordWrapping: {e}")))?;
                let d2d_align = match self.align {
                    TextAlign::Leading => DWRITE_TEXT_ALIGNMENT_LEADING,
                    TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                    TextAlign::Trailing => DWRITE_TEXT_ALIGNMENT_TRAILING,
                };
                format
                    .SetTextAlignment(d2d_align)
                    .map_err(|e| DrawError::D2d(format!("SetTextAlignment: {e}")))?;
            }

            // Elide from the middle if it does not fit and the caller
            // opted in (the default). `middle_truncate` takes the
            // measurement as a closure so its logic stays testable
            // off-Windows; this is the only place the two are joined.
            // `TruncateMode::None` callers (e.g. `TextField`) are
            // responsible for their own clipping/scrolling instead.
            let shown = match self.truncate {
                TruncateMode::Middle => {
                    middle_truncate(&self.content, self.rect.width, |candidate| {
                        fonts.measure(self.style, candidate)
                    })
                }
                TruncateMode::None => self.content.clone(),
            };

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
