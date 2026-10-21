//! v0.4.23: terminal status badges drawn as color emoji (spec §3.2).
//! Shared by `TerminalListItem` and `PreviewCard`.

use crate::primitives::{Rect, Text};
use crate::tokens::{Palette, TextStyle};
use crate::ui_fonts::UiFonts;
use noriba_render::{Bounds, Canvas, Paint};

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

/// Draw `kind` in the 16px slot `rect`: an emoji for every kind but
/// `RemoteWindows`, which is drawn as four panes (spec D9) because the
/// window emoji is missing from older emoji fonts.
pub fn draw_badge(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    rect: Rect,
    kind: BadgeKind,
) {
    match kind {
        BadgeKind::RemoteWindows => draw_os_badge(canvas, palette, rect),
        _ => draw_emoji_badge(canvas, fonts, palette, rect, kind),
    }
}

/// Side of one pane of the Windows badge.
const OS_PANE_PX: f32 = 5.0;
/// Gap between the panes.
const OS_PANE_GAP_PX: f32 = 2.0;
/// Corner radius of a pane.
const OS_PANE_RADIUS_PX: f32 = 1.0;

/// The four panes of the Windows badge, centred in the slot `rect`:
/// top-left, top-right, bottom-left, bottom-right.
pub fn os_badge_panes(rect: Rect) -> [Rect; 4] {
    let total = OS_PANE_PX * 2.0 + OS_PANE_GAP_PX;
    let x0 = rect.x + (rect.width - total) / 2.0;
    let y0 = rect.y + (rect.height - total) / 2.0;
    let step = OS_PANE_PX + OS_PANE_GAP_PX;
    [
        Rect::new(x0, y0, OS_PANE_PX, OS_PANE_PX),
        Rect::new(x0 + step, y0, OS_PANE_PX, OS_PANE_PX),
        Rect::new(x0, y0 + step, OS_PANE_PX, OS_PANE_PX),
        Rect::new(x0 + step, y0 + step, OS_PANE_PX, OS_PANE_PX),
    ]
}

/// Draw the Windows badge: four rounded panes in `on_surface_variant`.
pub fn draw_os_badge(canvas: &mut dyn Canvas, palette: &Palette, rect: Rect) {
    for pane in os_badge_panes(rect) {
        canvas.fill_rounded_rect(
            Bounds::from(pane),
            OS_PANE_RADIUS_PX,
            &Paint::Solid(palette.on_surface_variant.with_alpha(1.0)),
        );
    }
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

    #[test]
    fn the_windows_badge_is_four_panes_inside_the_slot() {
        let panes = os_badge_panes(Rect::new(10.0, 20.0, 16.0, 16.0));
        assert_eq!(panes[0], Rect::new(12.0, 22.0, 5.0, 5.0));
        assert_eq!(panes[1], Rect::new(19.0, 22.0, 5.0, 5.0));
        assert_eq!(panes[2], Rect::new(12.0, 29.0, 5.0, 5.0));
        assert_eq!(panes[3], Rect::new(19.0, 29.0, 5.0, 5.0));
    }

    #[test]
    fn only_the_windows_badge_is_drawn_not_typed() {
        use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
        use std::rc::Rc;

        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        let slot = Rect::new(0.0, 0.0, 16.0, 16.0);

        let mut win = RecordingCanvas::new(1.0);
        draw_badge(&mut win, &fonts, &palette, slot, BadgeKind::RemoteWindows);
        let panes = win
            .cmds
            .iter()
            .filter(|c| matches!(c, DrawCmd::FillRoundedRect { .. }))
            .count();
        assert_eq!(panes, 4);
        assert!(!win.cmds.iter().any(|c| matches!(c, DrawCmd::Text { .. })));

        let mut mac = RecordingCanvas::new(1.0);
        draw_badge(&mut mac, &fonts, &palette, slot, BadgeKind::RemoteMac);
        assert!(mac.cmds.iter().any(|c| matches!(c, DrawCmd::Text { .. })));
    }
}
