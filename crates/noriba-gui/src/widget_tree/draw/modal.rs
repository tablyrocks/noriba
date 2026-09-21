use super::*;

/// Full-viewport dim behind an open modal (spec §9.2): a flat black
/// fill at `0.4 * opacity`, `opacity` being `Modal::scrim_opacity`'s
/// wall-clock fade so the scrim and the modal above it fade in/out
/// together.
pub(super) fn draw_scrim(
    ctx: &ID2D1DeviceContext,
    rect: Rect,
    opacity: f32,
) -> Result<(), DrawError> {
    let rt: ID2D1RenderTarget = ctx
        .cast()
        .map_err(|e| DrawError::D2d(format!("cast ID2D1RenderTarget: {e}")))?;
    let alpha = (0.4 * opacity).clamp(0.0, 1.0);
    let brush = unsafe {
        rt.CreateSolidColorBrush(&to_d2d_color(Rgb::new(0, 0, 0), alpha), None)
            .map_err(|e| DrawError::D2d(format!("CreateSolidColorBrush scrim: {e}")))?
    };
    let d2d_rect = D2D_RECT_F {
        left: rect.x,
        top: rect.y,
        right: rect.right(),
        bottom: rect.bottom(),
    };
    unsafe { ctx.FillRectangle(&d2d_rect, &brush) };
    Ok(())
}

fn modal_title(form_view: &ModalFormView) -> &str {
    match form_view {
        ModalFormView::NameEntry { title, .. } => title,
        ModalFormView::Confirm { title, .. } => title,
        ModalFormView::ShellPicker { title, .. } => title,
        ModalFormView::TerminalSettings(view) => &view.title,
    }
}

/// The topmost modal dialog (spec §9.2): background + shadow, title,
/// then either a name-entry text field or a confirm body, plus the
/// footer buttons either form carries. `alpha` is `Modal::scrim_opacity`
/// applied to the frame background and to every piece of drawn text;
/// see the call site in `walk_and_draw` for why the animation's ~4%
/// scale is not also applied here.
pub(super) fn draw_modal(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    shadow: &ElevationShadow,
    rect: Rect,
    form_view: &ModalFormView,
    alpha: f32,
) -> Result<(), DrawError> {
    shadow.draw(ctx, rect)?;

    // `ModalFrame::CORNER_RADIUS_DIP` (12px) has no matching `Radius`
    // enum preset, so the background is filled directly rather than via
    // `RoundedRect`.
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
        title: modal_title(form_view).to_string(),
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
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    match form_view {
        ModalFormView::NameEntry {
            text_field_view,
            buttons,
            error_text,
            ..
        } => {
            draw_modal_text_field(ctx, fonts, palette, text_field_view)?;
            if let Some(msg) = error_text {
                draw_modal_field_error(ctx, fonts, palette, text_field_view, msg)?;
            }
            for button in buttons {
                draw_modal_button(ctx, fonts, palette, button)?;
            }
        }
        ModalFormView::Confirm {
            body_lines,
            buttons,
            ..
        } => {
            draw_modal_body_lines(ctx, fonts, palette, &frame, body_lines, alpha)?;
            for button in buttons {
                draw_modal_button(ctx, fonts, palette, button)?;
            }
        }
        ModalFormView::ShellPicker {
            prompt,
            shell_buttons,
            cancel_button,
            ..
        } => {
            draw_modal_body_lines(
                ctx,
                fonts,
                palette,
                &frame,
                std::slice::from_ref(prompt),
                alpha,
            )?;
            for button in shell_buttons {
                draw_modal_button(ctx, fonts, palette, button)?;
            }
            draw_modal_button(ctx, fonts, palette, cancel_button)?;
        }
        ModalFormView::TerminalSettings(view) => {
            draw_terminal_settings(ctx, fonts, palette, &frame, view, alpha)?;
        }
    }
    Ok(())
}

/// Draws a modal's name-entry field by rebuilding a throwaway
/// `noriba_gallery::primitives::TextField` from the render-time
/// `TextFieldView` snapshot and reusing its own `draw` — the two share
/// every field `TextField::draw` reads (`rect`/`text`/`cursor_pos`/
/// `selection`/`focused`/`placeholder`/`ime`). `TextField::draw` has no
/// alpha parameter, so this always paints at full opacity even while the
/// surrounding frame is still fading in — an acceptable trade-off given
/// the fade is ~140ms.
pub(super) fn draw_modal_text_field(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    view: &TextFieldView,
) -> Result<(), DrawError> {
    let field = GalleryTextField {
        rect: view.rect,
        text: view.text.clone(),
        cursor_pos: view.cursor_pos,
        selection: view.selection.clone(),
        focused: view.focused,
        placeholder: view.placeholder.clone(),
        ime: view.ime.clone(),
        max_len: None,
        scroll_offset_dip: view.scroll_offset_dip,
    };
    let metrics = BodyMdFontMetrics(fonts);
    field.draw(ctx, fonts, palette, &metrics)?;
    if view.focused {
        FocusRing::new(view.rect, Radius::Sm).draw(ctx, palette)?;
    }
    Ok(())
}

/// Draws a name-conflict validation message below the modal's text
/// field (Manual QA finding B7) so a disabled Create/Save button has a
/// visible reason rather than just silently refusing to enable.
pub(super) fn draw_modal_field_error(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    text_field_view: &TextFieldView,
    message: &str,
) -> Result<(), DrawError> {
    let line_h = TextStyle::BodyMd.line_height_px();
    Text::new(
        Rect::new(
            text_field_view.rect.x,
            text_field_view.rect.bottom() + 6.0,
            text_field_view.rect.width,
            line_h,
        ),
        message.to_string(),
        TextStyle::BodyMd,
        palette.danger,
    )
    .draw(ctx, fonts)?;
    Ok(())
}

/// Draws one modal footer button (spec §9.2 `ModalButton`) by rebuilding
/// a throwaway `noriba_gallery::primitives::ModalButton` from the
/// render-time `ButtonView` snapshot — mirrors `draw_modal_text_field`'s
/// approach. `ModalButton` has no `draw` of its own (Task 1 only gave it
/// `fill_color`/`text_color`/`hit_test`), so this composes `RoundedRect`
/// + `Text` directly instead.
pub(super) fn draw_modal_button(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    button: &ButtonView,
) -> Result<(), DrawError> {
    let btn = ModalButton {
        rect: button.rect,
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
    // Secondary buttons have no fill contrast against the modal
    // background (both are `surface_card`), so unlike Primary/Destructive
    // they need a stroke drawn unconditionally — not just when the
    // FocusRing happens to be covering the same button.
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

/// Draws a confirm modal's body copy (spec §9.2), one `Text` per line
/// starting just below the frame's title, inside its `body_rect`.
pub(super) fn draw_modal_body_lines(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    frame: &ModalFrame,
    body_lines: &[String],
    alpha: f32,
) -> Result<(), DrawError> {
    let body = frame.body_rect();
    let line_h = TextStyle::BodyMd.line_height_px();
    let mut y = body.y + ModalFrame::BODY_PADDING_DIP;
    for line in body_lines {
        Text::new(
            Rect::new(
                body.x + ModalFrame::BODY_PADDING_DIP,
                y,
                (body.width - ModalFrame::BODY_PADDING_DIP * 2.0).max(0.0),
                line_h,
            ),
            line.clone(),
            TextStyle::BodyMd,
            palette.on_surface,
        )
        .with_alpha(alpha)
        .draw(ctx, fonts)?;
        y += line_h + 4.0;
    }
    Ok(())
}
