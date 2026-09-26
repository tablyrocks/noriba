//! Windows-only smoke test for DirectWrite measurement. Mirrors the shape
//! of `noriba-render/tests/device_smoke.rs`: it needs a real device, so it
//! cannot live in the crate's pure-data unit tests.

#![cfg(target_os = "windows")]

use std::rc::Rc;

use noriba_gallery::fonts::LegacyFontLoader;
use noriba_gallery::text_layout::TextMeasure;
use noriba_gallery::tokens::TextStyle;
use noriba_gallery::ui_fonts::UiFonts;
use noriba_render::GraphicsDevice;
use noriba_render::d2d::DWriteFontLoader;

fn loader() -> UiFonts {
    let device = GraphicsDevice::new().expect("GraphicsDevice::new");
    let dwrite = DWriteFontLoader::new(device.dwrite_factory()).expect("DWriteFontLoader::new");
    UiFonts::new(Rc::new(dwrite)).expect("UiFonts::new")
}

/// Layout (middle elision, pill widths, hit rects) mixes both loaders
/// while primitives still draw through `LegacyFontLoader`, so the two must
/// agree bit for bit.
#[test]
fn ui_fonts_measures_exactly_like_the_legacy_loader() {
    let device = GraphicsDevice::new().expect("GraphicsDevice::new");
    let dwrite = DWriteFontLoader::new(device.dwrite_factory()).expect("DWriteFontLoader::new");
    let ui = UiFonts::new(Rc::new(dwrite)).expect("UiFonts::new");
    let legacy = LegacyFontLoader::new(device.dwrite_factory()).expect("LegacyFontLoader::new");
    for style in [
        TextStyle::BodyMd,
        TextStyle::LabelSm,
        TextStyle::LabelMd,
        TextStyle::LabelLg,
        TextStyle::HeadlineSm,
        TextStyle::CodeBody,
    ] {
        for text in [
            "New Project",
            "PROJECTS",
            " ",
            "Payment Webhook (:4242)",
            "字…",
        ] {
            assert_eq!(
                ui.measure(style, text).to_bits(),
                legacy.measure(style, text).to_bits(),
                "{style:?} {text:?}"
            );
        }
    }
}

#[test]
fn empty_text_measures_zero() {
    let fonts = loader();
    assert_eq!(fonts.measure(TextStyle::BodyMd, ""), 0.0);
}

#[test]
fn measuring_twice_returns_the_same_width() {
    // Guards the cache: a hit must not change the answer.
    let fonts = loader();
    let first = fonts.measure(TextStyle::BodyMd, "New Project");
    let second = fonts.measure(TextStyle::BodyMd, "New Project");
    assert_eq!(first, second);
    assert!(first > 0.0);
}

#[test]
fn longer_text_is_wider() {
    let fonts = loader();
    let short = fonts.measure(TextStyle::BodyMd, "PS5");
    let long = fonts.measure(TextStyle::BodyMd, "Payment Webhook (:4242)");
    assert!(long > short, "short {short}, long {long}");
}

#[test]
fn monospace_ignores_glyph_shape_and_proportional_does_not() {
    // A per-family average-advance ratio could not express this, and it
    // is the reason this measurement layer exists.
    let fonts = loader();

    let mono_wide = fonts.measure(TextStyle::LabelMd, "MMM");
    let mono_narrow = fonts.measure(TextStyle::LabelMd, "iii");
    assert_eq!(
        mono_wide, mono_narrow,
        "JetBrains Mono must advance identically for every glyph"
    );

    let sans_wide = fonts.measure(TextStyle::BodyMd, "MMM");
    let sans_narrow = fonts.measure(TextStyle::BodyMd, "iii");
    assert!(
        sans_wide > sans_narrow,
        "Plus Jakarta Sans must not: MMM {sans_wide}, iii {sans_narrow}"
    );
}
