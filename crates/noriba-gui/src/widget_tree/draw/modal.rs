use super::*;

/// Top-left origin for drawing inside a dedicated native modal window (spec §5.3).
pub fn modal_window_origin() -> (f32, f32) {
    (0.0, 0.0)
}

/// Retrieve the modal title for a given form view snapshot.
pub fn modal_title_for_window(form_view: &ModalFormView) -> &str {
    modal_title(form_view)
}

/// Draws the modal dialog content for a dedicated native modal window (spec §5.3).
/// Origin is always (0.0, 0.0) at the top-left of the modal client window.
/// Background is filled with `palette.surface_card` across `Rect::new(0.0, 0.0, width, height)`.
/// Native DWM draws the window borders and drop shadow, so external `ElevationShadow`
/// is skipped.
pub fn draw_modal_window(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    form_view: &ModalFormView,
    width: f32,
    height: f32,
) {
    let (origin_x, origin_y) = modal_window_origin();
    let rect = Rect::new(origin_x, origin_y, width, height);

    // Full modal window background fill with palette.surface_card (DWM provides drop shadow and frame).
    canvas.fill_rect(Bounds::from(rect), to_color(palette.surface_card, 1.0));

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
    .draw(canvas, fonts);

    match form_view {
        ModalFormView::NameEntry {
            text_field_view,
            buttons,
            error_text,
            ..
        } => {
            draw_modal_text_field(canvas, fonts, palette, text_field_view);
            if let Some(msg) = error_text {
                draw_modal_field_error(canvas, fonts, palette, text_field_view, msg);
            }
            for button in buttons {
                draw_modal_button(canvas, fonts, palette, button);
            }
        }
        ModalFormView::Confirm {
            body_lines,
            buttons,
            ..
        } => {
            draw_modal_body_lines(canvas, fonts, palette, &frame, body_lines, 1.0);
            for button in buttons {
                draw_modal_button(canvas, fonts, palette, button);
            }
        }
        ModalFormView::ShellPicker {
            prompt,
            shell_buttons,
            cancel_button,
            ..
        } => {
            draw_modal_body_lines(
                canvas,
                fonts,
                palette,
                &frame,
                std::slice::from_ref(prompt),
                1.0,
            );
            for button in shell_buttons {
                draw_modal_button(canvas, fonts, palette, button);
            }
            draw_modal_button(canvas, fonts, palette, cancel_button);
        }
        ModalFormView::TerminalSettings(view) => {
            draw_terminal_settings(canvas, fonts, palette, &frame, view, 1.0);
        }
    }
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
#[cfg_attr(target_os = "windows", allow(dead_code))]
pub(super) fn draw_modal(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    shadow: &ElevationShadow,
    rect: Rect,
    form_view: &ModalFormView,
    alpha: f32,
) {
    shadow.draw(canvas, rect);

    // `ModalFrame::CORNER_RADIUS_DIP` (12px) has no matching `Radius`
    // enum preset, so the background is filled directly rather than via
    // `RoundedRect`.
    canvas.fill_rounded_rect(
        Bounds::from(rect),
        ModalFrame::CORNER_RADIUS_DIP,
        &Paint::Solid(to_color(palette.surface_card, alpha)),
    );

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
    .draw(canvas, fonts);

    match form_view {
        ModalFormView::NameEntry {
            text_field_view,
            buttons,
            error_text,
            ..
        } => {
            draw_modal_text_field(canvas, fonts, palette, text_field_view);
            if let Some(msg) = error_text {
                draw_modal_field_error(canvas, fonts, palette, text_field_view, msg);
            }
            for button in buttons {
                draw_modal_button(canvas, fonts, palette, button);
            }
        }
        ModalFormView::Confirm {
            body_lines,
            buttons,
            ..
        } => {
            draw_modal_body_lines(canvas, fonts, palette, &frame, body_lines, alpha);
            for button in buttons {
                draw_modal_button(canvas, fonts, palette, button);
            }
        }
        ModalFormView::ShellPicker {
            prompt,
            shell_buttons,
            cancel_button,
            ..
        } => {
            draw_modal_body_lines(
                canvas,
                fonts,
                palette,
                &frame,
                std::slice::from_ref(prompt),
                alpha,
            );
            for button in shell_buttons {
                draw_modal_button(canvas, fonts, palette, button);
            }
            draw_modal_button(canvas, fonts, palette, cancel_button);
        }
        ModalFormView::TerminalSettings(view) => {
            draw_terminal_settings(canvas, fonts, palette, &frame, view, alpha);
        }
    }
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
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    view: &TextFieldView,
) {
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
    let metrics = BodyMdCaretMetrics(fonts);
    field.draw(canvas, fonts, palette, &metrics);
    if view.focused {
        FocusRing::new(view.rect, Radius::Sm).draw(canvas, palette);
    }
}

/// Draws a name-conflict validation message below the modal's text
/// field (Manual QA finding B7) so a disabled Create/Save button has a
/// visible reason rather than just silently refusing to enable.
pub(super) fn draw_modal_field_error(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    text_field_view: &TextFieldView,
    message: &str,
) {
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
    .draw(canvas, fonts);
}

/// Draws one modal footer button (spec §9.2 `ModalButton`) by rebuilding
/// a throwaway `noriba_gallery::primitives::ModalButton` from the
/// render-time `ButtonView` snapshot — mirrors `draw_modal_text_field`'s
/// approach. `ModalButton` has no `draw` of its own (Task 1 only gave it
/// `fill_color`/`text_color`/`hit_test`), so this composes `RoundedRect`
/// + `Text` directly instead.
pub(super) fn draw_modal_button(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    button: &ButtonView,
) {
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
    .draw(canvas);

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
    .draw(canvas, fonts);

    if btn.focused {
        FocusRing::new(btn.rect, Radius::Sm).draw(canvas, palette);
    }
}

/// Draws a confirm modal's body copy (spec §9.2), one `Text` per line
/// starting just below the frame's title, inside its `body_rect`.
pub(super) fn draw_modal_body_lines(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    frame: &ModalFrame,
    body_lines: &[String],
    alpha: f32,
) {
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
        .draw(canvas, fonts);
        y += line_h + 4.0;
    }
}
