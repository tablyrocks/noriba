#![cfg(target_os = "windows")]

use noriba_render::d2d::{D2dBackend, DeviceKind};
use noriba_render::{Bounds, Color, HAlign, RenderBackend, RenderFrame, TextRun, VAlign};

#[test]
fn warp_device_draws_and_reads_back() {
    let mut backend = D2dBackend::new_offscreen_with_kind(4, 4, 1.0, DeviceKind::Warp)
        .expect("a WARP offscreen backend should build on Windows");
    assert_eq!(backend.test_device_kind(), DeviceKind::Warp);
    backend
        .test_device_removed_reason()
        .expect("a healthy WARP device is not removed");
    let mut frame = backend.begin_frame(1.0).expect("begin_frame");
    frame.canvas().clear(Color::rgba(1.0, 0.0, 0.0, 1.0));
    frame.end_frame().expect("end_frame");
    let pixels = backend.read_back().expect("read_back");
    let i = (4 + 1) * 4;
    assert_eq!(&pixels[i..i + 4], &[0, 0, 255, 255], "BGRA red at (1, 1)");
}

#[test]
fn d2d_backend_initializes_without_error() {
    let backend = D2dBackend::new_offscreen(16, 16, 1.0)
        .expect("D2dBackend::new_offscreen should succeed on Windows");
    assert_eq!(backend.size(), (16, 16));
    assert_eq!(backend.dpi_scale(), 1.0);
}

#[test]
fn draw_cluster_family_emoji_does_not_panic() {
    let mut backend = D2dBackend::new_offscreen(64, 64, 1.0)
        .expect("D2dBackend::new_offscreen should succeed on Windows");
    // The backend's loader is the `DWriteFontLoader`; a 16-DIP terminal
    // font must come back with a positive cell size.
    let loader = backend.font_loader();
    let font = loader
        .terminal_font("Segoe UI", 16.0)
        .expect("terminal_font should succeed on Windows");
    let cell = loader.metrics(font);
    assert!(cell.cell_width > 0.0 && cell.cell_height > 0.0);

    // Shaping multi-scalar clusters (ZWJ family, VS16 heart,
    // regional-indicator flag) must not panic and must leave no
    // deferred error.
    let mut frame = backend.begin_frame(1.0).expect("begin_frame");
    for (i, text) in ["👨\u{200D}👩\u{200D}👧", "❤\u{FE0F}", "🇯🇵"]
        .iter()
        .enumerate()
    {
        let top = i as f32 * 20.0;
        frame.canvas().draw_text(&TextRun {
            text,
            font,
            bounds: Bounds {
                left: 0.0,
                top,
                right: cell.cell_width * 2.0,
                bottom: top + cell.cell_height,
            },
            color: Color::rgba(1.0, 1.0, 1.0, 1.0),
            h_align: HAlign::Leading,
            v_align: VAlign::Top,
            wrap: true,
            clip: false,
            color_glyphs: true,
        });
    }
    frame
        .end_frame()
        .expect("end_frame should not report a deferred error");
}
