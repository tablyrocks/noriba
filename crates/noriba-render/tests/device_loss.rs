//! Device-loss recovery of `D2dBackend` (issue #397): a lost D3D / D2D device
//! is rebuilt at the next `begin_frame`, the caches are re-baked, and the
//! frame draws the same pixels as before the loss.

#![cfg(target_os = "windows")]

use std::time::Duration;

use noriba_render::d2d::{D2dBackend, DeviceKind};
use noriba_render::{
    Bounds, Color, HAlign, LayerRequest, Point, RenderBackend, RenderError, RenderFrame,
    ShadowFactory, ShadowId, ShadowLayerSpec, ShadowSpec, TextRun, VAlign,
};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, WINDOW_EX_STYLE, WNDCLASSEXW,
    WS_POPUP,
};
use windows::core::{HSTRING, Interface, PCWSTR};

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: calling DefWindowProcW with the parameters we were passed.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// A never-shown WS_POPUP window (copied from `d2d_backend.rs`):
/// DirectComposition needs a real HWND, not a message-only window.
fn hidden_window() -> HWND {
    // SAFETY: FFI calls to Windows APIs with correct parameters and sizes.
    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None).expect("GetModuleHandleW").into();
        let class_name = HSTRING::from("NoribaRenderDeviceLossTest");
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

fn frame(b: &mut D2dBackend) -> Result<(), RenderError> {
    let mut f = b.begin_frame(1.0)?;
    f.canvas().clear(Color::rgba(0.1, 0.2, 0.3, 1.0));
    f.end_frame()
}

fn destroy(hwnd: HWND) {
    // SAFETY: the window was created by `hidden_window` on this thread.
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}

fn shadow_spec() -> ShadowSpec {
    ShadowSpec {
        layers: vec![ShadowLayerSpec {
            color: Color::rgba(0.0, 0.0, 0.0, 0.5),
            offset: Point::new(0.0, 2.0),
            blur_radius: 8.0,
            spread: 0.0,
        }],
        corner_radius: 6.0,
    }
}

/// Offscreen 64x64 backend plus the id of one shadow (created once, so the
/// id is stable across the rebuilds a test provokes).
fn backend() -> (D2dBackend, ShadowId) {
    let mut b = D2dBackend::new_offscreen(64, 64, 1.0).unwrap();
    let shadow = b.create_shadow(&shadow_spec()).unwrap();
    (b, shadow)
}

/// One frame with a fill, a grid glyph, the shadow and a cached layer;
/// returns the pixels.
fn draw_scene_with(b: &mut D2dBackend, shadow: Option<ShadowId>) -> Vec<u8> {
    let font = b
        .font_loader()
        .terminal_font("Cascadia Mono", 14.0)
        .expect("font");
    let mut f = b.begin_frame(1.0).unwrap();
    f.canvas().clear(Color::rgba(0.1, 0.2, 0.3, 1.0));
    f.canvas().fill_rect(
        Bounds::new(2.0, 2.0, 10.0, 10.0),
        Color::rgba(1.0, 0.0, 0.0, 1.0),
    );
    f.canvas().draw_grid_glyph(&TextRun {
        text: "a",
        font,
        bounds: Bounds::new(12.0, 2.0, 20.0, 18.0),
        color: Color::rgba(1.0, 1.0, 1.0, 1.0),
        h_align: HAlign::Leading,
        v_align: VAlign::Top,
        wrap: false,
        clip: false,
        color_glyphs: true,
    });
    if let Some(shadow) = shadow {
        f.canvas()
            .draw_shadow(shadow, Bounds::new(8.0, 20.0, 28.0, 40.0));
    }
    f.canvas().draw_cached_layer(
        LayerRequest {
            id: 1,
            version: 1,
            allow_stale: false,
        },
        Bounds::new(36.0, 36.0, 60.0, 60.0),
        &mut |c| {
            c.fill_rect(
                Bounds::new(36.0, 36.0, 60.0, 60.0),
                Color::rgba(0.0, 1.0, 0.0, 1.0),
            );
        },
    );
    f.end_frame().unwrap();
    b.read_back().unwrap()
}

fn draw_scene(b: &mut D2dBackend, shadow: ShadowId) -> Vec<u8> {
    draw_scene_with(b, Some(shadow))
}

#[test]
fn simulated_loss_rebuilds_and_redraws_identically() {
    let (mut b, shadow) = backend();
    let before = draw_scene(&mut b, shadow);
    assert_eq!(b.device_generation(), 0);
    b.test_simulate_device_loss();
    let after = draw_scene(&mut b, shadow);
    assert_eq!(after, before);
    assert_eq!(b.device_generation(), 1);
}

