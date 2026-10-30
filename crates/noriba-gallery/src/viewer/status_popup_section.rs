//! The #144 tray status popup on the Widgets page: one popup with all three sections (a row
//! hovered, one selected) and the empty `All quiet` one beside it. Kept apart from
//! `widget_sections` to keep that file under the size limit.

use crate::tokens::Palette;
use crate::ui_fonts::UiFonts;
use crate::viewer::sections::{CANVAS_PAD_X, CAPTION_HEIGHT, SECTION_GAP, draw_caption};
use crate::widgets::status_popup::{
    POPUP_WIDTH_DIP, PopupInteraction, PopupItem, PopupMark, StatusPopup, StatusPopupRow,
    StatusPopupSection,
};
use crate::widgets::{BadgeKind, StatusDot};
use noriba_render::{Affine, Canvas};

/// Room for the tallest sample (the full popup is about 390 DIP tall).
const SAMPLE_H: f32 = 420.0;
const SAMPLE_GAP: f32 = 24.0;

/// The height of the section (the page height is hand-maintained from it).
pub const HEIGHT: f32 = CAPTION_HEIGHT + SAMPLE_H + SECTION_GAP;

fn row(
    mark: PopupMark,
    title: &str,
    host: Option<&str>,
    detail: Option<&str>,
    age: Option<&str>,
) -> StatusPopupRow {
    StatusPopupRow {
        mark,
        title: title.to_string(),
        host: host.map(str::to_string),
        detail: detail.map(str::to_string),
        age: age.map(str::to_string),
    }
}

/// A popup with the three sections the tray shows.
pub fn sample_popup() -> StatusPopup {
    StatusPopup {
        sections: vec![
            StatusPopupSection {
                header: "Waiting · 2".into(),
                rows: vec![
                    row(
                        PopupMark::Dot(StatusDot::Waiting),
                        "noriba / claude",
                        None,
                        Some("Allow Bash: cargo test --workspace ?"),
                        Some("12m"),
                    ),
                    row(
                        PopupMark::Dot(StatusDot::Waiting),
                        "noriba / mac",
                        Some("penkichi"),
                        Some("Which branch should I merge?"),
                        Some("3m"),
                    ),
                ],
            },
            StatusPopupSection {
                header: "Agent working · 2".into(),
                rows: vec![
                    row(
                        PopupMark::Dot(StatusDot::Running),
                        "remap / codex",
                        None,
                        None,
                        None,
                    ),
                    row(
                        PopupMark::Dot(StatusDot::Running),
                        "noriba / build",
                        None,
                        None,
                        None,
                    ),
                ],
            },
            StatusPopupSection {
                header: "Other · 2".into(),
                rows: vec![
                    row(
                        PopupMark::Badge(BadgeKind::Dead),
                        "blog / shell",
                        None,
                        None,
                        None,
                    ),
                    row(
                        PopupMark::Dot(StatusDot::Process),
                        "noriba / dev server",
                        None,
                        None,
                        None,
                    ),
                ],
            },
        ],
    }
}

/// Draws the section and returns the height it used.
pub fn draw_status_popup_section(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    top_y: f32,
) -> f32 {
    draw_caption(
        canvas,
        fonts,
        palette,
        top_y,
        "StatusPopup v0.5.28 — three sections (row 2 hovered, row 1 selected) | All quiet",
    );
    let y = top_y + CAPTION_HEIGHT;
    let popup = sample_popup();
    let ui = PopupInteraction {
        hover: Some(PopupItem::Row(1)),
        selected: Some(PopupItem::Row(0)),
        scroll: 0.0,
    };
    draw_at(canvas, fonts, palette, &popup, &ui, (CANVAS_PAD_X, y));
    let quiet_x = CANVAS_PAD_X + POPUP_WIDTH_DIP + SAMPLE_GAP;
    draw_at(
        canvas,
        fonts,
        palette,
        &StatusPopup::default(),
        &PopupInteraction::default(),
        (quiet_x, y),
    );
    HEIGHT
}

/// Draw `popup` with its top-left corner at `origin` (the widget draws from (0, 0)).
fn draw_at(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    popup: &StatusPopup,
    ui: &PopupInteraction,
    origin: (f32, f32),
) {
    let saved = canvas.transform();
    canvas.set_transform(Affine::scale_translate(1.0, origin.0, origin.1).then(&saved));
    popup.draw(
        canvas,
        fonts,
        palette,
        (POPUP_WIDTH_DIP, popup.content_height()),
        ui,
    );
    canvas.set_transform(saved);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_fits_its_reserved_height() {
        assert!(sample_popup().content_height() <= SAMPLE_H);
    }
}
