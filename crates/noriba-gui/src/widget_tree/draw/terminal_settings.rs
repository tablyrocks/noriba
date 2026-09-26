use super::modal::{draw_modal_button, draw_modal_text_field};
use super::*;

/// Draws the Terminal Settings modal dialog layout (v0.4.0, spec §3.3).
pub(super) fn draw_terminal_settings(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    frame: &ModalFrame,
    view: &TerminalSettingsView,
    alpha: f32,
) {
    let ctx = legacy_ctx(canvas);
    let rect = frame.rect;
    let x0 = rect.x + ModalFrame::BODY_PADDING_DIP;
    let body_w = rect.width - ModalFrame::BODY_PADDING_DIP * 2.0;

    // ── 1. Font Section ──
    let mut cur_y = rect.y + 46.0;
    legacy(
        canvas,
        Text::new(
            Rect::new(x0, cur_y + 2.0, 90.0, 16.0),
            "Font Family",
            TextStyle::LabelMd,
            palette.on_surface_variant,
        )
        .with_alpha(alpha)
        .draw(&ctx, fonts.legacy()),
    );

    // Current font badge
    legacy(
        canvas,
        RoundedRect {
            rect: view.font_badge_rect,
            radius: Radius::Sm,
            fill: Some((palette.surface_mint_subtle, 1.0)),
            stroke: Some(StrokeSpec {
                color: palette.primary_teal,
                alpha: 0.6,
                width_px: 1.0,
            }),
        }
        .draw(&ctx),
    );
    legacy(
        canvas,
        Text::new(
            Rect::new(
                view.font_badge_rect.x + 6.0,
                view.font_badge_rect.y + (view.font_badge_rect.height - 14.0) / 2.0,
                view.font_badge_rect.width - 12.0,
                14.0,
            ),
            view.selected_font.clone(),
            TextStyle::LabelSm,
            palette.primary_teal,
        )
        .with_align(TextAlign::Center)
        .with_alpha(alpha)
        .draw(&ctx, fonts.legacy()),
    );

    legacy(
        canvas,
        Text::new(
            Rect::new(x0 + 320.0, cur_y + 2.0, 180.0, 16.0),
            "Size",
            TextStyle::LabelMd,
            palette.on_surface_variant,
        )
        .with_alpha(alpha)
        .draw(&ctx, fonts.legacy()),
    );

    // Search field
    draw_modal_text_field(canvas, fonts, palette, &view.font_filter);

    // Size field
    draw_modal_text_field(canvas, fonts, palette, &view.font_size);

    // Minus button
    legacy(
        canvas,
        RoundedRect {
            rect: view.size_minus_rect,
            radius: Radius::Sm,
            fill: Some((palette.surface_card, 1.0)),
            stroke: Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
        }
        .draw(&ctx),
    );
    legacy(
        canvas,
        Text::new(
            Rect::new(
                view.size_minus_rect.x,
                view.size_minus_rect.y + (view.size_minus_rect.height - 16.0) / 2.0,
                view.size_minus_rect.width,
                16.0,
            ),
            "-",
            TextStyle::LabelMd,
            palette.on_surface,
        )
        .with_align(TextAlign::Center)
        .with_alpha(alpha)
        .draw(&ctx, fonts.legacy()),
    );
    if view.size_minus_focused {
        legacy(
            canvas,
            FocusRing::new(view.size_minus_rect, Radius::Sm).draw(&ctx, palette),
        );
    }

    // Plus button
    legacy(
        canvas,
        RoundedRect {
            rect: view.size_plus_rect,
            radius: Radius::Sm,
            fill: Some((palette.surface_card, 1.0)),
            stroke: Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
        }
        .draw(&ctx),
    );
    legacy(
        canvas,
        Text::new(
            Rect::new(
                view.size_plus_rect.x,
                view.size_plus_rect.y + (view.size_plus_rect.height - 16.0) / 2.0,
                view.size_plus_rect.width,
                16.0,
            ),
            "+",
            TextStyle::LabelMd,
            palette.on_surface,
        )
        .with_align(TextAlign::Center)
        .with_alpha(alpha)
        .draw(&ctx, fonts.legacy()),
    );
    if view.size_plus_focused {
        legacy(
            canvas,
            FocusRing::new(view.size_plus_rect, Radius::Sm).draw(&ctx, palette),
        );
    }

    // Candidate list box
    legacy(
        canvas,
        RoundedRect {
            rect: view.candidate_list_rect,
            radius: Radius::Sm,
            fill: Some((palette.surface_card, 1.0)),
            stroke: Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
        }
        .draw(&ctx),
    );

    for (row_rect, font_name, is_selected, _) in &view.candidate_rows {
        if *is_selected {
            legacy(
                canvas,
                RoundedRect {
                    rect: *row_rect,
                    radius: Radius::Sm,
                    fill: Some((palette.surface_mint_subtle, 1.0)),
                    stroke: None,
                }
                .draw(&ctx),
            );
        }
        let text_color = if *is_selected {
            palette.primary_teal
        } else {
            palette.on_surface
        };
        legacy(
            canvas,
            Text::new(
                Rect::new(
                    row_rect.x + 8.0,
                    row_rect.y + (row_rect.height - 16.0) / 2.0,
                    row_rect.width - 16.0,
                    16.0,
                ),
                font_name.clone(),
                TextStyle::LabelMd,
                text_color,
            )
            .with_alpha(alpha)
            .draw(&ctx, fonts.legacy()),
        );
    }

    // Candidate scrollbar track and thumb
    legacy(
        canvas,
        RoundedRect {
            rect: view.scroll_track_rect,
            radius: Radius::Full,
            fill: Some((palette.canvas_bg, 1.0)),
            stroke: None,
        }
        .draw(&ctx),
    );

    legacy(
        canvas,
        RoundedRect {
            rect: view.scroll_thumb_rect,
            radius: Radius::Full,
            fill: Some((palette.on_surface_variant, 0.6)),
            stroke: None,
        }
        .draw(&ctx),
    );

    // ── 2. Cursor Section ──
    cur_y = rect.y + 208.0;
    legacy(
        canvas,
        Text::new(
            Rect::new(x0, cur_y, body_w, 16.0),
            "Cursor",
            TextStyle::LabelMd,
            palette.on_surface_variant,
        )
        .with_alpha(alpha)
        .draw(&ctx, fonts.legacy()),
    );

    for (btn_rect, label, is_active, is_focused, _) in &view.cursor_styles {
        let (fill, stroke, text_color) = if *is_active {
            (
                Some((palette.surface_mint_subtle, 1.0)),
                Some(StrokeSpec {
                    color: palette.primary_teal,
                    alpha: 1.0,
                    width_px: 1.5,
                }),
                palette.primary_teal,
            )
        } else {
            (
                Some((palette.surface_card, 1.0)),
                Some(StrokeSpec {
                    color: palette.outline_variant,
                    alpha: 1.0,
                    width_px: 1.0,
                }),
                palette.on_surface,
            )
        };
        legacy(
            canvas,
            RoundedRect {
                rect: *btn_rect,
                radius: Radius::Sm,
                fill,
                stroke,
            }
            .draw(&ctx),
        );
        legacy(
            canvas,
            Text::new(
                Rect::new(
                    btn_rect.x,
                    btn_rect.y + (btn_rect.height - 16.0) / 2.0,
                    btn_rect.width,
                    16.0,
                ),
                *label,
                TextStyle::LabelMd,
                text_color,
            )
            .with_align(TextAlign::Center)
            .with_alpha(alpha)
            .draw(&ctx, fonts.legacy()),
        );
        if *is_focused {
            legacy(
                canvas,
                FocusRing::new(*btn_rect, Radius::Sm).draw(&ctx, palette),
            );
        }
    }

    // Cursor blink button
    let (blink_rect, blink_label, is_blinking, blink_focused, _) = &view.cursor_blink;
    let (fill, stroke, text_color) = if *is_blinking {
        (
            Some((palette.surface_mint_subtle, 1.0)),
            Some(StrokeSpec {
                color: palette.primary_teal,
                alpha: 1.0,
                width_px: 1.5,
            }),
            palette.primary_teal,
        )
    } else {
        (
            Some((palette.surface_card, 1.0)),
            Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
            palette.on_surface,
        )
    };
    legacy(
        canvas,
        RoundedRect {
            rect: *blink_rect,
            radius: Radius::Sm,
            fill,
            stroke,
        }
        .draw(&ctx),
    );
    legacy(
        canvas,
        Text::new(
            Rect::new(
                blink_rect.x,
                blink_rect.y + (blink_rect.height - 16.0) / 2.0,
                blink_rect.width,
                16.0,
            ),
            blink_label.clone(),
            TextStyle::LabelMd,
            text_color,
        )
        .with_align(TextAlign::Center)
        .with_alpha(alpha)
        .draw(&ctx, fonts.legacy()),
    );
    if *blink_focused {
        legacy(
            canvas,
            FocusRing::new(*blink_rect, Radius::Sm).draw(&ctx, palette),
        );
    }

    // ── 3. Terminal Color Scheme Section ──
    cur_y = rect.y + 266.0;
    legacy(
        canvas,
        Text::new(
            Rect::new(x0, cur_y, body_w, 16.0),
            "Terminal Color Scheme",
            TextStyle::LabelMd,
            palette.on_surface_variant,
        )
        .with_alpha(alpha)
        .draw(&ctx, fonts.legacy()),
    );

    // Scheme list container
    legacy(
        canvas,
        RoundedRect {
            rect: view.scheme_list_rect,
            radius: Radius::Sm,
            fill: Some((palette.surface_card, 1.0)),
            stroke: Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
        }
        .draw(&ctx),
    );

    for (row_rect, display_name, dots, is_selected, _) in &view.scheme_rows {
        if *is_selected {
            legacy(
                canvas,
                RoundedRect {
                    rect: *row_rect,
                    radius: Radius::Sm,
                    fill: Some((palette.surface_mint_subtle, 1.0)),
                    stroke: None,
                }
                .draw(&ctx),
            );
        }
        let text_color = if *is_selected {
            palette.primary_teal
        } else {
            palette.on_surface
        };

        // 3 preview dots
        let dot_diameter = 7.0;
        let dot_gap = 2.0;
        let dot_y = row_rect.y + (row_rect.height - dot_diameter) / 2.0;
        for (d, dot_rgb) in dots.iter().enumerate() {
            let dot_x = row_rect.x + 8.0 + d as f32 * (dot_diameter + dot_gap);
            let dot_rect = Rect::new(dot_x, dot_y, dot_diameter, dot_diameter);
            legacy(
                canvas,
                RoundedRect {
                    rect: dot_rect,
                    radius: Radius::Full,
                    fill: Some((*dot_rgb, 1.0)),
                    stroke: None,
                }
                .draw(&ctx),
            );
        }

        let text_x = row_rect.x + 38.0;
        let text_w = (row_rect.width - 42.0).max(0.0);
        legacy(
            canvas,
            Text::new(
                Rect::new(
                    text_x,
                    row_rect.y + (row_rect.height - 16.0) / 2.0,
                    text_w,
                    16.0,
                ),
                *display_name,
                TextStyle::LabelMd,
                text_color,
            )
            .with_alpha(alpha)
            .draw(&ctx, fonts.legacy()),
        );
    }

    // Scheme scrollbar track & thumb
    legacy(
        canvas,
        RoundedRect {
            rect: view.scheme_scroll_track_rect,
            radius: Radius::Full,
            fill: Some((palette.canvas_bg, 1.0)),
            stroke: None,
        }
        .draw(&ctx),
    );

    legacy(
        canvas,
        RoundedRect {
            rect: view.scheme_scroll_thumb_rect,
            radius: Radius::Full,
            fill: Some((palette.on_surface_variant, 0.6)),
            stroke: None,
        }
        .draw(&ctx),
    );

    if view.scheme_list_focused {
        legacy(
            canvas,
            FocusRing::new(view.scheme_list_rect, Radius::Sm).draw(&ctx, palette),
        );
    }

    // Scheme palette preview box (right side)
    legacy(
        canvas,
        RoundedRect {
            rect: view.scheme_preview_box_rect,
            radius: Radius::Sm,
            fill: Some((palette.surface_card, 1.0)),
            stroke: Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
        }
        .draw(&ctx),
    );

    legacy(
        canvas,
        Text::new(
            Rect::new(
                view.scheme_preview_box_rect.x + 8.0,
                view.scheme_preview_box_rect.y + 6.0,
                164.0,
                14.0,
            ),
            "Palette Preview (16 colors)",
            TextStyle::LabelSm,
            palette.on_surface_variant,
        )
        .with_alpha(alpha)
        .draw(&ctx, fonts.legacy()),
    );

    let chip_w = 17.0;
    let chip_h = 16.0;
    let chip_gap = 3.0;
    let chip_x0 = view.scheme_preview_box_rect.x + 10.0;
    let chip_y0 = view.scheme_preview_box_rect.y + 25.0;
    for i in 0..16 {
        let (row, col) = (i / 8, i % 8);
        let cx = chip_x0 + col as f32 * (chip_w + chip_gap);
        let cy = chip_y0 + row as f32 * (chip_h + chip_gap);
        legacy(
            canvas,
            RoundedRect {
                rect: Rect::new(cx, cy, chip_w, chip_h),
                radius: Radius::Sm,
                fill: Some((view.scheme_preview_palette[i], 1.0)),
                stroke: Some(StrokeSpec {
                    color: palette.outline_variant,
                    alpha: 0.5,
                    width_px: 0.5,
                }),
            }
            .draw(&ctx),
        );
    }

    let sample_bg_rect = Rect::new(
        chip_x0,
        chip_y0 + 2.0 * (chip_h + chip_gap) + 4.0,
        157.0,
        18.0,
    );
    legacy(
        canvas,
        RoundedRect {
            rect: sample_bg_rect,
            radius: Radius::Sm,
            fill: Some((view.scheme_preview_bg, 1.0)),
            stroke: None,
        }
        .draw(&ctx),
    );
    legacy(
        canvas,
        Text::new(
            Rect::new(chip_x0 + 6.0, sample_bg_rect.y + 1.0, 145.0, 16.0),
            "noriba terminal",
            TextStyle::BodySm,
            view.scheme_preview_fg,
        )
        .with_alpha(alpha)
        .draw(&ctx, fonts.legacy()),
    );

    // ── 4. Drag & Drop and Bell Notification Sections (2-column layout) ──
    cur_y = rect.y + 386.0;
    legacy(
        canvas,
        Text::new(
            Rect::new(x0, cur_y, 230.0, 16.0),
            "Drag & Drop",
            TextStyle::LabelMd,
            palette.on_surface_variant,
        )
        .with_alpha(alpha)
        .draw(&ctx, fonts.legacy()),
    );

    legacy(
        canvas,
        Text::new(
            Rect::new(x0 + 250.0, cur_y, 230.0, 16.0),
            "Bell Notification",
            TextStyle::LabelMd,
            palette.on_surface_variant,
        )
        .with_alpha(alpha)
        .draw(&ctx, fonts.legacy()),
    );

    let (wsl_rect, wsl_label, is_enabled, wsl_focused, _) = &view.wsl_dnd;
    let (fill, stroke, text_color) = if *is_enabled {
        (
            Some((palette.surface_mint_subtle, 1.0)),
            Some(StrokeSpec {
                color: palette.primary_teal,
                alpha: 1.0,
                width_px: 1.5,
            }),
            palette.primary_teal,
        )
    } else {
        (
            Some((palette.surface_card, 1.0)),
            Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
            palette.on_surface_variant,
        )
    };
    legacy(
        canvas,
        RoundedRect {
            rect: *wsl_rect,
            radius: Radius::Sm,
            fill,
            stroke,
        }
        .draw(&ctx),
    );
    legacy(
        canvas,
        Text::new(
            Rect::new(
                wsl_rect.x,
                wsl_rect.y + (wsl_rect.height - 16.0) / 2.0,
                wsl_rect.width,
                16.0,
            ),
            wsl_label.clone(),
            TextStyle::LabelMd,
            text_color,
        )
        .with_align(TextAlign::Center)
        .with_alpha(alpha)
        .draw(&ctx, fonts.legacy()),
    );
    if *wsl_focused {
        legacy(
            canvas,
            FocusRing::new(*wsl_rect, Radius::Sm).draw(&ctx, palette),
        );
    }

    let (bell_rect, bell_label, is_bell_active, bell_focused, _) = &view.bell_mode;
    let (bell_fill, bell_stroke, bell_text_color) = if *is_bell_active {
        (
            Some((palette.surface_mint_subtle, 1.0)),
            Some(StrokeSpec {
                color: palette.primary_teal,
                alpha: 1.0,
                width_px: 1.5,
            }),
            palette.primary_teal,
        )
    } else {
        (
            Some((palette.surface_card, 1.0)),
            Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
            palette.on_surface_variant,
        )
    };
    legacy(
        canvas,
        RoundedRect {
            rect: *bell_rect,
            radius: Radius::Sm,
            fill: bell_fill,
            stroke: bell_stroke,
        }
        .draw(&ctx),
    );
    legacy(
        canvas,
        Text::new(
            Rect::new(
                bell_rect.x,
                bell_rect.y + (bell_rect.height - 16.0) / 2.0,
                bell_rect.width,
                16.0,
            ),
            bell_label.clone(),
            TextStyle::LabelMd,
            bell_text_color,
        )
        .with_align(TextAlign::Center)
        .with_alpha(alpha)
        .draw(&ctx, fonts.legacy()),
    );
    if *bell_focused {
        legacy(
            canvas,
            FocusRing::new(*bell_rect, Radius::Sm).draw(&ctx, palette),
        );
    }

    // ── 5. Footer Buttons ──
    draw_modal_button(canvas, fonts, palette, &view.cancel_button);
    draw_modal_button(canvas, fonts, palette, &view.save_button);
}
