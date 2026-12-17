//! `D2dBackend` / `D2dFrame` / `D2dCanvas` behavior (Task 7): exact
//! read-back colors, brush-cache flush, clip-stack unwinding, deferred
//! errors, shadow dedupe, partial-frame fallback and DPI retargeting.

#![cfg(target_os = "windows")]

use noriba_render::d2d::D2dBackend;
use noriba_render::{
    Bounds, ClipShape, Color, Point, RenderBackend, RenderFrame, ShadowFactory, ShadowLayerSpec,
    ShadowSpec,
};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, RegisterClassExW, WINDOW_EX_STYLE, WNDCLASSEXW, WS_POPUP,
};
use windows::core::{HSTRING, PCWSTR};

fn px(buf: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * w + x) * 4) as usize;
    [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
}

/// Same shim as `frame_guard.rs`: `DefWindowProcW` is not an
/// `extern "system"` fn pointer in windows-rs.
unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: calling DefWindowProcW with the parameters we were passed.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// A never-shown WS_POPUP window (copied from `frame_guard.rs`):
/// DirectComposition needs a real HWND, not a message-only window.
fn hidden_window() -> HWND {
    // SAFETY: FFI calls to Windows APIs with correct parameters and sizes.
    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None).expect("GetModuleHandleW").into();
        let class_name = HSTRING::from("NoribaRenderD2dBackendTest");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        // A second RegisterClassExW for the same name returns 0; the class
        // from the first call is still valid.
        RegisterClassExW(&wc);
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class_name.as_ptr()),
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            64,
            64,
            None,
            None,
            Some(hinstance),
            None,
        )
        .expect("CreateWindowExW")
    }
}

#[test]
fn fill_rect_reads_back_exact_color() {
    let mut b = D2dBackend::new_offscreen(16, 16, 1.0).unwrap();
    let mut f = b.begin_frame(1.0).unwrap();
    f.canvas().clear(Color::rgba(0.0, 0.0, 0.0, 1.0));
    f.canvas().fill_rect(
        Bounds::new(0.0, 0.0, 8.0, 16.0),
        Color::rgba(0.0, 1.0, 0.0, 1.0),
    );
    f.end_frame().unwrap();
    let buf = b.read_back().unwrap();
    assert_eq!(px(&buf, 16, 2, 2), [0, 255, 0, 255]);
    assert_eq!(px(&buf, 16, 12, 2), [0, 0, 0, 255]);
}

#[test]
fn d2d_canvas_draws_1500_distinct_colors_correctly() {
    let mut b = D2dBackend::new_offscreen(1500, 1, 1.0).unwrap();
    let mut f = b.begin_frame(1.0).unwrap();
    for i in 0..1500u32 {
        let c = Color::from_rgb8((i % 256) as u8, (i / 256) as u8, 7);
        f.canvas()
            .fill_rect(Bounds::new(i as f32, 0.0, i as f32 + 1.0, 1.0), c);
    }
    f.end_frame().unwrap();
    let buf = b.read_back().unwrap();
    for i in [0u32, 1023, 1024, 1025, 1499] {
        assert_eq!(
            px(&buf, 1500, i, 0),
            [7, (i / 256) as u8, (i % 256) as u8, 255],
            "column {i}"
        );
    }
}

#[test]
fn unbalanced_push_is_unwound_and_next_frame_renders() {
    let mut b = D2dBackend::new_offscreen(8, 8, 1.0).unwrap();
    let mut f = b.begin_frame(1.0).unwrap();
    f.canvas().push_clip(ClipShape::Rect {
        bounds: Bounds::new(0.0, 0.0, 4.0, 4.0),
        antialiased: true,
    });
    f.canvas().push_clip(ClipShape::BottomRounded {
        bounds: Bounds::new(0.0, 0.0, 4.0, 4.0),
        radius: 2.0,
    });
    f.end_frame()
        .expect("leftover clips are unwound, not an error");
    let mut f = b.begin_frame(1.0).unwrap();
    f.canvas().clear(Color::rgba(1.0, 0.0, 0.0, 1.0));
    f.end_frame().unwrap();
    assert_eq!(px(&b.read_back().unwrap(), 8, 7, 7), [0, 0, 255, 255]);
}

#[test]
fn pop_without_push_is_a_deferred_error_and_does_not_present() {
    let mut b = D2dBackend::new_offscreen(8, 8, 1.0).unwrap();
    let mut f = b.begin_frame(1.0).unwrap();
    f.canvas().pop_clip();
    assert!(f.end_frame().is_err());
    assert_eq!(b.present_count(), 0);
}

