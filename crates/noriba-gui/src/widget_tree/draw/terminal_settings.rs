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
    let rect = frame.rect;
    let x0 = rect.x + ModalFrame::BODY_PADDING_DIP;
    let body_w = rect.width - ModalFrame::BODY_PADDING_DIP * 2.0;

    // ── 1. Font Section ──
    let mut cur_y = rect.y + 46.0;
    Text::new(
        Rect::new(x0, cur_y + 2.0, 90.0, 16.0),
        "Font Family",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(canvas, fonts);

    // Current font badge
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
    .draw(canvas);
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
    .draw(canvas, fonts);

    Text::new(
        Rect::new(x0 + 320.0, cur_y + 2.0, 180.0, 16.0),
        "Size",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(canvas, fonts);

    // Search field
    draw_modal_text_field(canvas, fonts, palette, &view.font_filter);

    // Size field
    draw_modal_text_field(canvas, fonts, palette, &view.font_size);

    // Minus button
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
    .draw(canvas);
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
    .draw(canvas, fonts);
    if view.size_minus_focused {
        FocusRing::new(view.size_minus_rect, Radius::Sm).draw(canvas, palette);
    }

    // Plus button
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
    .draw(canvas);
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
    .draw(canvas, fonts);
    if view.size_plus_focused {
        FocusRing::new(view.size_plus_rect, Radius::Sm).draw(canvas, palette);
    }

    // Candidate list box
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
    .draw(canvas);

    for (row_rect, font_name, is_selected, _) in &view.candidate_rows {
        if *is_selected {
            RoundedRect {
                rect: *row_rect,
                radius: Radius::Sm,
                fill: Some((palette.surface_mint_subtle, 1.0)),
                stroke: None,
            }
            .draw(canvas);
        }
        let text_color = if *is_selected {
            palette.primary_teal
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
            font_name.clone(),
            TextStyle::LabelMd,
            text_color,
        )
        .with_alpha(alpha)
        .draw(canvas, fonts);
    }

    // Candidate scrollbar track and thumb
    RoundedRect {
        rect: view.scroll_track_rect,
        radius: Radius::Full,
        fill: Some((palette.canvas_bg, 1.0)),
        stroke: None,
    }
    .draw(canvas);

    RoundedRect {
        rect: view.scroll_thumb_rect,
        radius: Radius::Full,
        fill: Some((palette.on_surface_variant, 0.6)),
        stroke: None,
    }
    .draw(canvas);

    // ── 2. Cursor Section ──
    cur_y = rect.y + 208.0;
    Text::new(
        Rect::new(x0, cur_y, body_w, 16.0),
        "Cursor",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(canvas, fonts);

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
        RoundedRect {
            rect: *btn_rect,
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
            *label,
            TextStyle::LabelMd,
            text_color,
        )
        .with_align(TextAlign::Center)
        .with_alpha(alpha)
        .draw(canvas, fonts);
        if *is_focused {
            FocusRing::new(*btn_rect, Radius::Sm).draw(canvas, palette);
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
    RoundedRect {
        rect: *blink_rect,
        radius: Radius::Sm,
        fill,
        stroke,
    }
    .draw(canvas);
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
    .draw(canvas, fonts);
    if *blink_focused {
        FocusRing::new(*blink_rect, Radius::Sm).draw(canvas, palette);
    }

    // ── 3. Terminal Color Scheme Section ──
    cur_y = rect.y + 266.0;
    Text::new(
        Rect::new(x0, cur_y, body_w, 16.0),
        "Terminal Color Scheme",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(canvas, fonts);

    // Scheme list container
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
    .draw(canvas);

    for (row_rect, display_name, dots, is_selected, _) in &view.scheme_rows {
        if *is_selected {
            RoundedRect {
                rect: *row_rect,
                radius: Radius::Sm,
                fill: Some((palette.surface_mint_subtle, 1.0)),
                stroke: None,
            }
            .draw(canvas);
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
            RoundedRect {
                rect: dot_rect,
                radius: Radius::Full,
                fill: Some((*dot_rgb, 1.0)),
                stroke: None,
            }
            .draw(canvas);
        }

        let text_x = row_rect.x + 38.0;
        let text_w = (row_rect.width - 42.0).max(0.0);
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
        .draw(canvas, fonts);
    }

    // Scheme scrollbar track & thumb
    RoundedRect {
        rect: view.scheme_scroll_track_rect,
        radius: Radius::Full,
        fill: Some((palette.canvas_bg, 1.0)),
        stroke: None,
    }
    .draw(canvas);

    RoundedRect {
        rect: view.scheme_scroll_thumb_rect,
        radius: Radius::Full,
        fill: Some((palette.on_surface_variant, 0.6)),
        stroke: None,
    }
    .draw(canvas);

    if view.scheme_list_focused {
        FocusRing::new(view.scheme_list_rect, Radius::Sm).draw(canvas, palette);
    }

    // Scheme palette preview box (right side)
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
    .draw(canvas);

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
    .draw(canvas, fonts);

    let chip_w = 17.0;
    let chip_h = 16.0;
    let chip_gap = 3.0;
    let chip_x0 = view.scheme_preview_box_rect.x + 10.0;
    let chip_y0 = view.scheme_preview_box_rect.y + 25.0;
    for i in 0..16 {
        let (row, col) = (i / 8, i % 8);
        let cx = chip_x0 + col as f32 * (chip_w + chip_gap);
        let cy = chip_y0 + row as f32 * (chip_h + chip_gap);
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
        .draw(canvas);
    }

    let sample_bg_rect = Rect::new(
        chip_x0,
        chip_y0 + 2.0 * (chip_h + chip_gap) + 4.0,
        157.0,
        18.0,
    );
    RoundedRect {
        rect: sample_bg_rect,
        radius: Radius::Sm,
        fill: Some((view.scheme_preview_bg, 1.0)),
        stroke: None,
    }
    .draw(canvas);
    Text::new(
        Rect::new(chip_x0 + 6.0, sample_bg_rect.y + 1.0, 145.0, 16.0),
        "noriba terminal",
        TextStyle::BodySm,
        view.scheme_preview_fg,
    )
    .with_alpha(alpha)
    .draw(canvas, fonts);

    // ── 4. Bottom-left panel and Bell Notification Sections (2-column layout) ──
    cur_y = rect.y + 386.0;
    Text::new(
        Rect::new(x0, cur_y, 230.0, 16.0),
        view.bottom_left_heading,
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(canvas, fonts);

    Text::new(
        Rect::new(x0 + 250.0, cur_y, 230.0, 16.0),
        "Bell Notification",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(canvas, fonts);

    draw_setting_button(canvas, fonts, palette, alpha, &view.bottom_left);
    draw_setting_button(canvas, fonts, palette, alpha, &view.bell_mode);

    // ── 4b. Clipboard Section (v0.4.15) ──
    Text::new(
        Rect::new(x0, view.copy_on_select.0.y - 20.0, 230.0, 16.0),
        "Clipboard",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(canvas, fonts);
    draw_setting_button(canvas, fonts, palette, alpha, &view.copy_on_select);
    draw_setting_button(canvas, fonts, palette, alpha, &view.right_click_paste);

    // ── 4c. OS Notifications Section (v0.5.2) ──
    Text::new(
        Rect::new(x0, view.os_notifications.0.y - 20.0, 230.0, 16.0),
        "Notifications",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(canvas, fonts);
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

    // ── 5. Footer Buttons ──
    draw_modal_button(canvas, fonts, palette, &view.cancel_button);
    draw_modal_button(canvas, fonts, palette, &view.save_button);
}

/// One toggle / selector button of the Terminal Settings modal: teal when
/// active, outlined when not, with a focus ring when focused.
fn draw_setting_button(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    alpha: f32,
    button: &(Rect, String, bool, bool, WidgetId),
) {
    let (rect, label, active, focused, _) = button;
    let (fill, stroke, text_color) = if *active {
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
    RoundedRect {
        rect: *rect,
        radius: Radius::Sm,
        fill,
        stroke,
    }
    .draw(canvas);
    Text::new(
        Rect::new(
            rect.x,
            rect.y + (rect.height - 16.0) / 2.0,
            rect.width,
            16.0,
        ),
        label.clone(),
        TextStyle::LabelMd,
        text_color,
    )
    .with_align(TextAlign::Center)
    .with_alpha(alpha)
    .draw(canvas, fonts);
    if *focused {
        FocusRing::new(*rect, Radius::Sm).draw(canvas, palette);
    }
}