#[test]
fn shadow_ids_survive_a_rebuild() {
    let (mut b, shadow) = backend();
    let before = draw_scene(&mut b, shadow);
    // The same scene without the shadow differs, so the shadow paints something.
    let without = draw_scene_with(&mut b, None);
    assert_ne!(before, without, "precondition: the shadow paints something");

    b.test_simulate_device_loss();
    let after = draw_scene(&mut b, shadow);
    assert_eq!(after, before, "the old shadow id draws the same pixels");
    assert_eq!(b.create_shadow(&shadow_spec()).unwrap(), shadow);
}

#[test]
fn glyphs_and_layers_are_rebaked_after_a_rebuild() {
    let (mut b, shadow) = backend();
    draw_scene(&mut b, shadow);
    let glyphs = b.glyph_bake_count();
    let layers = b.layer_bake_count();
    assert!(glyphs >= 1 && layers >= 1);
    b.test_simulate_device_loss();
    draw_scene(&mut b, shadow);
    assert!(b.glyph_bake_count() > glyphs, "the glyph is re-baked");
    assert!(b.layer_bake_count() > layers, "the layer is re-baked");
}

#[test]
fn second_loss_after_rebuild_rebuilds_again() {
    let (mut b, shadow) = backend();
    let before = draw_scene(&mut b, shadow);
    b.test_simulate_device_loss();
    assert_eq!(draw_scene(&mut b, shadow), before);
    assert_eq!(b.device_generation(), 1);
    b.test_simulate_device_loss();
    assert_eq!(draw_scene(&mut b, shadow), before);
    assert_eq!(b.device_generation(), 2);
}

#[test]
fn failed_rebuild_reports_device_lost_and_retries_next_frame() {
    let (mut b, shadow) = backend();
    let before = draw_scene(&mut b, shadow);
    b.test_simulate_device_loss();
    b.test_fail_next_device_creations(1);
    match b.begin_frame(1.0) {
        Err(RenderError::DeviceLost(_)) => {}
        Err(other) => panic!("expected DeviceLost, got {other:?}"),
        Ok(_) => panic!("expected DeviceLost, got a frame"),
    }
    assert_eq!(b.device_generation(), 0, "a failed rebuild is not counted");
    assert_eq!(draw_scene(&mut b, shadow), before);
    assert_eq!(b.device_generation(), 1);
}

#[test]
fn healthy_backend_never_rebuilds() {
    let (mut b, shadow) = backend();
    for _ in 0..30 {
        draw_scene(&mut b, shadow);
    }
    assert_eq!(b.device_generation(), 0);
}

#[test]
fn swap_chain_rebuild_keeps_the_composition_tree() {
    let hwnd = hidden_window();
    let mut b = D2dBackend::new(hwnd, 64, 64, 1.0).unwrap();
    let c0 = b.composition().unwrap();
    frame(&mut b).unwrap();
    let presents = b.present_count();
    b.test_simulate_device_loss();
    frame(&mut b).unwrap();
    assert!(b.present_count() > presents, "the rebuilt surface presents");
    let c1 = b.composition().unwrap();
    assert_eq!(c0.device.as_raw(), c1.device.as_raw());
    assert_eq!(c0.root.as_raw(), c1.root.as_raw());
    assert_eq!(b.device_generation(), 1);
    drop(b);
    destroy(hwnd);
}

#[test]
fn swap_chain_survives_two_rebuilds_and_a_resize() {
    let hwnd = hidden_window();
    let mut b = D2dBackend::new(hwnd, 64, 64, 1.0).unwrap();
    frame(&mut b).unwrap();
    b.test_simulate_device_loss();
    frame(&mut b).unwrap();
    b.resize(80, 48).unwrap();
    b.test_simulate_device_loss();
    frame(&mut b).unwrap();
    assert_eq!(b.size(), (80, 48));
    assert_eq!(b.device_generation(), 2);
    drop(b);
    destroy(hwnd);
}

#[test]
fn failed_rebuild_keeps_the_composition_tree_and_retries() {
    let hwnd = hidden_window();
    let mut b = D2dBackend::new(hwnd, 64, 64, 1.0).unwrap();
    let c0 = b.composition().unwrap();
    frame(&mut b).unwrap();
    b.test_simulate_device_loss();
    b.test_fail_next_device_creations(1);
    assert!(matches!(frame(&mut b), Err(RenderError::DeviceLost(_))));
    assert_eq!(b.device_generation(), 0);
    frame(&mut b).unwrap();
    assert_eq!(b.device_generation(), 1);
    let c1 = b.composition().unwrap();
    assert_eq!(c0.device.as_raw(), c1.device.as_raw());
    assert_eq!(c0.root.as_raw(), c1.root.as_raw());
    drop(b);
    destroy(hwnd);
}

/// Largest per-channel difference between two BGRA buffers (same length).
fn max_channel_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(x, y)| x.abs_diff(*y))
        .max()
        .unwrap_or(0)
}

