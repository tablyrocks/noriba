//! Shared showcase-rendering engine used by every modal preview row:
//! the generic modal-card renderer (`draw_modal_showcase`), its button
//! renderer (`draw_showcase_button`), the `ShowcaseButton`/`ModalBody`
//! data shapes, and the standard Confirm footer builder
//! (`confirm_buttons`). This one engine draws both the project-CRUD
//! rows (NameEntry New/Rename, Confirm Delete) and the confirm rows
//! (Close Terminal, Exit App, animation samples) — it is not split
//! per modal kind because `draw_modals_page` dispatches all of them
//! through it with call-site-literal data.

use super::*;

pub(super) struct ShowcaseButton {
    pub(super) label: String,
    pub(super) kind: ModalButtonKind,
    pub(super) enabled: bool,
    pub(super) focused: bool,
}

pub(super) enum ModalBody {
    NameEntry {
        field: TextField,
        buttons: [ShowcaseButton; 2],
    },
    Confirm {
        lines: Vec<String>,
        buttons: [ShowcaseButton; 2],
    },
}

/// Standard Confirm footer: Cancel (Secondary, left) + a destructive
/// action (right), matching `Modal::{delete_project,close_terminal,
/// exit_app}`'s shared default focus — Cancel starts focused
/// (`focused_ordinal: 0`).
pub(super) fn confirm_buttons(
    destructive_label: &str,
    cancel_focused: bool,
) -> [ShowcaseButton; 2] {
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
pub(super) fn draw_modal_showcase(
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

pub(super) fn draw_showcase_button(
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
