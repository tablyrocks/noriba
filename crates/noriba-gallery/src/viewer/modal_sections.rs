//! Layout of the Modals showcase section (Task 14, v0.3.3 spec §9.2).
//!
//! Draws 9 static snapshots — two NameEntry forms, four Confirm forms,
//! and three animation-alpha samples — from `noriba-gallery` primitives
//! only (`ModalFrame`, `ModalButton`, `TextField`, `RoundedRect`, `Text`).
//! `noriba-gui`'s `Modal` state machine / `ModalFormView` cannot be
//! imported here (dependency direction runs the other way — see
//! CLAUDE.md's workspace layout), so this module hand-composes the same
//! chrome instead: it mirrors `noriba_gui::widget_tree::draw`'s
//! `draw_modal` / `draw_modal_button` / `draw_modal_body_lines`, kept in
//! sync by eye rather than by shared code.
//!
//! Per `noriba_gui::state::modal::ModalAnimation`, the open/close
//! animation only fades alpha — the ~4% scale is deliberately dropped
//! (scaling the frame would pull it out from under a text field/buttons
//! that never moved) — so the three animation entries below vary `alpha`
//! only, matching that established behavior rather than the plan's
//! original "alpha + scale" sketch.

#![cfg(target_os = "windows")]

use crate::fonts::FontLoader;
use crate::primitives::{
    BodyMdFontMetrics, DrawError, ElevationShadow, FocusRing, InteractionState, ModalButton,
    ModalButtonKind, Rect, RoundedRect, StrokeSpec, Text, TextAlign, TextField,
};
use crate::tokens::{Palette, Radius, Rgb, TextStyle};
use crate::viewer::sections::CANVAS_PAD_X;
use crate::widgets::ModalFrame;
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ROUNDED_RECT, ID2D1DeviceContext, ID2D1RenderTarget,
};
use windows::core::Interface;

const MODAL_GAP_X: f32 = 40.0;
const LABEL_HEIGHT: f32 = 22.0;
const ROW_GAP: f32 = 32.0;

/// Total height of the modals page in DIPs. Hand-maintained alongside
/// `draw_modals_page` — mirror any row change here too.
pub fn calculate_total_height() -> f32 {
    let header = 20.0 + 60.0;
    let row = |h: f32| LABEL_HEIGHT + h + ROW_GAP;
    // NameEntry row, Delete row, Close/Exit row, two animation rows, Terminal Settings mockup row.
    header + row(180.0) + row(220.0) + row(200.0) + row(200.0) + row(200.0) + row(520.0) + 40.0
}

struct ShowcaseButton {
    label: String,
    kind: ModalButtonKind,
    enabled: bool,
    focused: bool,
}

enum ModalBody {
    NameEntry {
        field: TextField,
        buttons: [ShowcaseButton; 2],
    },
    Confirm {
        lines: Vec<String>,
        buttons: [ShowcaseButton; 2],
    },
}

