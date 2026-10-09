//! v0.5.3: the Settings tab strip and the Notifications tab (and, from
//! Task 7, the Appearance tab).

use super::terminal_settings::draw_setting_button;
use super::*;

/// The tab strip below the title: each heading is a setting button whose
/// active look marks the selected tab.
pub(super) fn draw_tab_strip(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    view: &TerminalSettingsView,
    alpha: f32,
) {
    for (rect, label, selected, focused, id) in &view.tabs {
        draw_setting_button(
            canvas,
            fonts,
            palette,
            alpha,
            &(*rect, (*label).to_string(), *selected, *focused, id.clone()),
        );
    }
}

/// The Notifications tab: Bell Notification, then the OS notification
/// toggles (v0.5.2) with the hint shown when they cannot be used.
pub(super) fn draw_notifications_tab(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    view: &TerminalSettingsView,
    alpha: f32,
) {
    let heading = |canvas: &mut dyn Canvas, above: Rect, text: &str| {
        Text::new(
            Rect::new(above.x, above.y - 20.0, 230.0, 16.0),
            text,
            TextStyle::LabelMd,
            palette.on_surface_variant,
        )
        .with_alpha(alpha)
        .draw(canvas, fonts);
    };

    heading(canvas, view.bell_mode.0, "Bell Notification");
    draw_setting_button(canvas, fonts, palette, alpha, &view.bell_mode);

    heading(canvas, view.os_notifications.0, "Notifications");
    draw_setting_button(canvas, fonts, palette, alpha, &view.os_notifications);
    let hide_alpha = if view.hide_message_enabled {
        alpha
    } else {
        alpha * 0.4
    };
    draw_setting_button(canvas, fonts, palette, hide_alpha, &view.hide_message);
    if let Some((rect, text)) = &view.os_notify_hint {
        Text::new(*rect, text, TextStyle::LabelMd, palette.on_surface_variant)
            .with_alpha(alpha)
            .draw(canvas, fonts);
    }
}
