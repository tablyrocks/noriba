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

enum BodyKind {
    Plain,
    OpenExternal,
}

pub(super) struct ProfilePickerEntrySample {
    pub(super) mnemonic: Option<char>,
    pub(super) label: String,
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
    /// OpenExternal: line 0 is prose, the target lines after it are drawn in
    /// the monospace code style (as `noriba_gui`'s `mono_from`).
    OpenExternal {
        lines: Vec<String>,
        buttons: [ShowcaseButton; 2],
    },
    ProfilePicker {
        prompt: String,
        items: Vec<ProfilePickerEntrySample>,
        cancel_button: ShowcaseButton,
        footer_text: String,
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

/// Cancel + a Primary `Open` (the OpenExternal confirmation; Cancel has focus).
pub(super) fn open_buttons() -> [ShowcaseButton; 2] {
    let mut buttons = confirm_buttons("Open", true);
    buttons[1].kind = ModalButtonKind::Primary;
    buttons
}

/// Draws one modal card: a per-entry caption above `rect`, then the
/// frame (shadow + rounded bg + title) and its body (name-entry field or
/// confirm lines) plus footer buttons, all at `alpha`.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_modal_showcase(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    shadow: &ElevationShadow,
    rect: Rect,
    label: &str,
    title: &str,
    alpha: f32,
    body: ModalBody,
) {
    Text::new(
        Rect::new(rect.x, rect.y - LABEL_HEIGHT, rect.width, LABEL_HEIGHT),
        label,
        TextStyle::LabelLg,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);

    shadow.draw(canvas, rect);

    // `ModalFrame::CORNER_RADIUS_DIP` (12px) has no matching `Radius`
    // preset, so the background is filled directly — same approach
    // `noriba_gui::widget_tree::draw::draw_modal` uses.
    canvas.fill_rounded_rect(
        Bounds {
            left: rect.x,
            top: rect.y,
            right: rect.right(),
            bottom: rect.bottom(),
        },
        ModalFrame::CORNER_RADIUS_DIP,
        &Paint::Solid(to_color(palette.surface, alpha)),
    );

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
    .draw(canvas, fonts);

    let body_rect = frame.body_rect();
    let btn_rects = frame.footer_button_rects(2);
    let body_kind = match &body {
        ModalBody::OpenExternal { .. } => BodyKind::OpenExternal,
        _ => BodyKind::Plain,
    };
    match body {
        ModalBody::NameEntry { mut field, buttons } => {
            field.rect = Rect::new(
                body_rect.x + ModalFrame::BODY_PADDING_DIP,
                body_rect.y + ModalFrame::BODY_PADDING_DIP,
                (body_rect.width - ModalFrame::BODY_PADDING_DIP * 2.0).max(0.0),
                32.0,
            );
            let metrics = BodyMdCaretMetrics(fonts);
            field.draw(canvas, fonts, palette, &metrics);
            if field.focused {
                FocusRing::new(field.rect, Radius::Sm).draw(canvas, palette);
            }
            draw_showcase_button(canvas, fonts, palette, &buttons[0], btn_rects[0]);
            draw_showcase_button(canvas, fonts, palette, &buttons[1], btn_rects[1]);
        }
        ModalBody::Confirm { lines, buttons } | ModalBody::OpenExternal { lines, buttons } => {
            let mono_from = matches!(body_kind, BodyKind::OpenExternal)
                .then_some(crate::target_wrap::OPEN_TARGET_FIRST_LINE);
            let line_h = TextStyle::BodyMd.line_height_px();
            let mut ly = body_rect.y + ModalFrame::BODY_PADDING_DIP;
            for (i, line) in lines.iter().enumerate() {
                let style = if mono_from.is_some_and(|m| i >= m) {
                    TextStyle::CodeBody
                } else {
                    TextStyle::BodyMd
                };
                Text::new(
                    Rect::new(
                        body_rect.x + ModalFrame::BODY_PADDING_DIP,
                        ly,
                        (body_rect.width - ModalFrame::BODY_PADDING_DIP * 2.0).max(0.0),
                        line_h,
                    ),
                    line.clone(),
                    style,
                    palette.on_surface,
                )
                .with_alpha(alpha)
                .draw(canvas, fonts);
                ly += line_h + 4.0;
            }
            draw_showcase_button(canvas, fonts, palette, &buttons[0], btn_rects[0]);
            draw_showcase_button(canvas, fonts, palette, &buttons[1], btn_rects[1]);
        }
        ModalBody::ProfilePicker {
            prompt,
            items,
            cancel_button,
            footer_text,
        } => {
            let line_h = TextStyle::BodyMd.line_height_px();
            Text::new(
                Rect::new(
                    body_rect.x + ModalFrame::BODY_PADDING_DIP,
                    body_rect.y + 4.0,
                    (body_rect.width - ModalFrame::BODY_PADDING_DIP * 2.0).max(0.0),
                    line_h,
                ),
                prompt,
                TextStyle::BodyMd,
                palette.on_surface,
            )
            .with_alpha(alpha)
            .draw(canvas, fonts);

            let pad = ModalFrame::BODY_PADDING_DIP;
            let btn_w = (body_rect.width - pad * 2.0).max(120.0);
            let btn_h = 34.0;
            let gap = 6.0;
            let start_y = body_rect.y + 4.0 + line_h + 8.0;

            for (idx, item) in items.iter().enumerate() {
                let rect = Rect::new(
                    body_rect.x + pad,
                    start_y + (idx as f32) * (btn_h + gap),
                    btn_w,
                    btn_h,
                );
                let label = if let Some(m) = item.mnemonic {
                    format!("{}. {}", m, item.label)
                } else {
                    item.label.clone()
                };
                let btn = ShowcaseButton {
                    label,
                    kind: ModalButtonKind::Primary,
                    enabled: true,
                    focused: item.focused,
                };
                draw_showcase_button(canvas, fonts, palette, &btn, rect);
            }

            let cancel_w = 96.0;
            let cancel_h = 32.0;
            let cancel_y = start_y + (items.len() as f32) * (btn_h + gap) + 8.0;
            let cancel_rect = Rect::new(
                body_rect.x + (body_rect.width - cancel_w) / 2.0,
                cancel_y,
                cancel_w,
                cancel_h,
            );
            draw_showcase_button(canvas, fonts, palette, &cancel_button, cancel_rect);

            let footer_rect = frame.footer_rect();
            Text::new(
                Rect::new(
                    footer_rect.x + pad,
                    footer_rect.y + (ModalFrame::FOOTER_HEIGHT_DIP - 20.0) / 2.0,
                    (footer_rect.width - pad * 2.0).max(0.0),
                    20.0,
                ),
                footer_text,
                TextStyle::BodySm,
                palette.on_surface_variant,
            )
            .with_alpha(alpha)
            .draw(canvas, fonts);
        }
    }
}

pub(super) fn draw_showcase_button(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    button: &ShowcaseButton,
    rect: Rect,
) {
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
            color: palette.primary,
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
