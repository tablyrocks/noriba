//! Windows-only: the widest wrapped lines of the OpenExternal confirmation,
//! measured with the real monospace font (DirectWrite), fit the modal body
//! so `Text` never middle-elides part of the target.

#![cfg(target_os = "windows")]

use noriba_gallery::target_wrap::{TARGET_LINE_CELLS, wrap_modal_target};
use noriba_gallery::text_layout::TextMeasure;
use noriba_gallery::tokens::TextStyle;
use noriba_gallery::ui_fonts::UiFonts;
use noriba_gallery::widgets::ModalFrame;
use noriba_render::RenderBackend;
use noriba_render::d2d::D2dBackend;

fn fonts() -> UiFonts {
    let backend = D2dBackend::new_offscreen(4, 4, 1.0).expect("D2dBackend::new_offscreen");
    UiFonts::new(backend.font_loader()).expect("UiFonts::new")
}

#[test]
fn the_widest_target_lines_fit_the_modal_body_in_the_real_mono_font() {
    let fonts = fonts();
    let body = ModalFrame::DEFAULT_WIDTH_DIP - ModalFrame::BODY_PADDING_DIP * 2.0;
    let samples = [
        "W".repeat(TARGET_LINE_CELLS * 3),
        "M%@".repeat(TARGET_LINE_CELLS),
        format!("https://example.com/{}", "W%M/".repeat(60)),
        "日本語のパス/".repeat(30),
        "a".repeat(TARGET_LINE_CELLS * 3),
    ];
    for sample in &samples {
        for line in wrap_modal_target(sample) {
            let w = fonts.measure(TextStyle::CodeBody, &line);
            assert!(w <= body, "{line:?} is {w} DIP > body {body}");
        }
    }
}

#[test]
fn every_intro_line_fits_the_modal_body_in_the_real_ui_font() {
    use noriba_gallery::target_wrap::{OpenTarget, open_intro};
    let fonts = fonts();
    let body = ModalFrame::DEFAULT_WIDTH_DIP - ModalFrame::BODY_PADDING_DIP * 2.0;
    for target in [
        OpenTarget::Url,
        OpenTarget::Folder,
        OpenTarget::File,
        OpenTarget::NoribaBrowser,
    ] {
        for is_macos in [false, true] {
            let line = open_intro(target, is_macos);
            let w = fonts.measure(TextStyle::BodyMd, line);
            assert!(w <= body, "{line:?} is {w} DIP > body {body}");
        }
    }
}
