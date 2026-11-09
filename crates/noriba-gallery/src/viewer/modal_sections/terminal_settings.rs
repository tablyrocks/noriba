//! Settings modal preview (v0.4.0; tabs since v0.5.3).

use super::showcase::{ShowcaseButton, draw_showcase_button};
use super::*;

/// Draws a visual showcase of the Settings modal on its Terminal tab
/// (v0.4.0, tabs since v0.5.3, 540×600 DIP).
pub(super) fn draw_terminal_settings_mockup(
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
    let metrics = BodyMdCaretMetrics(fonts);

    // ── 0. Tab strip (v0.5.3), Terminal selected ──
    for (i, (tab_label, selected)) in [
        ("Terminal", true),
        ("Appearance", false),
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

    // ── 1. Font Section ──
    let mut cur_y = rect.y + 82.0;
    Text::new(
        Rect::new(x0, cur_y + 2.0, 90.0, 16.0),
        "Font Family",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);

    // Current font badge (constantly visible selected font)
    let badge_rect = Rect::new(x0 + 96.0, cur_y, 140.0, 20.0);
    RoundedRect {
        rect: badge_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_subtle, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.primary,
            alpha: 0.6,
            width_px: 1.0,
        }),
    }
    .draw(canvas);
    Text::new(
        Rect::new(
            badge_rect.x + 6.0,
            badge_rect.y + (badge_rect.height - 14.0) / 2.0,
            badge_rect.width - 12.0,
            14.0,
        ),
        "Cascadia Mono",
        TextStyle::LabelSm,
        palette.primary,
    )
    .with_align(TextAlign::Center)
    .draw(canvas, fonts);

    Text::new(
        Rect::new(x0 + 320.0, cur_y + 2.0, 180.0, 16.0),
        "Size",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);

    cur_y += 24.0;
    let mut search_field = TextField::new(Rect::new(x0, cur_y, 300.0, 30.0), "cas");
    search_field.placeholder = "Search font...".into();
    search_field.focused = true;
    search_field.draw(canvas, fonts, palette, &metrics);
    FocusRing::new(search_field.rect, Radius::Sm).draw(canvas, palette);

    let size_field = TextField::new(Rect::new(x0 + 320.0, cur_y, 60.0, 30.0), "14.0");
    size_field.draw(canvas, fonts, palette, &metrics);

    let minus_rect = Rect::new(x0 + 386.0, cur_y, 28.0, 30.0);
    RoundedRect {
        rect: minus_rect,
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
            minus_rect.x,
            minus_rect.y + (minus_rect.height - 16.0) / 2.0,
            minus_rect.width,
            16.0,
        ),
        "-",
        TextStyle::LabelMd,
        palette.on_surface,
    )
    .with_align(TextAlign::Center)
    .draw(canvas, fonts);

    let plus_rect = Rect::new(x0 + 418.0, cur_y, 28.0, 30.0);
    RoundedRect {
        rect: plus_rect,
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
            plus_rect.x,
            plus_rect.y + (plus_rect.height - 16.0) / 2.0,
            plus_rect.width,
            16.0,
        ),
        "+",
        TextStyle::LabelMd,
        palette.on_surface,
    )
    .with_align(TextAlign::Center)
    .draw(canvas, fonts);

    cur_y += 34.0;
    // Expanded candidate list: 92 DIP height (4 rows) + scrollbar
    let list_rect = Rect::new(x0, cur_y, 300.0, 92.0);
    RoundedRect {
        rect: list_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(canvas);

    let candidate_fonts = [
        ("Cascadia Mono", true),
        ("Cascadia Code", false),
        ("Consolas", false),
        ("Courier New", false),
    ];
    let row_h = 21.0;
    for (i, (name, selected)) in candidate_fonts.iter().enumerate() {
        let row_y = list_rect.y + 3.0 + i as f32 * (row_h + 1.0);
        let row_rect = Rect::new(list_rect.x + 3.0, row_y, list_rect.width - 16.0, row_h);
        if *selected {
            RoundedRect {
                rect: row_rect,
                radius: Radius::Sm,
                fill: Some((palette.surface_subtle, 1.0)),
                stroke: None,
            }
            .draw(canvas);
        }
        let text_color = if *selected {
            palette.primary
        } else {
            palette.on_surface
        };
        Text::new(
            Rect::new(
                row_rect.x + 8.0,
                row_rect.y + (row_rect.height - 16.0) / 2.0,
                row_rect.width - 16.0,
                16.0,
            ),
            *name,
            TextStyle::LabelMd,
            text_color,
        )
        .draw(canvas, fonts);
    }

    // Scrollbar track & thumb on the right side of the candidate list
    let track_rect = Rect::new(
        list_rect.right() - 8.0,
        list_rect.y + 4.0,
        4.0,
        list_rect.height - 8.0,
    );
    RoundedRect {
        rect: track_rect,
        radius: Radius::Full,
        fill: Some((palette.canvas, 1.0)),
        stroke: None,
    }
    .draw(canvas);
    let thumb_rect = Rect::new(track_rect.x, track_rect.y + 4.0, 4.0, 36.0);
    RoundedRect {
        rect: thumb_rect,
        radius: Radius::Full,
        fill: Some((palette.on_surface_variant, 0.6)),
        stroke: None,
    }
    .draw(canvas);

    // ── 2. Cursor Section ──
    cur_y = rect.y + 244.0;
    Text::new(
        Rect::new(x0, cur_y, body_w, 16.0),
        "Cursor",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);

    cur_y += 20.0;
    let cursor_styles = [("Block", true), ("Underscore", false), ("Bar", false)];
    for (i, (c_label, active)) in cursor_styles.iter().enumerate() {
        let btn_rect = Rect::new(x0 + i as f32 * 84.0, cur_y, 80.0, 28.0);
        let (fill, stroke, text_color) = if *active {
            (
                Some((palette.surface_subtle, 1.0)),
                Some(StrokeSpec {
                    color: palette.primary,
                    alpha: 1.0,
                    width_px: 1.5,
                }),
                palette.primary,
            )
        } else {
            (
                Some((palette.surface, 1.0)),
                Some(StrokeSpec {
                    color: palette.outline_variant,
                    alpha: 1.0,
                    width_px: 1.0,
                }),
                palette.on_surface,
            )
        };
        RoundedRect {
            rect: btn_rect,
            radius: Radius::Sm,
            fill,
            stroke,
        }
        .draw(canvas);
        Text::new(
            Rect::new(
                btn_rect.x,
                btn_rect.y + (btn_rect.height - 16.0) / 2.0,
                btn_rect.width,
                16.0,
            ),
            *c_label,
            TextStyle::LabelMd,
            text_color,
        )
        .with_align(TextAlign::Center)
        .draw(canvas, fonts);
    }

    let blink_rect = Rect::new(x0 + 3.0 * 84.0 + 16.0, cur_y, 116.0, 28.0);
    RoundedRect {
        rect: blink_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_subtle, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.primary,
            alpha: 1.0,
            width_px: 1.5,
        }),
    }
    .draw(canvas);
    Text::new(
        Rect::new(
            blink_rect.x,
            blink_rect.y + (blink_rect.height - 16.0) / 2.0,
            blink_rect.width,
            16.0,
        ),
        "Blinking: ON",
        TextStyle::LabelMd,
        palette.primary,
    )
    .with_align(TextAlign::Center)
    .draw(canvas, fonts);

    // ── 3. Terminal Color Scheme Section ──
    cur_y = rect.y + 302.0;
    Text::new(
        Rect::new(x0, cur_y + 2.0, 150.0, 16.0),
        "Terminal Color Scheme",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);

    // Current scheme badge
    let scheme_badge_rect = Rect::new(x0 + 156.0, cur_y, 144.0, 20.0);
    RoundedRect {
        rect: scheme_badge_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_subtle, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.primary,
            alpha: 0.6,
            width_px: 1.0,
        }),
    }
    .draw(canvas);
    Text::new(
        Rect::new(
            scheme_badge_rect.x + 6.0,
            scheme_badge_rect.y + (scheme_badge_rect.height - 14.0) / 2.0,
            scheme_badge_rect.width - 12.0,
            14.0,
        ),
        "Campbell",
        TextStyle::LabelSm,
        palette.primary,
    )
    .with_align(TextAlign::Center)
    .draw(canvas, fonts);

    cur_y += 24.0;
    // Candidate scheme list: 92 DIP height (4 rows) + scrollbar
    let scheme_list_rect = Rect::new(x0, cur_y, 300.0, 92.0);
    RoundedRect {
        rect: scheme_list_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(canvas);

    let candidate_schemes = [
        ("noriba-dark", false),
        ("campbell", true),
        ("one-half-dark", false),
        ("nord", false),
    ];
    let row_h = 21.0;
    for (i, (scheme_id, is_selected)) in candidate_schemes.iter().enumerate() {
        let s = noriba_config::find_color_scheme(scheme_id)
            .unwrap_or(&noriba_config::builtin_color_schemes()[0]);
        let row_y = scheme_list_rect.y + 3.0 + i as f32 * (row_h + 1.0);
        let row_rect = Rect::new(
            scheme_list_rect.x + 3.0,
            row_y,
            scheme_list_rect.width - 16.0,
            row_h,
        );
        if *is_selected {
            RoundedRect {
                rect: row_rect,
                radius: Radius::Sm,
                fill: Some((palette.surface_subtle, 1.0)),
                stroke: None,
            }
            .draw(canvas);
        }
        let text_color = if *is_selected {
            palette.primary
        } else {
            palette.on_surface
        };

        // 3 preview dots
        let dot_diameter = 7.0;
        let dot_gap = 2.0;
        let dot_y = row_rect.y + (row_rect.height - dot_diameter) / 2.0;
        for (d, dot_color_raw) in s.preview_dots.iter().enumerate() {
            let dot_x = row_rect.x + 8.0 + d as f32 * (dot_diameter + dot_gap);
            let dot_rect = Rect::new(dot_x, dot_y, dot_diameter, dot_diameter);
            let dot_rgb = Rgb::new(dot_color_raw.0, dot_color_raw.1, dot_color_raw.2);
            RoundedRect {
                rect: dot_rect,
                radius: Radius::Full,
                fill: Some((dot_rgb, 1.0)),
                stroke: None,
            }
            .draw(canvas);
        }

        Text::new(
            Rect::new(
                row_rect.x + 38.0,
                row_rect.y + (row_rect.height - 16.0) / 2.0,
                row_rect.width - 42.0,
                16.0,
            ),
            s.display_name,
            TextStyle::LabelMd,
            text_color,
        )
        .draw(canvas, fonts);
    }

    // Scrollbar track & thumb on the right side of the scheme list
    let track_rect = Rect::new(
        scheme_list_rect.right() - 8.0,
        scheme_list_rect.y + 4.0,
        4.0,
        scheme_list_rect.height - 8.0,
    );
    RoundedRect {
        rect: track_rect,
        radius: Radius::Full,
        fill: Some((palette.canvas, 1.0)),
        stroke: None,
    }
    .draw(canvas);
    let thumb_rect = Rect::new(track_rect.x, track_rect.y + 6.0, 4.0, 32.0);
    RoundedRect {
        rect: thumb_rect,
        radius: Radius::Full,
        fill: Some((palette.on_surface_variant, 0.6)),
        stroke: None,
    }
    .draw(canvas);

    // Palette preview on the right side of the scheme list (x0 + 320.0)
    let selected_scheme = noriba_config::find_color_scheme("campbell")
        .unwrap_or(&noriba_config::builtin_color_schemes()[0]);
    let preview_box_rect = Rect::new(x0 + 320.0, cur_y, 180.0, 92.0);
    RoundedRect {
        rect: preview_box_rect,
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
            preview_box_rect.x + 8.0,
            preview_box_rect.y + 6.0,
            164.0,
            14.0,
        ),
        "Palette Preview (16 colors)",
        TextStyle::LabelSm,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);

    let chip_w = 17.0;
    let chip_h = 16.0;
    let chip_gap = 3.0;
    let chip_x0 = preview_box_rect.x + 10.0;
    let chip_y0 = preview_box_rect.y + 25.0;
    for i in 0..16 {
        let (row, col) = (i / 8, i % 8);
        let cx = chip_x0 + col as f32 * (chip_w + chip_gap);
        let cy = chip_y0 + row as f32 * (chip_h + chip_gap);
        let c = selected_scheme.palette[i];
        let rgb = Rgb::new(c.0, c.1, c.2);
        RoundedRect {
            rect: Rect::new(cx, cy, chip_w, chip_h),
            radius: Radius::Sm,
            fill: Some((rgb, 1.0)),
            stroke: Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 0.5,
                width_px: 0.5,
            }),
        }
        .draw(canvas);
    }

    // Sample terminal text line inside preview card
    let sample_bg_rect = Rect::new(
        chip_x0,
        chip_y0 + 2.0 * (chip_h + chip_gap) + 4.0,
        157.0,
        18.0,
    );
    let sel_bg = Rgb::new(
        selected_scheme.default_bg.0,
        selected_scheme.default_bg.1,
        selected_scheme.default_bg.2,
    );
    let sel_fg = Rgb::new(
        selected_scheme.default_fg.0,
        selected_scheme.default_fg.1,
        selected_scheme.default_fg.2,
    );
    RoundedRect {
        rect: sample_bg_rect,
        radius: Radius::Sm,
        fill: Some((sel_bg, 1.0)),
        stroke: None,
    }
    .draw(canvas);
    Text::new(
        Rect::new(
            sample_bg_rect.x + 6.0,
            sample_bg_rect.y + 1.0,
            sample_bg_rect.width - 12.0,
            16.0,
        ),
        "$ echo 'Hello, noriba!'",
        TextStyle::BodySm,
        sel_fg,
    )
    .draw(canvas, fonts);

    // ── 4. Drag & Drop Section (Bell lives in the Notifications tab) ──
    cur_y = rect.y + 422.0;
    Text::new(
        Rect::new(x0, cur_y, 230.0, 16.0),
        "Drag & Drop",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);

    cur_y += 20.0;
    let dnd_rect = Rect::new(x0, cur_y, 230.0, 28.0);
    RoundedRect {
        rect: dnd_rect,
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
            dnd_rect.x,
            dnd_rect.y + (dnd_rect.height - 16.0) / 2.0,
            dnd_rect.width,
            16.0,
        ),
        "WSL Path Translation: Disabled",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_align(TextAlign::Center)
    .draw(canvas, fonts);

    // ── 4b. Clipboard Section (v0.4.15) ──
    Text::new(
        Rect::new(x0, rect.y + 482.0, 230.0, 16.0),
        "Clipboard",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);
    for (col, label) in [
        (0.0, "Copy on Select: Enabled"),
        (250.0, "Right-Click Paste: Enabled"),
    ] {
        let toggle_rect = Rect::new(x0 + col, rect.y + 502.0, 230.0, 28.0);
        RoundedRect {
            rect: toggle_rect,
            radius: Radius::Sm,
            fill: Some((palette.surface_subtle, 1.0)),
            stroke: Some(StrokeSpec {
                color: palette.primary,
                alpha: 1.0,
                width_px: 1.5,
            }),
        }
        .draw(canvas);
        Text::new(
            Rect::new(
                toggle_rect.x,
                toggle_rect.y + (toggle_rect.height - 16.0) / 2.0,
                toggle_rect.width,
                16.0,
            ),
            label,
            TextStyle::LabelMd,
            palette.primary,
        )
        .with_align(TextAlign::Center)
        .draw(canvas, fonts);
    }

    // ── 5. Footer Buttons ──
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
    use noriba_config::{AppTheme, ThemeConcept, ThemeMode};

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