pub fn draw_modals_page(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    elevation_shadows: &[ElevationShadow],
    canvas_width: f32,
    top_y: f32,
) -> Result<(), DrawError> {
    let _ = canvas_width;
    // Level2 matches noriba_gui::widget_tree::draw::draw_modal's own
    // shadow choice for the modal card.
    let shadow = &elevation_shadows[1];
    let mut y = top_y + 20.0;

    Text::new(
        Rect::new(CANVAS_PAD_X, y, 800.0, 40.0),
        "Modals (Task 14)",
        TextStyle::HeadlineMd,
        palette.on_surface,
    )
    .draw(ctx, fonts)?;
    y += 60.0;

    let col0 = CANVAS_PAD_X;
    let col1 = CANVAS_PAD_X + ModalFrame::DEFAULT_WIDTH_DIP + MODAL_GAP_X;

    // ── Row 1: NameEntry ──
    y += LABEL_HEIGHT;
    {
        let mut field = TextField::new(Rect::new(0.0, 0.0, 0.0, 0.0), "");
        field.focused = true;
        draw_modal_showcase(
            ctx,
            fonts,
            palette,
            shadow,
            Rect::new(col0, y, ModalFrame::DEFAULT_WIDTH_DIP, 180.0),
            "NameEntry (New Project)",
            "New project",
            1.0,
            ModalBody::NameEntry {
                field,
                buttons: [
                    ShowcaseButton {
                        label: "Cancel".into(),
                        kind: ModalButtonKind::Secondary,
                        enabled: true,
                        focused: false,
                    },
                    ShowcaseButton {
                        label: "Create".into(),
                        kind: ModalButtonKind::Primary,
                        enabled: false, // empty name fails Modal::primary_enabled
                        focused: false,
                    },
                ],
            },
        )?;
    }
    {
        let mut field = TextField::new(Rect::new(0.0, 0.0, 0.0, 0.0), "my-project");
        field.focused = true;
        draw_modal_showcase(
            ctx,
            fonts,
            palette,
            shadow,
            Rect::new(col1, y, ModalFrame::DEFAULT_WIDTH_DIP, 180.0),
            "NameEntry (Rename Project)",
            "Rename project",
            1.0,
            ModalBody::NameEntry {
                field,
                buttons: [
                    ShowcaseButton {
                        label: "Cancel".into(),
                        kind: ModalButtonKind::Secondary,
                        enabled: true,
                        focused: false,
                    },
                    ShowcaseButton {
                        label: "Save".into(),
                        kind: ModalButtonKind::Primary,
                        enabled: true,
                        focused: false,
                    },
                ],
            },
        )?;
    }
    y += 180.0 + ROW_GAP;

    // ── Row 2: Delete Project confirms ──
    y += LABEL_HEIGHT;
    draw_modal_showcase(
        ctx,
        fonts,
        palette,
        shadow,
        Rect::new(col0, y, ModalFrame::DEFAULT_WIDTH_DIP, 220.0),
        "Confirm (Delete Project, 3 terminals)",
        "Delete project?",
        1.0,
        ModalBody::Confirm {
            lines: vec![
                "\"my-project\" will be removed along with 3 running terminals.".into(),
                "This cannot be undone.".into(),
            ],
            buttons: confirm_buttons("Delete", true),
        },
    )?;
    draw_modal_showcase(
        ctx,
        fonts,
        palette,
        shadow,
        Rect::new(col1, y, ModalFrame::DEFAULT_WIDTH_DIP, 220.0),
        "Confirm (Delete Project, 0 terminals)",
        "Delete project?",
        1.0,
        ModalBody::Confirm {
            lines: vec![
                "\"empty\" has no terminals.".into(),
                "This cannot be undone.".into(),
            ],
            buttons: confirm_buttons("Delete", true),
        },
    )?;
    y += 220.0 + ROW_GAP;

    // ── Row 3: Close Terminal / Exit App confirms ──
    y += LABEL_HEIGHT;
    draw_modal_showcase(
        ctx,
        fonts,
        palette,
        shadow,
        Rect::new(col0, y, ModalFrame::DEFAULT_WIDTH_DIP, 200.0),
        "Confirm (Close Terminal)",
        "Close terminal?",
        1.0,
        ModalBody::Confirm {
            lines: vec![
                "Close \"shell-1\"?".into(),
                "The running shell will be terminated.".into(),
            ],
            buttons: confirm_buttons("Close", true),
        },
    )?;
    draw_modal_showcase(
        ctx,
        fonts,
        palette,
        shadow,
        Rect::new(col1, y, ModalFrame::DEFAULT_WIDTH_DIP, 200.0),
        "Confirm (Exit App, 5 terminals)",
        "Quit noriba?",
        1.0,
        ModalBody::Confirm {
            lines: vec![
                "5 running terminal(s) will be closed.".into(),
                "Quit anyway?".into(),
            ],
            buttons: confirm_buttons("Quit", true),
        },
    )?;
    y += 200.0 + ROW_GAP;

    // ── Row 4/5: animation alpha samples (Opening / Idle / Closing) ──
    // Reuses the ExitApp form's content — only `alpha` changes — since
    // the animation drives the whole frame's opacity regardless of which
    // form is open.
    y += LABEL_HEIGHT;
    draw_modal_showcase(
        ctx,
        fonts,
        palette,
        shadow,
        Rect::new(col0, y, ModalFrame::DEFAULT_WIDTH_DIP, 200.0),
        "Animation Opening 50%",
        "Quit noriba?",
        0.5,
        ModalBody::Confirm {
            lines: vec![
                "5 running terminal(s) will be closed.".into(),
                "Quit anyway?".into(),
            ],
            buttons: confirm_buttons("Quit", true),
        },
    )?;
    draw_modal_showcase(
        ctx,
        fonts,
        palette,
        shadow,
        Rect::new(col1, y, ModalFrame::DEFAULT_WIDTH_DIP, 200.0),
        "Animation Idle",
        "Quit noriba?",
        1.0,
        ModalBody::Confirm {
            lines: vec![
                "5 running terminal(s) will be closed.".into(),
                "Quit anyway?".into(),
            ],
            buttons: confirm_buttons("Quit", true),
        },
    )?;
    y += 200.0 + ROW_GAP;

    y += LABEL_HEIGHT;
    draw_modal_showcase(
        ctx,
        fonts,
        palette,
        shadow,
        Rect::new(col0, y, ModalFrame::DEFAULT_WIDTH_DIP, 200.0),
        "Animation Closing 50%",
        "Quit noriba?",
        0.5,
        ModalBody::Confirm {
            lines: vec![
                "5 running terminal(s) will be closed.".into(),
                "Quit anyway?".into(),
            ],
            buttons: confirm_buttons("Quit", true),
        },
    )?;
    y += 200.0 + ROW_GAP;

    // ── Row 6: Terminal Settings Modal (v0.4.0) ──
    y += LABEL_HEIGHT;
    draw_terminal_settings_mockup(
        ctx,
        fonts,
        palette,
        shadow,
        Rect::new(col0, y, 540.0, 520.0),
        "Terminal Settings Modal (v0.4.0)",
    )?;

    Ok(())
}

