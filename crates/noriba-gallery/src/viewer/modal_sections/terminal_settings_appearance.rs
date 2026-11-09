//! Settings modal Appearance tab preview (v0.5.3, 3-way mode switch v0.5.37).

use super::showcase::{ShowcaseButton, draw_showcase_button};
use super::*;
use noriba_config::{AppTheme, ThemeConcept, ThemeMode};

/// Draws a visual showcase of the Settings modal on its Appearance tab
/// (v0.5.3, with 3-way mode switch since v0.5.37, 540×600 DIP).
pub(super) fn draw_terminal_settings_appearance_mockup(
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

    // ── 0. Tab strip (Appearance selected) ──
    for (i, (tab_label, selected)) in [
        ("Terminal", false),
        ("Appearance", true),
        ("Notifications", false),
    ]
    .into_iter()
    .enumerate()
    {
        let tab_rect = Rect::new(x0 + i as f32 * 120.0, rect.y + 44.0, 112.0, 28.0);
        let (fill, stroke, text_color) = if selected {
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

    // ── 1. Heading "App Theme" ──
    Text::new(
        Rect::new(x0, rect.y + 102.0 - 20.0, 230.0, 16.0),
        "App Theme",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);

    // ── 2. Three Theme Mode buttons (System selected) ──
    for (i, (btn_label, selected)) in [
        ("\u{2600} Light", false),
        ("\u{263E} Dark", false),
        ("\u{1F4BB} System", true),
    ]
    .into_iter()
    .enumerate()
    {
        let btn_rect = Rect::new(x0 + i as f32 * 116.0, rect.y + 102.0, 112.0, 28.0);
        let (fill, stroke, text_color) = if selected {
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

    // ── 3. Theme Tiles (4 cols x 3 rows) ──
    for (i, concept) in ThemeConcept::ALL.into_iter().enumerate() {
        let p = Palette::for_theme(AppTheme {
            concept,
            mode: ThemeMode::System,
        });
        let tile_rect = Rect::new(
            x0 + (i % 4) as f32 * 128.0,
            rect.y + 146.0 + (i / 4) as f32 * 88.0,
            116.0,
            76.0,
        );
        let selected = concept == ThemeConcept::Sky;

        let strip_h = tile_rect.height - 24.0;
        let band_w = tile_rect.width / 4.0;
        let strip = [p.canvas, p.primary, p.secondary, p.terminal_bg];
        for (band_idx, rgb) in strip.iter().enumerate() {
            let band = Rect::new(
                tile_rect.x + band_w * band_idx as f32,
                tile_rect.y,
                band_w,
                strip_h,
            );
            canvas.fill_rect(Bounds::from(band), to_color(*rgb, 1.0));
        }

        let label_rect = Rect::new(tile_rect.x, tile_rect.y + strip_h, tile_rect.width, 24.0);
        canvas.fill_rect(
            Bounds::from(label_rect),
            to_color(palette.surface_subtle, 1.0),
        );
        Text::new(
            label_rect,
            concept.display_name(),
            TextStyle::LabelSm,
            palette.on_surface,
        )
        .centered()
        .draw(canvas, fonts);

        if selected {
            let w = 2.0;
            let r = tile_rect;
            for edge in [
                Rect::new(r.x, r.y, r.width, w),
                Rect::new(r.x, r.y + r.height - w, r.width, w),
                Rect::new(r.x, r.y, w, r.height),
                Rect::new(r.x + r.width - w, r.y, w, r.height),
            ] {
                canvas.fill_rect(Bounds::from(edge), to_color(palette.primary, 1.0));
            }
        }
    }

    // ── 4. Footer Buttons ──
    let footer_y = rect.y + rect.height - ModalFrame::FOOTER_HEIGHT_DIP
        + (ModalFrame::FOOTER_HEIGHT_DIP - 32.0) / 2.0;
    let save_rect = Rect::new(rect.x + rect.width - 20.0 - 96.0, footer_y, 96.0, 32.0);
    let cancel_rect = Rect::new(save_rect.x - 8.0 - 96.0, footer_y, 96.0, 32.0);

    draw_showcase_button(
        canvas,
        fonts,
        palette,
        &ShowcaseButton {
            label: "Cancel".into(),
            kind: ModalButtonKind::Secondary,
            enabled: true,
            focused: false,
        },
        cancel_rect,
    );
    draw_showcase_button(
        canvas,
        fonts,
        palette,
        &ShowcaseButton {
            label: "Save".into(),
            kind: ModalButtonKind::Primary,
            enabled: true,
            focused: false,
        },
        save_rect,
    );
}
