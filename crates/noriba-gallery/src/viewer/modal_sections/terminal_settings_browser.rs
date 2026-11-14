//! Settings modal Web Browser tab preview (#169): the "Open links in"
//! switch and the "Clear browser data" button.

use super::settings_tabs::draw_settings_tab_strip;
use super::showcase::{ShowcaseButton, draw_showcase_button};
use super::*;

/// Draws a visual showcase of the Settings modal on its Web Browser tab
/// (540x600 DIP).
pub(super) fn draw_terminal_settings_browser_mockup(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    shadow: &ElevationShadow,
    rect: Rect,
    label: &str,
) {
    Text::new(
        Rect::new(rect.x, rect.y - LABEL_HEIGHT, rect.width, LABEL_HEIGHT),
        label,
        TextStyle::LabelLg,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);

    shadow.draw(canvas, rect);

    canvas.fill_rounded_rect(
        Bounds {
            left: rect.x,
            top: rect.y,
            right: rect.right(),
            bottom: rect.bottom(),
        },
        ModalFrame::CORNER_RADIUS_DIP,
        &Paint::Solid(to_color(palette.surface, 1.0)),
    );

    let frame = ModalFrame {
        rect,
        title: "Settings".to_string(),
    };
    let title_rect = frame.title_rect();
    Text::new(
        Rect::new(
            title_rect.x + ModalFrame::BODY_PADDING_DIP,
            title_rect.y + ModalFrame::TITLE_TOP_PADDING_DIP,
            (title_rect.width - ModalFrame::BODY_PADDING_DIP * 2.0).max(0.0),
            (title_rect.height - ModalFrame::TITLE_TOP_PADDING_DIP).max(0.0),
        ),
        frame.title.clone(),
        TextStyle::HeadlineSm,
        palette.on_surface,
    )
    .draw(canvas, fonts);

    let x0 = rect.x + ModalFrame::BODY_PADDING_DIP;
    let body_w = rect.width - ModalFrame::BODY_PADDING_DIP * 2.0;

    draw_settings_tab_strip(canvas, fonts, palette, x0, rect.y + 44.0, 3);

    // ── 1. Open links in: a two-way switch (same style as Cursor) ──
    Text::new(
        Rect::new(x0, rect.y + 82.0, body_w, 16.0),
        "Open links in",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);
    for (i, (btn_label, active)) in [("noriba's browser", true), ("System browser", false)]
        .into_iter()
        .enumerate()
    {
        let btn_rect = Rect::new(x0 + i as f32 * 148.0, rect.y + 102.0, 144.0, 28.0);
        let (fill, stroke, text_color) = if active {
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
                palette.on_surface,
            )
        };
        RoundedRect {
            rect: btn_rect,
            radius: Radius::Sm,
            fill: Some((fill, 1.0)),
            stroke: Some(stroke),
        }
        .draw(canvas);
        Text::new(
            Rect::new(
                btn_rect.x,
                btn_rect.y + (btn_rect.height - 16.0) / 2.0,
                btn_rect.width,
                16.0,
            ),
            btn_label,
            TextStyle::LabelMd,
            text_color,
        )
        .with_align(TextAlign::Center)
        .draw(canvas, fonts);
    }
    Text::new(
        Rect::new(x0, rect.y + 136.0, body_w, 16.0),
        "Where links you click in a terminal open.",
        TextStyle::BodySm,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);

    // ── 2. Browser data ──
    Text::new(
        Rect::new(x0, rect.y + 182.0, body_w, 16.0),
        "Browser data",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);
    let clear_rect = Rect::new(x0, rect.y + 202.0, 180.0, 28.0);
    RoundedRect {
        rect: clear_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(canvas);
    Text::new(
        Rect::new(
            clear_rect.x,
            clear_rect.y + (clear_rect.height - 16.0) / 2.0,
            clear_rect.width,
            16.0,
        ),
        "Clear browser data...",
        TextStyle::LabelMd,
        palette.on_surface,
    )
    .with_align(TextAlign::Center)
    .draw(canvas, fonts);
    Text::new(
        Rect::new(x0, rect.y + 236.0, body_w, 16.0),
        "Cookies, site data and cache. You will be signed out of every site.",
        TextStyle::BodySm,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);

    // ── 3. Footer Buttons ──
    let footer_y = rect.y + rect.height - ModalFrame::FOOTER_HEIGHT_DIP
        + (ModalFrame::FOOTER_HEIGHT_DIP - 32.0) / 2.0;
    let save_rect = Rect::new(rect.x + rect.width - 20.0 - 96.0, footer_y, 96.0, 32.0);
    let cancel_rect = Rect::new(save_rect.x - 8.0 - 96.0, footer_y, 96.0, 32.0);
    for (label, kind, r) in [
        ("Cancel", ModalButtonKind::Secondary, cancel_rect),
        ("Save", ModalButtonKind::Primary, save_rect),
    ] {
        draw_showcase_button(
            canvas,
            fonts,
            palette,
            &ShowcaseButton {
                label: label.into(),
                kind,
                enabled: true,
                focused: false,
            },
            r,
        );
    }
}