/// Standard Confirm footer: Cancel (Secondary, left) + a destructive
/// action (right), matching `Modal::{delete_project,close_terminal,
/// exit_app}`'s shared default focus — Cancel starts focused
/// (`focused_ordinal: 0`).
fn confirm_buttons(destructive_label: &str, cancel_focused: bool) -> [ShowcaseButton; 2] {
    [
        ShowcaseButton {
            label: "Cancel".into(),
            kind: ModalButtonKind::Secondary,
            enabled: true,
            focused: cancel_focused,
        },
        ShowcaseButton {
            label: destructive_label.into(),
            kind: ModalButtonKind::Destructive,
            enabled: true,
            focused: !cancel_focused,
        },
    ]
}

/// Draws one modal card: a per-entry caption above `rect`, then the
/// frame (shadow + rounded bg + title) and its body (name-entry field or
/// confirm lines) plus footer buttons, all at `alpha`.
#[allow(clippy::too_many_arguments)]
fn draw_modal_showcase(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    shadow: &ElevationShadow,
    rect: Rect,
    label: &str,
    title: &str,
    alpha: f32,
    body: ModalBody,
) -> Result<(), DrawError> {
    Text::new(
        Rect::new(rect.x, rect.y - LABEL_HEIGHT, rect.width, LABEL_HEIGHT),
        label,
        TextStyle::LabelLg,
        palette.on_surface_variant,
    )
    .draw(ctx, fonts)?;

    shadow.draw(ctx, rect)?;

    // `ModalFrame::CORNER_RADIUS_DIP` (12px) has no matching `Radius`
    // preset, so the background is filled directly — same approach
    // `noriba_gui::widget_tree::draw::draw_modal` uses.
    let rt: ID2D1RenderTarget = ctx
        .cast()
        .map_err(|e| DrawError::D2d(format!("cast ID2D1RenderTarget: {e}")))?;
    let bg_rounded = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: rect.x,
            top: rect.y,
            right: rect.right(),
            bottom: rect.bottom(),
        },
        radiusX: ModalFrame::CORNER_RADIUS_DIP,
        radiusY: ModalFrame::CORNER_RADIUS_DIP,
    };
    let bg_brush = unsafe {
        rt.CreateSolidColorBrush(&to_d2d_color(palette.surface_card, alpha), None)
            .map_err(|e| DrawError::D2d(format!("CreateSolidColorBrush modal bg: {e}")))?
    };
    unsafe { ctx.FillRoundedRectangle(&bg_rounded, &bg_brush) };

    let frame = ModalFrame {
        rect,
        title: title.to_string(),
    };
    let title_rect = frame.title_rect();
    Text::new(
        Rect::new(
            title_rect.x + ModalFrame::BODY_PADDING_DIP,
            title_rect.y + ModalFrame::TITLE_TOP_PADDING_DIP,
            (title_rect.width - ModalFrame::BODY_PADDING_DIP * 2.0).max(0.0),
            (title_rect.height - ModalFrame::TITLE_TOP_PADDING_DIP).max(0.0),
        ),
        title.to_string(),
        TextStyle::HeadlineSm,
        palette.on_surface,
    )
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    let body_rect = frame.body_rect();
    let btn_rects = frame.footer_button_rects(2);
    match body {
        ModalBody::NameEntry { mut field, buttons } => {
            field.rect = Rect::new(
                body_rect.x + ModalFrame::BODY_PADDING_DIP,
                body_rect.y + ModalFrame::BODY_PADDING_DIP,
                (body_rect.width - ModalFrame::BODY_PADDING_DIP * 2.0).max(0.0),
                32.0,
            );
            let metrics = BodyMdFontMetrics(fonts);
            field.draw(ctx, fonts, palette, &metrics)?;
            if field.focused {
                FocusRing::new(field.rect, Radius::Sm).draw(ctx, palette)?;
            }
            draw_showcase_button(ctx, fonts, palette, &buttons[0], btn_rects[0])?;
            draw_showcase_button(ctx, fonts, palette, &buttons[1], btn_rects[1])?;
        }
        ModalBody::Confirm { lines, buttons } => {
            let line_h = TextStyle::BodyMd.line_height_px();
            let mut ly = body_rect.y + ModalFrame::BODY_PADDING_DIP;
            for line in &lines {
                Text::new(
                    Rect::new(
                        body_rect.x + ModalFrame::BODY_PADDING_DIP,
                        ly,
                        (body_rect.width - ModalFrame::BODY_PADDING_DIP * 2.0).max(0.0),
                        line_h,
                    ),
                    line.clone(),
                    TextStyle::BodyMd,
                    palette.on_surface,
                )
                .with_alpha(alpha)
                .draw(ctx, fonts)?;
                ly += line_h + 4.0;
            }
            draw_showcase_button(ctx, fonts, palette, &buttons[0], btn_rects[0])?;
            draw_showcase_button(ctx, fonts, palette, &buttons[1], btn_rects[1])?;
        }
    }

    Ok(())
}