#[test]
fn degenerate_ops_are_harmless() {
    let mut b = D2dBackend::new_offscreen(8, 8, 1.0).unwrap();
    let fonts = b.font_loader();
    let font = fonts.terminal_font("Cascadia Mono", 12.0).unwrap();
    let mut f = b.begin_frame(1.0).unwrap();
    let c = f.canvas();
    c.fill_rect(Bounds::new(4.0, 4.0, 4.0, 4.0), Color::TRANSPARENT);
    c.fill_rect(Bounds::new(4.0, 4.0, 2.0, 2.0), Color::TRANSPARENT);
    c.stroke_rounded_rect(Bounds::default(), 0.0, Color::TRANSPARENT, 1.0);
    c.draw_text(&noriba_render::TextRun {
        text: "",
        font,
        bounds: Bounds::default(),
        color: Color::TRANSPARENT,
        h_align: noriba_render::HAlign::Leading,
        v_align: noriba_render::VAlign::Top,
        wrap: false,
        clip: true,
        color_glyphs: true,
    });
    f.end_frame().expect("degenerate ops record no error");
}

#[test]
fn create_shadow_dedupes_identical_specs() {
    let mut b = D2dBackend::new_offscreen(8, 8, 1.0).unwrap();
    let spec = ShadowSpec {
        layers: vec![ShadowLayerSpec {
            color: Color::rgba(0.0, 0.0, 0.0, 0.2),
            offset: Point::new(0.0, 2.0),
            blur_radius: 8.0,
            spread: 0.0,
        }],
        corner_radius: 20.0,
    };
    let a = b.create_shadow(&spec).unwrap();
    assert_eq!(b.create_shadow(&spec).unwrap(), a);
}

#[test]
fn begin_partial_frame_matches_full_frame() {
    let draw = |partial: bool| {
        let mut b = D2dBackend::new_offscreen(16, 16, 1.0).unwrap();
        let mut f = if partial {
            b.begin_partial_frame(1.0, noriba_render::Rect::new(0.0, 0.0, 4.0, 4.0))
                .unwrap()
        } else {
            b.begin_frame(1.0).unwrap()
        };
        f.canvas().clear(Color::rgba(0.2, 0.4, 0.6, 1.0));
        f.canvas().fill_rect(
            Bounds::new(2.0, 2.0, 14.0, 14.0),
            Color::rgba(1.0, 1.0, 1.0, 1.0),
        );
        f.end_frame().unwrap();
        b.read_back().unwrap()
    };
    assert_eq!(draw(true), draw(false));
}

#[test]
fn begin_frame_applies_scale_change_once() {
    let hwnd = hidden_window();
    let mut b = D2dBackend::new(hwnd, 64, 64, 1.0).unwrap();

    let f = b.begin_frame(1.5).unwrap();
    let first = f.end_frame();
    assert!(first.is_ok(), "first frame: {first:?}");
    assert_eq!(b.dpi_scale(), 1.5);
    assert_eq!(b.present_count(), 1);

    let f = b.begin_frame(1.5).unwrap();
    let second = f.end_frame();
    assert!(second.is_ok(), "second frame: {second:?}");
    assert_eq!(b.dpi_scale(), 1.5);
    assert_eq!(b.present_count(), 2);
}

#[test]
fn render_offscreen_returns_pixels_and_restores_target() {
    let mut b = D2dBackend::new_offscreen(8, 8, 1.0).unwrap();
    let (pixels, _median) = b
        .render_offscreen(4, 4, 1.0, |c| {
            c.clear(Color::rgba(0.0, 1.0, 0.0, 1.0));
        })
        .unwrap();
    assert_eq!(pixels.len(), 4 * 4 * 4);
    assert_eq!(px(&pixels, 4, 3, 3), [0, 255, 0, 255]);

    // The backend's own target is back in place afterwards.
    let mut f = b.begin_frame(1.0).unwrap();
    f.canvas().clear(Color::rgba(1.0, 0.0, 0.0, 1.0));
    f.end_frame().unwrap();
    assert_eq!(px(&b.read_back().unwrap(), 8, 7, 7), [0, 0, 255, 255]);
}

#[test]
fn draw_shadow_with_unknown_id_is_a_deferred_error() {
    let mut b = D2dBackend::new_offscreen(8, 8, 1.0).unwrap();
    let mut f = b.begin_frame(1.0).unwrap();
    f.canvas()
        .draw_shadow(noriba_render::ShadowId(42), Bounds::new(0.0, 0.0, 4.0, 4.0));
    assert!(f.end_frame().is_err());
}

fn shadow_spec(blur: f32, radius: f32) -> ShadowSpec {
    ShadowSpec {
        layers: vec![ShadowLayerSpec {
            color: Color::rgba(0.0, 0.0, 0.0, 0.5),
            offset: Point::new(0.0, 2.0),
            blur_radius: blur,
            spread: 0.0,
        }],
        corner_radius: radius,
    }
}

