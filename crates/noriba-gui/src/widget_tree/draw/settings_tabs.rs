//! v0.5.3: the Settings tab strip and the Notifications tab and the
//! Appearance tab.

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

/// The Appearance tab: the Light / Dark switch and the 4 x 3 theme tiles.
pub(super) fn draw_appearance_tab(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    view: &TerminalSettingsView,
    alpha: f32,
) {
    if let Some((first, ..)) = view.theme_modes.first() {
        Text::new(
            Rect::new(first.x, first.y - 20.0, 230.0, 16.0),
            "App Theme",
            TextStyle::LabelMd,
            palette.on_surface_variant,
        )
        .with_alpha(alpha)
        .draw(canvas, fonts);
    }
    for (rect, label, selected, focused, id) in &view.theme_modes {
        draw_setting_button(
            canvas,
            fonts,
            palette,
            alpha,
            &(*rect, (*label).to_string(), *selected, *focused, id.clone()),
        );
    }
    for tile in &view.theme_tiles {
        let strip_h = tile.rect.height - 24.0;
        let band_w = tile.rect.width / 4.0;
        for (i, rgb) in tile.strip.iter().enumerate() {
            let band = Rect::new(
                tile.rect.x + band_w * i as f32,
                tile.rect.y,
                band_w,
                strip_h,
            );
            canvas.fill_rect(Bounds::from(band), to_color(*rgb, alpha));
        }
        let label_rect = Rect::new(tile.rect.x, tile.rect.y + strip_h, tile.rect.width, 24.0);
        canvas.fill_rect(
            Bounds::from(label_rect),
            to_color(palette.surface_subtle, alpha),
        );
        Text::new(
            label_rect,
            tile.name,
            TextStyle::LabelSm,
            palette.on_surface,
        )
        .centered()
        .with_alpha(alpha)
        .draw(canvas, fonts);
        if tile.selected || tile.focused {
            let w = if tile.focused { 3.0 } else { 2.0 };
            let r = tile.rect;
            for edge in [
                Rect::new(r.x, r.y, r.width, w),
                Rect::new(r.x, r.y + r.height - w, r.width, w),
                Rect::new(r.x, r.y, w, r.height),
                Rect::new(r.x + r.width - w, r.y, w, r.height),
            ] {
                canvas.fill_rect(Bounds::from(edge), to_color(palette.primary, alpha));
            }
        }
    }
}

/// Width of a text line on the Web Browser tab: the settings frame
/// (`Modal::SETTINGS_FRAME_W_DIP`, also what `Modal::desired_size` uses) minus
/// `ModalFrame::BODY_PADDING_DIP` on both sides.
const WEB_BROWSER_TEXT_W: f32 = crate::state::modal::Modal::SETTINGS_FRAME_W_DIP
    - 2.0 * noriba_gallery::widgets::ModalFrame::BODY_PADDING_DIP;

/// The Web Browser tab (#169): the "Open links in" switch and the
/// "Clear browser data" button, each with a one-line hint.
pub(super) fn draw_web_browser_tab(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    view: &TerminalSettingsView,
    alpha: f32,
) {
    let text = |canvas: &mut dyn Canvas, rect: Rect, text: &str, style: TextStyle| {
        Text::new(rect, text, style, palette.on_surface_variant)
            .with_alpha(alpha)
            .draw(canvas, fonts);
    };
    let [first, second] = &view.open_links_in;
    let body_w = WEB_BROWSER_TEXT_W;
    text(
        canvas,
        Rect::new(first.0.x, first.0.y - 20.0, body_w, 16.0),
        "Open links in",
        TextStyle::LabelMd,
    );
    draw_setting_button(canvas, fonts, palette, alpha, first);
    draw_setting_button(canvas, fonts, palette, alpha, second);
    text(
        canvas,
        Rect::new(first.0.x, first.0.bottom() + 6.0, body_w, 16.0),
        "Where links you click in a terminal open.",
        TextStyle::BodySm,
    );

    let clear = &view.clear_browser_data;
    text(
        canvas,
        Rect::new(clear.0.x, clear.0.y - 20.0, body_w, 16.0),
        "Browser data",
        TextStyle::LabelMd,
    );
    draw_setting_button(canvas, fonts, palette, alpha, clear);
    text(
        canvas,
        Rect::new(clear.0.x, clear.0.bottom() + 6.0, body_w, 16.0),
        "Cookies, site data and cache. You will be signed out of every site.",
        TextStyle::BodySm,
    );
}
