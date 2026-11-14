//! The Settings modal's tab strip, shared by the per-tab mockups.

use super::*;

/// Tab labels in the order the real modal cycles them.
pub(super) const SETTINGS_TABS: [&str; 4] =
    ["Terminal", "Appearance", "Notifications", "Web Browser"];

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
    for (i, tab_label) in SETTINGS_TABS.into_iter().enumerate() {
        let tab_rect = Rect::new(x0 + i as f32 * 120.0, y, 112.0, 28.0);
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
