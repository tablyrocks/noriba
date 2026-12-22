//! The vendored Liberation Sans fonts are not the ones pdf.js ships: a pdf.js update that
//! copies its `standard_fonts/` over ours would bring back the GPL-2.0 1.07.4 files.

use std::path::Path;

fn read(name: &str) -> Vec<u8> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/pdfjs/standard_fonts");
    std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn liberation_license_is_the_ofl_not_the_gpl() {
    let text = String::from_utf8_lossy(&read("LICENSE_LIBERATION")).to_lowercase();
    assert!(text.contains("sil open font license"), "not the OFL");
    assert!(!text.contains("gnu general public license"), "GPL text");
}

#[test]
fn liberation_sans_fonts_are_version_2() {
    // The name table stores its Windows strings as UTF-16BE.
    let version: Vec<u8> = "Version 2."
        .encode_utf16()
        .flat_map(u16::to_be_bytes)
        .collect();
    for style in ["Regular", "Bold", "Italic", "BoldItalic"] {
        let name = format!("LiberationSans-{style}.ttf");
        let font = read(&name);
        assert!(
            font.windows(version.len()).any(|w| w == version),
            "{name} is not Liberation 2.x"
        );
    }
}
