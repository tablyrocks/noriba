//! Material Symbols Rounded icon primitive.
//!
//! Codepoints come from the Material Symbols codepoint list
//! (https://fonts.google.com/icons — click any icon, then check the
//! Ligature / Codepoint pane). Kept as an explicit enum here so a typo
//! in `Icon::new("erdit")` is a compile error, not a mystery blank
//! glyph at runtime.

use crate::primitives::Rect;
use crate::tokens::Rgb;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconName {
    /// `+` — new terminal / new project button
    Add,
    /// pencil — edit / rename
    Edit,
    /// trash bin — delete
    Delete,
    /// `x` — close card / dismiss
    Close,
    /// `<` — carousel scroll left
    ChevronLeft,
    /// `>` — carousel scroll right
    ChevronRight,
    /// `v` — project node expand/collapse chevron
    ChevronDown,
    /// terminal glyph — placeholder for empty state / branding
    Terminal,
    /// gear — terminal settings
    Settings,
    /// bell — notifications
    Bell,
    /// red error indicator — v0.4.6, unread command failures
    Failed,
    /// hourglass — v0.4.6 revision, static "command running" indicator
    /// used by Sidebar / PreviewCard header badges in place of the
    /// original animated `Spinner` primitive.
    Hourglass,
}

impl IconName {
    /// Material Symbols codepoints (PUA range). Verified against the
    /// Google Fonts Material Symbols codepoint list on 2026-09-11. If a
    /// symbol renders as a blank .notdef box at runtime, the codepoint
    /// here is stale — regenerate the mapping from the current font
    /// version.
    pub fn codepoint(&self) -> char {
        match self {
            Self::Add => '\u{e145}',
            Self::Edit => '\u{e3c9}',
            Self::Delete => '\u{e872}',
            Self::Close => '\u{e5cd}',
            Self::ChevronLeft => '\u{e5cb}',
            Self::ChevronRight => '\u{e5cc}',
            Self::ChevronDown => '\u{e5cf}',
            Self::Terminal => '\u{eb8e}',
            Self::Settings => '\u{e8b8}',
            Self::Bell => '\u{e7f4}',
            Self::Failed => '\u{eb84}',
            Self::Hourglass => '\u{e88b}',
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Icon {
    pub rect: Rect,
    pub name: IconName,
    /// Nominal size in px. Material Symbols is designed at 24/40/48; use
    /// 24 for buttons, 20 for chip decorations, 48 for empty-state.
    pub size_px: f32,
    pub color: Rgb,
    pub alpha: f32,
}

impl Icon {
    pub fn new(rect: Rect, name: IconName, size_px: f32, color: Rgb) -> Self {
        Self {
            rect,
            name,
            size_px,
            color,
            alpha: 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bell_icon_codepoint() {
        assert_eq!(IconName::Bell.codepoint(), '\u{e7f4}');
    }

    #[test]
    fn failed_icon_codepoint() {
        assert_eq!(IconName::Failed.codepoint(), '\u{eb84}');
    }

    #[test]
    fn add_icon_codepoint_is_pua() {
        // Sanity: every Material Symbols codepoint lives in the
        // Unicode Private Use Area (E000..F8FF).
        for icon in [
            IconName::Add,
            IconName::Edit,
            IconName::Delete,
            IconName::Close,
            IconName::ChevronLeft,
            IconName::ChevronRight,
            IconName::ChevronDown,
            IconName::Terminal,
            IconName::Settings,
            IconName::Bell,
            IconName::Failed,
            IconName::Hourglass,
        ] {
            let cp = icon.codepoint() as u32;
            assert!((0xE000..=0xF8FF).contains(&cp), "{:?} = U+{:04X}", icon, cp);
        }
    }

    #[test]
    fn add_and_close_have_distinct_codepoints() {
        // Regression guard: an earlier attempt used the same codepoint
        // for two icons and both rendered as `x`.
        assert_ne!(IconName::Add.codepoint(), IconName::Close.codepoint());
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::LegacyFontLoader;
    use crate::primitives::DrawError;
    use crate::tokens::FontFamily;
    use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, ID2D1DeviceContext, ID2D1RenderTarget,
    };
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
        DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    };
    use windows::core::{HSTRING, Interface};

    impl Icon {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &LegacyFontLoader,
        ) -> Result<(), DrawError> {
            // Build a one-shot IDWriteTextFormat for the icon font at
            // the requested size. LegacyFontLoader::text_format is TextStyle-
            // scoped and Material Symbols doesn't have a TextStyle
            // entry (icons aren't part of Typography tokens), so we go
            // through the collection directly.
            let family = crate::ui_fonts::family_name(FontFamily::MaterialSymbols);
            let size_effective = self.size_px.max(1.0);
            let format = fonts
                .create_material_symbols_format(family, size_effective)
                .map_err(|e| DrawError::D2d(format!("material symbols format: {e}")))?;
            unsafe {
                format
                    .SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)
                    .map_err(|e| DrawError::D2d(format!("SetTextAlignment: {e}")))?;
                format
                    .SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)
                    .map_err(|e| DrawError::D2d(format!("SetParagraphAlignment: {e}")))?;
                format
                    .SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)
                    .map_err(|e| DrawError::D2d(format!("SetWordWrapping: {e}")))?;
            }

            let rt: ID2D1RenderTarget = ctx
                .cast()
                .map_err(|e| DrawError::D2d(format!("cast ID2D1RenderTarget: {e}")))?;
            let [r, g, b, a] = self.color.to_rgba_f32(self.alpha);
            let brush = unsafe {
                rt.CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a }, None)
                    .map_err(|e| DrawError::D2d(format!("CreateSolidColorBrush icon: {e}")))?
            };
            let s = self.name.codepoint().to_string();
            let wide = HSTRING::from(s);
            let layout = D2D_RECT_F {
                left: self.rect.x,
                top: self.rect.y,
                right: self.rect.right(),
                bottom: self.rect.bottom(),
            };
            unsafe {
                ctx.DrawText(
                    &wide,
                    &format,
                    &layout,
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
            Ok(())
        }
    }
}
