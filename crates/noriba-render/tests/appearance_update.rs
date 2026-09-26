#![cfg(target_os = "windows")]

use noriba_config::{FontConfig, RgbColor, ThemeConfig};
use noriba_render::d2d::D2dBackend;
use noriba_render::{GraphicsDevice, GridPainter, RenderBackend, enumerate_system_font_families};

#[test]
fn test_enumerate_system_font_families_returns_fonts() {
    let device = GraphicsDevice::new().expect("GraphicsDevice::new");
    let fonts = enumerate_system_font_families(&device).expect("enumerate_system_font_families");

    assert!(!fonts.is_empty(), "Font list should not be empty");

    // Standard Windows fonts should be present
    let has_standard_font = fonts
        .iter()
        .any(|f| f == "Segoe UI" || f == "Arial" || f == "Consolas" || f == "Calibri");
    assert!(
        has_standard_font,
        "Font list should contain at least one standard Windows font, got: {:?}",
        &fonts[..fonts.len().min(10)]
    );

    // Verify list is sorted case-insensitively and deduplicated
    for window in fonts.windows(2) {
        assert!(
            window[0].to_lowercase() <= window[1].to_lowercase(),
            "Fonts should be sorted: {} vs {}",
            window[0],
            window[1]
        );
        assert_ne!(
            window[0], window[1],
            "Fonts should be deduplicated: {}",
            window[0]
        );
    }
}

#[test]
fn test_update_appearance_changes_cell_size_and_theme() {
    let backend = D2dBackend::new_offscreen(16, 16, 1.0).expect("D2dBackend::new_offscreen");
    let fonts = backend.font_loader();
    let font_small = FontConfig {
        family: "Consolas".to_string(),
        size: 12.0,
    };
    let theme_initial = ThemeConfig::default();
    let mut painter =
        GridPainter::new(&*fonts, &font_small, &theme_initial, 1.0).expect("GridPainter::new");

    let (w1, h1) = painter.cell_size();

    let font_large = FontConfig {
        family: "Consolas".to_string(),
        size: 24.0,
    };
    let theme_new = ThemeConfig {
        default_bg: RgbColor(10, 20, 30),
        ..Default::default()
    };

    painter
        .update_appearance(&*fonts, &font_large, &theme_new)
        .expect("update_appearance");

    let (w2, h2) = painter.cell_size();
    assert!(
        w2 > w1,
        "Cell width should increase with larger font: {} > {}",
        w2,
        w1
    );
    assert!(
        h2 > h1,
        "Cell height should increase with larger font: {} > {}",
        h2,
        h1
    );

    let bg = painter.background();
    assert!((bg.r - 10.0 / 255.0).abs() < 1e-4);
    assert!((bg.g - 20.0 / 255.0).abs() < 1e-4);
    assert!((bg.b - 30.0 / 255.0).abs() < 1e-4);
}
