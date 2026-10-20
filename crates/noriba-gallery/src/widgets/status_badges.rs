//! v0.4.23: terminal status badges drawn as color emoji (spec §3.2).
//! Shared by `TerminalListItem` and `PreviewCard`.

use crate::primitives::{Rect, Text};
use crate::tokens::{Palette, TextStyle};
use crate::ui_fonts::UiFonts;
use noriba_render::Canvas;

/// One badge, in the stack's right-to-left order: 👻 🔺 ✋ 🔊 ⏳ 📄.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeKind {
    Dead,
    Failed,
    Attention,
    Bell,
    Running,
    ViewerOpened,
    MsgAutoEnter,
    MsgManual,
    /// #87: the OS of the host a remote terminal runs on.
    RemoteMac,
    RemoteWindows,
    RemoteLinux,
    RemoteOther,
    /// #87: a remote terminal whose connection went quiet.
    RemoteStale,
}

impl BadgeKind {
    pub fn glyph(self) -> &'static str {
        match self {
            BadgeKind::Dead => "👻",
            BadgeKind::Failed => "🔺",
            BadgeKind::Attention => "✋",
            BadgeKind::Bell => "🔊",
            BadgeKind::Running => "⏳",
            BadgeKind::ViewerOpened => "📄",
            BadgeKind::MsgAutoEnter => "⚡",
            BadgeKind::MsgManual => "⏸️",
            BadgeKind::RemoteMac => "🍎",
            BadgeKind::RemoteWindows => "🪟",
            BadgeKind::RemoteLinux => "🐧",
            BadgeKind::RemoteOther => "🖥️",
            BadgeKind::RemoteStale => "🔌",
        }
    }
}

/// Side of a badge slot.
pub const BADGE_SIZE_PX: f32 = 16.0;

/// Draw `kind`'s emoji centred in the 16px slot `rect`. The color glyph
/// comes from the system emoji font (Segoe UI Emoji / Apple Color Emoji);
/// `on_surface` only colours a monochrome fallback.
pub fn draw_emoji_badge(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    rect: Rect,
    kind: BadgeKind,
) {
    let style = TextStyle::BodySm;
    let lh = style.line_height_px();
    Text::new(
        Rect::new(
            rect.x - 2.0,
            rect.y + (rect.height - lh) / 2.0,
            rect.width + 4.0,
            lh,
        ),
        kind.glyph(),
        style,
        palette.on_surface,
    )
    .centered()
    .draw(canvas, fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badge_kinds_render_correct_glyphs() {
        assert_eq!(BadgeKind::Dead.glyph(), "👻");
        assert_eq!(BadgeKind::Failed.glyph(), "🔺");
        assert_eq!(BadgeKind::Attention.glyph(), "✋");
        assert_eq!(BadgeKind::Bell.glyph(), "🔊");
        assert_eq!(BadgeKind::Running.glyph(), "⏳");
        assert_eq!(BadgeKind::ViewerOpened.glyph(), "📄");
        assert_eq!(BadgeKind::MsgAutoEnter.glyph(), "⚡");
        assert_eq!(BadgeKind::MsgManual.glyph(), "⏸️");
    }
}