fn draw_showcase_button(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    button: &ShowcaseButton,
    rect: Rect,
) -> Result<(), DrawError> {
    let btn = ModalButton {
        rect,
        label: button.label.clone(),
        kind: button.kind,
        enabled: button.enabled,
        focused: button.focused,
        interaction: if button.enabled {
            InteractionState::Idle
        } else {
            InteractionState::Disabled
        },
    };
    let stroke = match btn.kind {
        ModalButtonKind::Secondary => Some(StrokeSpec {
            color: palette.primary_teal,
            alpha: 1.0,
            width_px: 2.0,
        }),
        ModalButtonKind::Primary | ModalButtonKind::Destructive => None,
    };
    RoundedRect {
        rect: btn.rect,
        radius: Radius::Sm,
        fill: Some((btn.fill_color(palette), if btn.enabled { 1.0 } else { 0.5 })),
        stroke,
    }
    .draw(ctx)?;

    let line_h = TextStyle::LabelLg.line_height_px();
    Text::new(
        Rect::new(
            btn.rect.x,
            btn.rect.y + (btn.rect.height - line_h) / 2.0,
            btn.rect.width,
            line_h,
        ),
        btn.label.clone(),
        TextStyle::LabelLg,
        btn.text_color(palette),
    )
    .with_align(TextAlign::Center)
    .draw(ctx, fonts)?;

    if btn.focused {
        FocusRing::new(btn.rect, Radius::Sm).draw(ctx, palette)?;
    }
    Ok(())
}