/// WARP and the GPU driver rasterize blurs and glyph edges slightly
/// differently, so a WARP frame is compared with a small per-channel
/// tolerance instead of byte for byte.
fn assert_close(a: &[u8], b: &[u8], what: &str) {
    let diff = max_channel_diff(a, b);
    assert!(diff <= TOLERANCE, "{what}: max channel diff {diff}");
}

const TOLERANCE: u8 = 2;

fn assert_device_lost<T>(r: Result<T, RenderError>) {
    match r {
        Err(RenderError::DeviceLost(_)) => {}
        Err(other) => panic!("expected DeviceLost, got {other:?}"),
        Ok(_) => panic!("expected DeviceLost, got Ok"),
    }
}

/// Offscreen backend on WARP after five failed hardware rebuilds, plus the
/// hardware baseline pixels of `draw_scene`.
fn on_warp() -> (D2dBackend, ShadowId, Vec<u8>) {
    let (mut b, shadow) = backend();
    let baseline = draw_scene(&mut b, shadow);
    b.test_simulate_device_loss();
    b.test_fail_next_device_creations(5);
    for _ in 0..5 {
        assert_device_lost(b.begin_frame(1.0));
    }
    (b, shadow, baseline)
}

#[test]
fn five_hardware_failures_switch_to_warp() {
    let (mut b, shadow, baseline) = on_warp();
    assert_eq!(b.device_generation(), 0);
    let warp = draw_scene(&mut b, shadow);
    assert_eq!(b.test_device_kind(), DeviceKind::Warp);
    assert_eq!(b.device_generation(), 1);
    assert_close(&warp, &baseline, "WARP draws the hardware baseline pixels");
}

#[test]
fn warp_returns_to_hardware_after_60_seconds() {
    let (mut b, shadow, _) = on_warp();
    draw_scene(&mut b, shadow);
    assert_eq!(b.test_device_kind(), DeviceKind::Warp);
    let generation = b.device_generation();
    // 30 s + 30 s rather than 59 s + 1 s: real time elapsed since the last
    // hardware attempt only adds to the clock, so this cannot flake on a
    // slow machine.
    b.test_advance_clock(Duration::from_secs(30));
    draw_scene(&mut b, shadow);
    assert_eq!(b.test_device_kind(), DeviceKind::Warp, "30 s is too early");
    assert_eq!(b.device_generation(), generation);
    b.test_advance_clock(Duration::from_secs(30));
    draw_scene(&mut b, shadow);
    assert_eq!(b.test_device_kind(), DeviceKind::Hardware);
    assert_eq!(b.device_generation(), generation + 1);
}

#[test]
fn warp_stays_when_the_hardware_retry_fails() {
    let (mut b, shadow, baseline) = on_warp();
    draw_scene(&mut b, shadow);
    let generation = b.device_generation();
    b.test_advance_clock(Duration::from_secs(60));
    b.test_fail_next_device_creations(1);
    let pixels = draw_scene(&mut b, shadow);
    assert_close(&pixels, &baseline, "the WARP device works");
    assert_eq!(b.test_device_kind(), DeviceKind::Warp);
    assert_eq!(b.device_generation(), generation, "no rebuild happened");
    b.test_advance_clock(Duration::from_secs(60));
    draw_scene(&mut b, shadow);
    assert_eq!(b.test_device_kind(), DeviceKind::Hardware);
    assert_eq!(b.device_generation(), generation + 1);
}

#[test]
fn failed_hardware_rebuild_from_warp_still_draws_on_a_rebuilt_warp_device() {
    let (mut b, shadow, baseline) = on_warp();
    draw_scene(&mut b, shadow);
    let generation = b.device_generation();
    b.test_advance_clock(Duration::from_secs(60));
    // The hardware device is created, then the rebuild fails: the caches are
    // already dropped, so the frame must run on a rebuilt WARP device.
    b.test_fail_next_rebuild_step();
    let pixels = draw_scene(&mut b, shadow);
    assert_close(&pixels, &baseline, "the frame draws complete content");
    assert_eq!(b.test_device_kind(), DeviceKind::Warp);
    assert_eq!(
        b.device_generation(),
        generation + 1,
        "rebuilt on WARP again"
    );
}

#[test]
fn end_draw_loss_reports_device_lost_then_rebuilds() {
    let (mut b, shadow) = backend();
    let before = draw_scene(&mut b, shadow);
    b.test_fail_next_end_draw();
    let mut f = b.begin_frame(1.0).unwrap();
    f.canvas().clear(Color::rgba(0.0, 0.0, 0.0, 1.0));
    match f.end_frame() {
        Err(RenderError::DeviceLost(s)) => assert!(s.contains("0x8899000C"), "got {s}"),
        other => panic!("expected DeviceLost, got {other:?}"),
    }
    assert_eq!(b.device_generation(), 0);
    assert_eq!(draw_scene(&mut b, shadow), before);
    assert_eq!(b.device_generation(), 1);
}

