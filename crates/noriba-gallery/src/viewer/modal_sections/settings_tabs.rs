//! The Settings modal's tab strip, shared by the per-tab mockups.

use super::*;

/// Tab labels in the order the real modal cycles them.
pub(super) const SETTINGS_TABS: [&str; 5] = [
    "Terminal",
    "Appearance",
    "Notifications",
    "Web Browser",
    "Network",
];

/// Width of each tab, DIP, sized to its label with room to spare, and the
/// gap between tabs. The five tabs take 472 + 4 * 6 = 496 DIP, inside the
/// 500 DIP body of the modal's minimum 540 DIP width.
const TAB_WIDTHS_DIP: [f32; SETTINGS_TABS.len()] = [84.0, 96.0, 108.0, 100.0, 84.0];
const TAB_GAP_DIP: f32 = 6.0;

/// The tab rectangles of the strip whose first tab starts at `x0`.
pub(super) fn settings_tab_rects(x0: f32, y: f32) -> [Rect; SETTINGS_TABS.len()] {
    let mut x = x0;
    TAB_WIDTHS_DIP.map(|w| {
        let rect = Rect::new(x, y, w, 28.0);
        x += w + TAB_GAP_DIP;
        rect
    })
}

/// Draws the tab strip at `y` with `selected` (an index into
/// [`SETTINGS_TABS`]) highlighted.
pub(super) fn draw_settings_tab_strip(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    x0: f32,
    y: f32,
    selected: usize,
) {
    let rects = settings_tab_rects(x0, y);
    for (i, tab_label) in SETTINGS_TABS.into_iter().enumerate() {
        let tab_rect = rects[i];
        let (fill, stroke, text_color) = if i == selected {
            (
                palette.surface_subtle,
                StrokeSpec {
                    color: palette.primary,
                    alpha: 1.0,
                    width_px: 1.5,
                },
                palette.primary,
            )
        } else {
            (
                palette.surface,
                StrokeSpec {
                    color: palette.outline_variant,
                    alpha: 1.0,
                    width_px: 1.0,
                },
                palette.on_surface_variant,
            )
        };
        RoundedRect {
            rect: tab_rect,
            radius: Radius::Sm,
            fill: Some((fill, 1.0)),
            stroke: Some(stroke),
        }
        .draw(canvas);
        Text::new(
            Rect::new(
                tab_rect.x,
                tab_rect.y + (tab_rect.height - 16.0) / 2.0,
                tab_rect.width,
                16.0,
            ),
            tab_label,
            TextStyle::LabelMd,
            text_color,
        )
        .with_align(TextAlign::Center)
        .draw(canvas, fonts);
    }
}
