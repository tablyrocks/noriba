#![cfg(target_os = "windows")]

use noriba_render::d2d::DWriteFontLoader;
use noriba_render::{
    FontDescriptor, FontError, FontLoader, FontSource, GraphicsDevice, TextEngine,
};

const JETBRAINS: &[u8] =
    include_bytes!("../../noriba-gallery/assets/JetBrainsMono-VariableFont_wght.ttf");

fn loader() -> (GraphicsDevice, DWriteFontLoader) {
    let device = GraphicsDevice::new().expect("device");
    let l = DWriteFontLoader::new(device.dwrite_factory()).expect("loader");
    (device, l)
}

#[test]
fn terminal_font_cell_size_matches_text_engine() {
    let (device, l) = loader();
    let h = l.terminal_font("Cascadia Mono", 14.0).expect("font");
    let m = l.metrics(h);
    let legacy = TextEngine::new(&device, "Cascadia Mono", 14.0, 1.0).expect("engine");
    assert_eq!((m.cell_width, m.cell_height), legacy.cell_size());
}

#[test]
fn terminal_font_with_missing_family_falls_back() {
    let (_d, l) = loader();
    let h = l
        .terminal_font("NoSuchFont-mac1b-xyz", 14.0)
        .expect("fallback must succeed");
    let m = l.metrics(h);
    assert!(m.cell_width > 0.0 && m.cell_height > 0.0 && m.ascent > 0.0);
}

#[test]
fn bundled_font_requires_registration_and_registers_once() {
    let (_d, l) = loader();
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
    let (_d, l) = loader();
    let h = l.terminal_font("Cascadia Mono", 14.0).unwrap();
    let one = l.measure(h, "a").unwrap();
    assert!(l.measure(h, "a ").unwrap() > one);
    assert!(l.measure(h, " ").unwrap() > 0.0);
}

#[test]
fn system_families_is_nonempty() {
    let (_d, l) = loader();
    assert!(!l.system_families().unwrap().is_empty());
}
