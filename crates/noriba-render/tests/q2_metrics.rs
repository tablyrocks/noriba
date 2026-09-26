#![cfg(target_os = "windows")]

use noriba_render::d2d::D2dBackend;
use noriba_render::{FontDescriptor, FontSource, RenderBackend};

const JETBRAINS: &[u8] =
    include_bytes!("../../noriba-gallery/assets/JetBrainsMono-VariableFont_wght.ttf");

#[test]
fn q2_directwrite_metrics() {
    let backend = D2dBackend::new_offscreen(4, 4, 1.0).unwrap();
    let fonts = backend.font_loader();
    fonts.register_bundled(&[JETBRAINS]).unwrap();
    let jb = fonts
        .font(&FontDescriptor {
            source: FontSource::Bundled("JetBrains Mono"),
            weight: 400,
            size_dip: 16.0,
        })
        .unwrap();
    let cascadia = fonts.terminal_font("Cascadia Mono", 16.0).unwrap();
    for (name, h) in [
        ("JetBrains Mono 16 (bundled)", jb),
        ("Cascadia Mono 16 (terminal)", cascadia),
    ] {
        let m = fonts.metrics(h);
        println!(
            "Q2 {name}: ascent={:.3} descent={:.3} line_gap={:.3} baseline={:.3} cell_width={:.3} cell_height={:.3}",
            m.ascent, m.descent, m.line_gap, m.baseline, m.cell_width, m.cell_height
        );
        assert!(m.ascent > 0.0 && m.descent > 0.0 && m.cell_width > 0.0);
        assert!(m.cell_height >= m.ascent + m.descent - 0.01);
    }
}