#[test]
fn shadow_created_while_lost_is_baked_by_the_rebuild() {
    let (mut b, shadow) = backend();
    b.test_fail_next_end_draw();
    let mut f = b.begin_frame(1.0).unwrap();
    f.canvas().clear(Color::rgba(0.0, 0.0, 0.0, 1.0));
    assert_device_lost(f.end_frame());
    // The device is marked lost: a new spec is only recorded.
    let mut other = shadow_spec();
    other.corner_radius = 12.0;
    let late = b.create_shadow(&other).unwrap();
    assert_ne!(late, shadow);
    let with = draw_scene(&mut b, late);
    let without = draw_scene_with(&mut b, None);
    assert_eq!(b.device_generation(), 1);
    assert_ne!(with, without, "the late shadow draws after the rebuild");
}

#[test]
fn resize_on_lost_device_rebuilds_at_the_new_size() {
    let hwnd = hidden_window();
    let mut b = D2dBackend::new(hwnd, 64, 64, 1.0).unwrap();
    frame(&mut b).unwrap();
    b.test_fail_next_end_draw();
    let mut f = b.begin_frame(1.0).unwrap();
    f.canvas().clear(Color::rgba(0.0, 0.0, 0.0, 1.0));
    assert_device_lost(f.end_frame());
    b.resize(96, 40).unwrap();
    assert_eq!(b.size(), (96, 40));
    assert_eq!(b.device_generation(), 1);
    frame(&mut b).unwrap();
    drop(b);
    destroy(hwnd);
}

#[test]
fn set_dpi_records_the_scale_when_the_rebuild_fails() {
    let hwnd = hidden_window();
    let mut b = D2dBackend::new(hwnd, 64, 64, 1.0).unwrap();
    frame(&mut b).unwrap();
    b.test_fail_next_end_draw();
    let mut f = b.begin_frame(1.0).unwrap();
    f.canvas().clear(Color::rgba(0.0, 0.0, 0.0, 1.0));
    assert_device_lost(f.end_frame());
    // The loss is already marked, and a rebuild that fails still records the scale.
    b.test_fail_next_device_creations(1);
    assert_device_lost(b.set_dpi(1.5));
    assert_eq!(b.dpi_scale(), 1.5);
    let mut f = b.begin_frame(1.5).unwrap();
    f.canvas().clear(Color::rgba(0.0, 0.0, 0.0, 1.0));
    f.end_frame().unwrap();
    assert_eq!(b.device_generation(), 1);
    drop(b);
    destroy(hwnd);
}

#[test]
fn set_dpi_on_a_lost_device_rebuilds_at_the_new_scale() {
    let hwnd = hidden_window();
    let mut b = D2dBackend::new(hwnd, 64, 64, 1.0).unwrap();
    frame(&mut b).unwrap();
    b.test_fail_next_end_draw();
    let mut f = b.begin_frame(1.0).unwrap();
    f.canvas().clear(Color::rgba(0.0, 0.0, 0.0, 1.0));
    assert_device_lost(f.end_frame());
    b.set_dpi(1.5).unwrap();
    assert_eq!(b.dpi_scale(), 1.5);
    assert_eq!(b.device_generation(), 1);
    drop(b);
    destroy(hwnd);
}

#[test]
fn render_offscreen_on_lost_device_reports_device_lost() {
    let (mut b, shadow) = backend();
    draw_scene(&mut b, shadow);
    b.test_simulate_device_loss();
    b.test_fail_next_device_creations(1);
    assert_device_lost(
        b.render_offscreen(32, 32, 1.0, |c| c.clear(Color::rgba(0.0, 0.0, 0.0, 1.0))),
    );
    draw_scene(&mut b, shadow);
    assert_eq!(b.device_generation(), 1);
}

// Brief form: `test_simulate_device_loss` only arms the next `ensure_device`,
// so `set_dpi` takes the healthy path here; the lost paths are covered by the
// two `set_dpi_on_a_lost_device...` / `set_dpi_records...` tests above.
#[test]
fn set_dpi_on_lost_device_marks_lost_and_next_frame_rebuilds() {
    let hwnd = hidden_window();
    let mut b = D2dBackend::new(hwnd, 64, 64, 1.0).unwrap();
    frame(&mut b).unwrap();
    b.test_simulate_device_loss();
    b.set_dpi(1.5).unwrap();
    assert_eq!(b.dpi_scale(), 1.5);
    let mut f = b.begin_frame(1.5).unwrap();
    f.canvas().clear(Color::rgba(0.0, 0.0, 0.0, 1.0));
    f.end_frame().unwrap();
    assert_eq!(b.device_generation(), 1);
    drop(b);
    destroy(hwnd);
}