fn to_d2d_color(rgb: Rgb, alpha: f32) -> D2D1_COLOR_F {
    let [r, g, b, a] = rgb.to_rgba_f32(alpha);
    D2D1_COLOR_F { r, g, b, a }
}

/// Draws a visual showcase of the Terminal Settings modal (v0.4.0, 540×500 DIP).
fn draw_terminal_settings_mockup(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    shadow: &ElevationShadow,
    rect: Rect,
    label: &str,
) -> Result<(), DrawError> {
    Text::new(
        Rect::new(rect.x, rect.y - LABEL_HEIGHT, rect.width, LABEL_HEIGHT),
        label,
        TextStyle::LabelLg,
        palette.on_surface_variant,
    )
    .draw(ctx, fonts)?;

    shadow.draw(ctx, rect)?;

    let rt: ID2D1RenderTarget = ctx
        .cast()
        .map_err(|e| DrawError::D2d(format!("cast ID2D1RenderTarget: {e}")))?;
    let bg_rounded = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: rect.x,
            top: rect.y,
            right: rect.right(),
            bottom: rect.bottom(),
        },
        radiusX: ModalFrame::CORNER_RADIUS_DIP,
        radiusY: ModalFrame::CORNER_RADIUS_DIP,
    };
    let bg_brush = unsafe {
        rt.CreateSolidColorBrush(&to_d2d_color(palette.surface_card, 1.0), None)
            .map_err(|e| DrawError::D2d(format!("CreateSolidColorBrush modal bg: {e}")))?
    };
    unsafe { ctx.FillRoundedRectangle(&bg_rounded, &bg_brush) };

    let frame = ModalFrame {
        rect,
        title: "Terminal Settings".to_string(),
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
    .draw(ctx, fonts)?;

    let x0 = rect.x + ModalFrame::BODY_PADDING_DIP;
    let body_w = rect.width - ModalFrame::BODY_PADDING_DIP * 2.0;
    let metrics = BodyMdFontMetrics(fonts);

    // ── 1. Font Section ──
    let mut cur_y = rect.y + 46.0;
    Text::new(
        Rect::new(x0, cur_y + 2.0, 90.0, 16.0),
        "Font Family",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .draw(ctx, fonts)?;

    // Current font badge (constantly visible selected font)
    let badge_rect = Rect::new(x0 + 96.0, cur_y, 140.0, 20.0);
    RoundedRect {
        rect: badge_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_mint_subtle, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.primary_teal,
            alpha: 0.6,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;
    Text::new(
        Rect::new(
            badge_rect.x + 6.0,
            badge_rect.y + (badge_rect.height - 14.0) / 2.0,
            badge_rect.width - 12.0,
            14.0,
        ),
        "Cascadia Mono",
        TextStyle::LabelSm,
        palette.primary_teal,
    )
    .with_align(TextAlign::Center)
    .draw(ctx, fonts)?;

    Text::new(
        Rect::new(x0 + 320.0, cur_y + 2.0, 180.0, 16.0),
        "Size",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .draw(ctx, fonts)?;

    cur_y += 24.0;
    let mut search_field = TextField::new(Rect::new(x0, cur_y, 300.0, 30.0), "cas");
    search_field.placeholder = "Search font...".into();
    search_field.focused = true;
    search_field.draw(ctx, fonts, palette, &metrics)?;
    FocusRing::new(search_field.rect, Radius::Sm).draw(ctx, palette)?;

    let size_field = TextField::new(Rect::new(x0 + 320.0, cur_y, 60.0, 30.0), "14.0");
    size_field.draw(ctx, fonts, palette, &metrics)?;

    let minus_rect = Rect::new(x0 + 386.0, cur_y, 28.0, 30.0);
    RoundedRect {
        rect: minus_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;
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
    .draw(ctx, fonts)?;

    let plus_rect = Rect::new(x0 + 418.0, cur_y, 28.0, 30.0);
    RoundedRect {
        rect: plus_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;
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
    .draw(ctx, fonts)?;

    cur_y += 34.0;
    // Expanded candidate list: 92 DIP height (4 rows) + scrollbar
    let list_rect = Rect::new(x0, cur_y, 300.0, 92.0);
    RoundedRect {
        rect: list_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;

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
                fill: Some((palette.surface_mint_subtle, 1.0)),
                stroke: None,
            }
            .draw(ctx)?;
        }
        let text_color = if *selected {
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
            *name,
            TextStyle::LabelMd,
            text_color,
        )
        .draw(ctx, fonts)?;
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
        fill: Some((palette.canvas_bg, 1.0)),
        stroke: None,
    }
    .draw(ctx)?;
    let thumb_rect = Rect::new(track_rect.x, track_rect.y + 4.0, 4.0, 36.0);
    RoundedRect {
        rect: thumb_rect,
        radius: Radius::Full,
        fill: Some((palette.on_surface_variant, 0.6)),
        stroke: None,
    }
    .draw(ctx)?;

    // ── 2. Cursor Section ──
    cur_y = rect.y + 208.0;
    Text::new(
        Rect::new(x0, cur_y, body_w, 16.0),
        "Cursor",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .draw(ctx, fonts)?;

    cur_y += 20.0;
    let cursor_styles = [("Block", true), ("Underscore", false), ("Bar", false)];
    for (i, (c_label, active)) in cursor_styles.iter().enumerate() {
        let btn_rect = Rect::new(x0 + i as f32 * 84.0, cur_y, 80.0, 28.0);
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
                palette.on_surface,
            )
        };
        RoundedRect {
            rect: btn_rect,
            radius: Radius::Sm,
            fill,
            stroke,
        }
        .draw(ctx)?;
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
        .draw(ctx, fonts)?;
    }

    let blink_rect = Rect::new(x0 + 3.0 * 84.0 + 16.0, cur_y, 116.0, 28.0);
    RoundedRect {
        rect: blink_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_mint_subtle, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.primary_teal,
            alpha: 1.0,
            width_px: 1.5,
        }),
    }
    .draw(ctx)?;
    Text::new(
        Rect::new(
            blink_rect.x,
            blink_rect.y + (blink_rect.height - 16.0) / 2.0,
            blink_rect.width,
            16.0,
        ),
        "Blinking: ON",
        TextStyle::LabelMd,
        palette.primary_teal,
    )
    .with_align(TextAlign::Center)
    .draw(ctx, fonts)?;

    // ── 3. Terminal Color Scheme Section ──
    cur_y = rect.y + 266.0;
    Text::new(
        Rect::new(x0, cur_y + 2.0, 150.0, 16.0),
        "Terminal Color Scheme",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .draw(ctx, fonts)?;

    // Current scheme badge
    let scheme_badge_rect = Rect::new(x0 + 156.0, cur_y, 144.0, 20.0);
    RoundedRect {
        rect: scheme_badge_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_mint_subtle, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.primary_teal,
            alpha: 0.6,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;
    Text::new(
        Rect::new(
            scheme_badge_rect.x + 6.0,
            scheme_badge_rect.y + (scheme_badge_rect.height - 14.0) / 2.0,
            scheme_badge_rect.width - 12.0,
            14.0,
        ),
        "Campbell",
        TextStyle::LabelSm,
        palette.primary_teal,
    )
    .with_align(TextAlign::Center)
    .draw(ctx, fonts)?;

    cur_y += 24.0;
    // Candidate scheme list: 92 DIP height (4 rows) + scrollbar
    let scheme_list_rect = Rect::new(x0, cur_y, 300.0, 92.0);
    RoundedRect {
        rect: scheme_list_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;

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
                fill: Some((palette.surface_mint_subtle, 1.0)),
                stroke: None,
            }
            .draw(ctx)?;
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
            .draw(ctx)?;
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
        .draw(ctx, fonts)?;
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
        fill: Some((palette.canvas_bg, 1.0)),
        stroke: None,
    }
    .draw(ctx)?;
    let thumb_rect = Rect::new(track_rect.x, track_rect.y + 6.0, 4.0, 32.0);
    RoundedRect {
        rect: thumb_rect,
        radius: Radius::Full,
        fill: Some((palette.on_surface_variant, 0.6)),
        stroke: None,
    }
    .draw(ctx)?;

    // Palette preview on the right side of the scheme list (x0 + 320.0)
    let selected_scheme = noriba_config::find_color_scheme("campbell")
        .unwrap_or(&noriba_config::builtin_color_schemes()[0]);
    let preview_box_rect = Rect::new(x0 + 320.0, cur_y, 180.0, 92.0);
    RoundedRect {
        rect: preview_box_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;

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
    .draw(ctx, fonts)?;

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
        .draw(ctx)?;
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
    .draw(ctx)?;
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
    .draw(ctx, fonts)?;

    // ── 4. Drag & Drop & Bell Notification Sections (2-column layout) ──
    cur_y = rect.y + 386.0;
    Text::new(
        Rect::new(x0, cur_y, 230.0, 16.0),
        "Drag & Drop",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .draw(ctx, fonts)?;

    Text::new(
        Rect::new(x0 + 250.0, cur_y, 230.0, 16.0),
        "Bell Notification",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .draw(ctx, fonts)?;

    cur_y += 20.0;
    let dnd_rect = Rect::new(x0, cur_y, 230.0, 28.0);
    RoundedRect {
        rect: dnd_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;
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
    .draw(ctx, fonts)?;

    let bell_rect = Rect::new(x0 + 250.0, cur_y, 230.0, 28.0);
    RoundedRect {
        rect: bell_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_mint_subtle, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.primary_teal,
            alpha: 1.0,
            width_px: 1.5,
        }),
    }
    .draw(ctx)?;
    Text::new(
        Rect::new(
            bell_rect.x,
            bell_rect.y + (bell_rect.height - 16.0) / 2.0,
            bell_rect.width,
            16.0,
        ),
        "Bell Notification: All",
        TextStyle::LabelMd,
        palette.primary_teal,
    )
    .with_align(TextAlign::Center)
    .draw(ctx, fonts)?;

    // ── 5. Footer Buttons ──
    let footer_y = rect.y + rect.height - ModalFrame::FOOTER_HEIGHT_DIP
        + (ModalFrame::FOOTER_HEIGHT_DIP - 32.0) / 2.0;
    let save_rect = Rect::new(rect.x + rect.width - 20.0 - 96.0, footer_y, 96.0, 32.0);
    let cancel_rect = Rect::new(save_rect.x - 8.0 - 96.0, footer_y, 96.0, 32.0);

    draw_showcase_button(
        ctx,
        fonts,
        palette,
        &ShowcaseButton {
            label: "Cancel".into(),
            kind: ModalButtonKind::Secondary,
            enabled: true,
            focused: false,
        },
        cancel_rect,
    )?;
    draw_showcase_button(
        ctx,
        fonts,
        palette,
        &ShowcaseButton {
            label: "Save".into(),
            kind: ModalButtonKind::Primary,
            enabled: true,
            focused: false,
        },
        save_rect,
    )?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculate_total_height_includes_terminal_settings() {
        let total = calculate_total_height();
        assert_eq!(total, 1964.0);
    }
}
