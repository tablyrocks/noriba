//! Windows-only smoke test for DirectWrite measurement. Mirrors the shape
//! of `noriba-render/tests/device_smoke.rs`: it needs a real device, so it
//! cannot live in the crate's pure-data unit tests.

#![cfg(target_os = "windows")]

use noriba_gallery::fonts::FontLoader;
use noriba_gallery::text_layout::TextMeasure;
use noriba_gallery::tokens::TextStyle;
use noriba_render::GraphicsDevice;

fn loader() -> FontLoader {
    let device = GraphicsDevice::new().expect("GraphicsDevice::new");
    FontLoader::new(device.dwrite_factory()).expect("FontLoader::new")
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
