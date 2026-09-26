//! Windows-only smoke test for DirectWrite measurement. Mirrors the shape
//! of `noriba-render/tests/device_smoke.rs`: it needs a real device, so it
//! cannot live in the crate's pure-data unit tests.

#![cfg(target_os = "windows")]

use noriba_gallery::text_layout::TextMeasure;
use noriba_gallery::tokens::TextStyle;
use noriba_gallery::ui_fonts::UiFonts;
use noriba_render::RenderBackend;
use noriba_render::d2d::D2dBackend;

fn loader() -> UiFonts {
    let backend = D2dBackend::new_offscreen(4, 4, 1.0).expect("D2dBackend::new_offscreen");
    UiFonts::new(backend.font_loader()).expect("UiFonts::new")
}

/// Widths (`f32::to_bits`) the removed legacy gallery font loader
/// reported at commit 30daf77 (the last commit that still had it) on the
/// development machine, for every style x text pair below. Layout (middle
/// elision, pill widths, hit rects) was computed with those widths before
/// the migration, so `UiFonts` must keep reproducing them bit for bit.
/// The fonts are bundled, so only the "字" fallback glyph depends on the
/// machine's installed CJK font.
const LEGACY_WIDTHS: [(TextStyle, [u32; 5]); 6] = [
    (
        TextStyle::BodyMd,
        [0x42a2020d, 0x428eb021, 0x401851ec, 0x432f4084, 0x41bcd4fe],
    ),
    (
        TextStyle::LabelSm,
        [0x42913332, 0x42533332, 0x40d33333, 0x4317cccd, 0x418ccccd],
    ),
    (
        TextStyle::LabelMd,
        [0x429e6666, 0x42666667, 0x40e66667, 0x43259997, 0x4199999a],
    ),
    (
        TextStyle::LabelLg,
        [0x42ab999a, 0x42799999, 0x40f9999a, 0x43336669, 0x41a66666],
    ),
    (
        TextStyle::HeadlineSm,
        [0x42d4d4fc, 0x42b87ffe, 0x40499999, 0x4367b6c8, 0x41fb9168],
    ),
    (
        TextStyle::CodeBody,
        [0x42ab999a, 0x42799999, 0x40f9999a, 0x43336669, 0x41a66666],
    ),
];

const LEGACY_TEXTS: [&str; 5] = [
    "New Project",
    "PROJECTS",
    " ",
    "Payment Webhook (:4242)",
    "字…",
];

#[test]
fn ui_fonts_measures_exactly_like_the_legacy_loader() {
    let ui = loader();
    for (style, widths) in LEGACY_WIDTHS {
        for (text, bits) in LEGACY_TEXTS.iter().zip(widths) {
            let got = ui.measure(style, text);
            assert_eq!(
                got.to_bits(),
                bits,
                "{style:?} {text:?}: got {got}, legacy {}",
                f32::from_bits(bits)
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
