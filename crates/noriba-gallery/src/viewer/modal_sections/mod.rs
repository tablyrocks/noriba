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

use crate::fonts::LegacyFontLoader;
use crate::legacy::legacy_ctx;
use crate::primitives::{
    BodyMdFontMetrics, DrawError, ElevationShadow, FocusRing, InteractionState, ModalButton,
    ModalButtonKind, Rect, RoundedRect, StrokeSpec, Text, TextAlign, TextField,
};
use crate::tokens::{Palette, Radius, Rgb, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::viewer::sections::CANVAS_PAD_X;
use crate::widgets::ModalFrame;
use noriba_render::{Bounds, Canvas, Color, Paint};
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

mod showcase;
mod terminal_settings;
use showcase::{ModalBody, ShowcaseButton, confirm_buttons, draw_modal_showcase};
use terminal_settings::draw_terminal_settings_mockup;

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

pub fn draw_modals_page(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    elevation_shadows: &[ElevationShadow],
    canvas_width: f32,
    top_y: f32,
) {
    let _ = canvas_width;
    // Level2 matches noriba_gui::widget_tree::draw::draw_modal's own
    // shadow choice for the modal card.
    let shadow = &elevation_shadows[1];
    let mut y = top_y + 20.0;

    let ctx = legacy_ctx(canvas);
    // Every modal part still draws through the legacy D2D hatch.
    let fonts = fonts.legacy();
    let _ = Text::new(
        Rect::new(CANVAS_PAD_X, y, 800.0, 40.0),
        "Modals (Task 14)",
        TextStyle::HeadlineMd,
        palette.on_surface,
    )
    .draw(&ctx, fonts);
    y += 60.0;

    let col0 = CANVAS_PAD_X;
    let col1 = CANVAS_PAD_X + ModalFrame::DEFAULT_WIDTH_DIP + MODAL_GAP_X;

    // ── Row 1: NameEntry ──
    y += LABEL_HEIGHT;
    {
        let mut field = TextField::new(Rect::new(0.0, 0.0, 0.0, 0.0), "");
        field.focused = true;
        let _ = draw_modal_showcase(
            canvas,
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
        );
    }
    {
        let mut field = TextField::new(Rect::new(0.0, 0.0, 0.0, 0.0), "my-project");
        field.focused = true;
        let _ = draw_modal_showcase(
            canvas,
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
        );
    }
    y += 180.0 + ROW_GAP;

    // ── Row 2: Delete Project confirms ──
    y += LABEL_HEIGHT;
    let _ = draw_modal_showcase(
        canvas,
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
    );
    let _ = draw_modal_showcase(
        canvas,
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
    );
    y += 220.0 + ROW_GAP;

    // ── Row 3: Close Terminal / Exit App confirms ──
    y += LABEL_HEIGHT;
    let _ = draw_modal_showcase(
        canvas,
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
    );
    let _ = draw_modal_showcase(
        canvas,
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
    );
    y += 200.0 + ROW_GAP;

    // ── Row 4/5: animation alpha samples (Opening / Idle / Closing) ──
    // Reuses the ExitApp form's content — only `alpha` changes — since
    // the animation drives the whole frame's opacity regardless of which
    // form is open.
    y += LABEL_HEIGHT;
    let _ = draw_modal_showcase(
        canvas,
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
    );
    let _ = draw_modal_showcase(
        canvas,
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
    );
    y += 200.0 + ROW_GAP;

    y += LABEL_HEIGHT;
    let _ = draw_modal_showcase(
        canvas,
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
    );
    y += 200.0 + ROW_GAP;

    // ── Row 6: Terminal Settings Modal (v0.4.0) ──
    y += LABEL_HEIGHT;
    let _ = draw_terminal_settings_mockup(
        canvas,
        fonts,
        palette,
        shadow,
        Rect::new(col0, y, 540.0, 520.0),
        "Terminal Settings Modal (v0.4.0)",
    );
}

fn to_color(rgb: Rgb, alpha: f32) -> Color {
    let [r, g, b, a] = rgb.to_rgba_f32(alpha);
    Color { r, g, b, a }
}

#[cfg(test)]
mod tests;