/// One frame with both shadows over white; returns the pixels.
fn draw_two_shadows(
    b: &mut D2dBackend,
    a: noriba_render::ShadowId,
    s: noriba_render::ShadowId,
) -> Vec<u8> {
    let mut f = b.begin_frame(1.0).unwrap();
    f.canvas().clear(Color::rgba(1.0, 1.0, 1.0, 1.0));
    f.canvas().draw_shadow(a, Bounds::new(8.0, 8.0, 28.0, 28.0));
    f.canvas()
        .draw_shadow(s, Bounds::new(36.0, 36.0, 56.0, 56.0));
    f.end_frame().unwrap();
    b.read_back().unwrap()
}

#[test]
fn rebake_all_keeps_ids() {
    let mut b = D2dBackend::new_offscreen(64, 64, 1.0).unwrap();
    let spec_a = shadow_spec(8.0, 6.0);
    let a = b.create_shadow(&spec_a).unwrap();
    let s = b.create_shadow(&shadow_spec(4.0, 10.0)).unwrap();
    assert_ne!(a, s);
    let before = draw_two_shadows(&mut b, a, s);
    assert!(
        before.chunks(4).any(|p| p != [255, 255, 255, 255]),
        "precondition: the shadows paint something"
    );
    b.test_rebake_shadows().unwrap();
    assert_eq!(draw_two_shadows(&mut b, a, s), before);
    assert_eq!(b.create_shadow(&spec_a).unwrap(), a);
}

/// Draws one grid glyph over black and returns the pixels.
fn draw_glyph(b: &mut D2dBackend) -> Vec<u8> {
    let font = b
        .font_loader()
        .terminal_font("Cascadia Mono", 14.0)
        .expect("font");
    let mut f = b.begin_frame(1.0).unwrap();
    f.canvas().clear(Color::rgba(0.0, 0.0, 0.0, 1.0));
    f.canvas().draw_grid_glyph(&noriba_render::TextRun {
        text: "a",
        font,
        bounds: Bounds::new(2.0, 2.0, 10.0, 18.0),
        color: Color::rgba(1.0, 1.0, 1.0, 1.0),
        h_align: noriba_render::HAlign::Leading,
        v_align: noriba_render::VAlign::Top,
        wrap: false,
        clip: false,
        color_glyphs: true,
    });
    f.end_frame().unwrap();
    b.read_back().unwrap()
}

#[test]
fn glyph_drop_keeps_bake_count_monotonic() {
    let mut b = D2dBackend::new_offscreen(32, 32, 1.0).unwrap();
    let first = draw_glyph(&mut b);
    let n = b.glyph_bake_count();
    assert!(n >= 1);
    b.test_drop_device_resources();
    assert_eq!(b.glyph_bake_count(), n, "a drop never resets the counter");
    let second = draw_glyph(&mut b);
    assert!(b.glyph_bake_count() > n, "the dropped glyph is re-baked");
    assert_eq!(second, first);
}

#[test]
fn every_store_draws_the_same_after_a_drop() {
    let mut b = D2dBackend::new_offscreen(64, 64, 1.0).unwrap();
    let a = b.create_shadow(&shadow_spec(8.0, 6.0)).unwrap();
    let font = b
        .font_loader()
        .terminal_font("Cascadia Mono", 14.0)
        .expect("font");
    let scene = |b: &mut D2dBackend| {
        let mut f = b.begin_frame(1.0).unwrap();
        f.canvas().clear(Color::rgba(0.1, 0.2, 0.3, 1.0));
        f.canvas().fill_rect(
            Bounds::new(2.0, 2.0, 10.0, 10.0),
            Color::rgba(1.0, 0.0, 0.0, 1.0),
        );
        f.canvas().draw_shadow(a, Bounds::new(8.0, 8.0, 28.0, 28.0));
        f.canvas().draw_cached_layer(
            noriba_render::LayerRequest {
                id: 1,
                version: 1,
                allow_stale: false,
            },
            Bounds::new(32.0, 32.0, 60.0, 60.0),
            &mut |c| {
                c.fill_rect(
                    Bounds::new(32.0, 32.0, 60.0, 60.0),
                    Color::rgba(0.0, 1.0, 0.0, 1.0),
                );
                c.draw_grid_glyph(&noriba_render::TextRun {
                    text: "a",
                    font,
                    bounds: Bounds::new(34.0, 34.0, 42.0, 50.0),
                    color: Color::rgba(1.0, 1.0, 1.0, 1.0),
                    h_align: noriba_render::HAlign::Leading,
                    v_align: noriba_render::VAlign::Top,
                    wrap: false,
                    clip: false,
                    color_glyphs: true,
                });
            },
        );
        f.end_frame().unwrap();
        b.read_back().unwrap()
    };
    let before = scene(&mut b);
    let layers = b.layer_bake_count();
    b.test_drop_device_resources();
    // Shadows are re-baked in place by the rebuild (not lazily), keeping ids.
    b.test_rebake_shadows().unwrap();
    let after = scene(&mut b);
    assert!(b.layer_bake_count() > layers, "the layer is re-baked");
    assert_eq!(after, before);
}
