#![cfg(target_os = "windows")]

use noriba_render::d2d::DWriteFontLoader;
use noriba_render::{FontDescriptor, FontError, FontLoader, FontSource};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory,
};

const JETBRAINS: &[u8] =
    include_bytes!("../../noriba-gallery/assets/JetBrainsMono-VariableFont_wght.ttf");

fn loader() -> DWriteFontLoader {
    // SAFETY: plain DirectWrite factory creation; no pointers involved.
    let factory: IDWriteFactory =
        unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }.expect("DWriteCreateFactory");
    DWriteFontLoader::new(&factory).expect("loader")
}

/// `(cell_width, cell_height)` the removed `TextEngine::new(&device,
/// "Cascadia Mono", 14.0, 1.0).cell_size()` reported at commit 30daf77
/// (the last commit that still had it) on the development machine. Like
/// `grid_golden.rs`, this depends on the installed Cascadia Mono build.
const TEXT_ENGINE_CASCADIA_MONO_14: (f32, f32) = (8.203125, 16.269531);

#[test]
fn terminal_font_cell_size_matches_text_engine() {
    let l = loader();
    let h = l.terminal_font("Cascadia Mono", 14.0).expect("font");
    let m = l.metrics(h);
    assert_eq!(
        (m.cell_width.to_bits(), m.cell_height.to_bits()),
        (
            TEXT_ENGINE_CASCADIA_MONO_14.0.to_bits(),
            TEXT_ENGINE_CASCADIA_MONO_14.1.to_bits()
        )
    );
}

#[test]
fn terminal_font_with_missing_family_falls_back() {
    let l = loader();
    let h = l
        .terminal_font("NoSuchFont-mac1b-xyz", 14.0)
        .expect("fallback must succeed");
    let m = l.metrics(h);
    assert!(m.cell_width > 0.0 && m.cell_height > 0.0 && m.ascent > 0.0);
}

#[test]
fn bundled_font_requires_registration_and_registers_once() {
    let l = loader();
    let d = FontDescriptor {
        source: FontSource::Bundled("JetBrains Mono"),
        weight: 400,
        size_dip: 16.0,
    };
    assert!(matches!(l.font(&d), Err(FontError::Missing(_))));
    l.register_bundled(&[JETBRAINS]).expect("register");
    assert!(matches!(
        l.register_bundled(&[JETBRAINS]),
        Err(FontError::AlreadyRegistered)
    ));
    let h = l.font(&d).expect("bundled font");
    assert_eq!(l.font(&d).unwrap(), h, "descriptor is interned");
    let m = l.metrics(h);
    assert!(m.cell_height >= m.ascent + m.descent - 0.01);
}

#[test]
fn measure_includes_trailing_whitespace() {
    let l = loader();
    let h = l.terminal_font("Cascadia Mono", 14.0).unwrap();
    let one = l.measure(h, "a").unwrap();
    assert!(l.measure(h, "a ").unwrap() > one);
    assert!(l.measure(h, " ").unwrap() > 0.0);
}

#[test]
fn system_families_is_nonempty() {
    let l = loader();
    assert!(!l.system_families().unwrap().is_empty());
}
