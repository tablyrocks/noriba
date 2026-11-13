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
    /// The noriba-browser link confirmation (#169): the intro, the
    /// destination host as a headline (subdomain dim, registrable domain
    /// emphasized, punycode as is), then the full URL dim in mono.
    OpenBrowser {
        intro: String,
        host: Vec<(String, String)>,
        url_lines: Vec<String>,
        buttons: [ShowcaseButton; 2],
    },
    /// A page's alert / confirm / prompt (#169): the message, an optional
    /// prompt field, an optional `Stop dialogs from this page` row, and one
    /// or two footer buttons.
    Dialog {
        message: String,
        field: Option<TextField>,
        stop_label: Option<&'static str>,
        buttons: Vec<ShowcaseButton>,
    },
}

/// Cancel (Secondary) + a Primary action, Cancel focused: a confirmation
/// that does something other than delete.
pub(super) fn primary_buttons(cancel: &str, action: &str) -> [ShowcaseButton; 2] {
    let mut buttons = confirm_buttons(action, true);
    buttons[0].label = cancel.into();
    buttons[1].kind = ModalButtonKind::Primary;
    buttons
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
    let button_count = match &body {
        ModalBody::Dialog { buttons, .. } => buttons.len(),
        _ => 2,
    };
    let btn_rects = frame.footer_button_rects(button_count);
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
        ModalBody::OpenBrowser {
            intro,
            host,
            url_lines,
            buttons,
        } => {
            let x = body_rect.x + ModalFrame::BODY_PADDING_DIP;
            let w = (body_rect.width - ModalFrame::BODY_PADDING_DIP * 2.0).max(0.0);
            let mut ly = body_rect.y + ModalFrame::BODY_PADDING_DIP;
            let line_h = TextStyle::BodyMd.line_height_px();
            Text::new(
                Rect::new(x, ly, w, line_h),
                intro,
                TextStyle::BodyMd,
                palette.on_surface,
            )
            .with_alpha(alpha)
            .draw(canvas, fonts);
            ly += line_h + 4.0;
            // The host headline: wrapped over as many lines as it needs, never
            // elided (the same lines the app draws).
            let host_style = TextStyle::HeadlineSm;
            let measure = |t: &str| fonts.measure(host_style, t);
            let host_h = host_style.line_height_px();
            for (dim, strong) in &host {
                let mut hx = x;
                for (piece, color) in [(dim, palette.outline), (strong, palette.on_surface)] {
                    if piece.is_empty() {
                        continue;
                    }
                    let pw = measure(piece) + 1.0;
                    // Clipped to the body: a line never runs past the modal.
                    let clipped = pw.min((x + w - hx).max(0.0));
                    Text::new(
                        Rect::new(hx, ly, clipped, host_h),
                        piece.clone(),
                        host_style,
                        color,
                    )
                    .with_truncate(TruncateMode::None)
                    .with_alpha(alpha)
                    .draw(canvas, fonts);
                    hx += pw - 1.0;
                }
                ly += host_h;
            }
            ly += 8.0;
            let mono_h = TextStyle::CodeBody.line_height_px();
            for line in &url_lines {
                Text::new(
                    Rect::new(x, ly, w, mono_h),
                    line.clone(),
                    TextStyle::CodeBody,
                    palette.on_surface_variant,
                )
                .with_alpha(alpha)
                .draw(canvas, fonts);
                ly += mono_h + 4.0;
            }
            draw_showcase_button(canvas, fonts, palette, &buttons[0], btn_rects[0]);
            draw_showcase_button(canvas, fonts, palette, &buttons[1], btn_rects[1]);
        }
        ModalBody::Dialog {
            message,
            field,
            stop_label,
            buttons,
        } => {
            let line_h = TextStyle::BodyMd.line_height_px();
            let x = body_rect.x + ModalFrame::BODY_PADDING_DIP;
            let w = (body_rect.width - ModalFrame::BODY_PADDING_DIP * 2.0).max(0.0);
            let mut ly = body_rect.y + ModalFrame::BODY_PADDING_DIP;
            Text::new(
                Rect::new(x, ly, w, line_h),
                message,
                TextStyle::BodyMd,
                palette.on_surface,
            )
            .with_alpha(alpha)
            .draw(canvas, fonts);
            ly += line_h + 8.0;
            if let Some(mut field) = field {
                field.rect = Rect::new(x, ly, w, 32.0);
                let metrics = BodyMdCaretMetrics(fonts);
                field.draw(canvas, fonts, palette, &metrics);
                if field.focused {
                    FocusRing::new(field.rect, Radius::Sm).draw(canvas, palette);
                }
            }
            if let Some(label) = stop_label {
                let box_px = 16.0;
                let row_y = body_rect.bottom() - ModalFrame::BODY_PADDING_DIP - box_px;
                RoundedRect {
                    rect: Rect::new(x, row_y, box_px, box_px),
                    radius: Radius::Sm,
                    fill: None,
                    stroke: Some(StrokeSpec {
                        color: palette.outline,
                        alpha,
                        width_px: 1.5,
                    }),
                }
                .draw(canvas);
                let lh = TextStyle::LabelMd.line_height_px();
                Text::new(
                    Rect::new(
                        x + box_px + 8.0,
                        row_y + (box_px - lh) / 2.0,
                        w - box_px - 8.0,
                        lh,
                    ),
                    label,
                    TextStyle::LabelMd,
                    palette.on_surface_variant,
                )
                .with_alpha(alpha)
                .draw(canvas, fonts);
            }
            for (button, rect) in buttons.iter().zip(&btn_rects) {
                draw_showcase_button(canvas, fonts, palette, button, *rect);
            }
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
