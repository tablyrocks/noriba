//! Shared offscreen-rendering helpers for the render tests.
#![cfg(target_os = "windows")]
// Every test binary compiles its own copy of this module and uses only a
// subset of the helpers.
#![allow(dead_code)]

use noriba_render::d2d::D2dBackend;
use noriba_render::{Canvas, Color, RenderBackend, RenderFrame};

/// Offscreen `D2dBackend` of `w × h` physical pixels at `dpi`.
pub fn offscreen(w: u32, h: u32, dpi: f32) -> D2dBackend {
    D2dBackend::new_offscreen(w, h, dpi).expect("D2dBackend::new_offscreen")
}

/// Runs one frame at `dpi`: clears to `clear`, hands the canvas to `f`,
/// ends the frame (which fails on any deferred canvas error) and returns
/// the BGRA read-back.
pub fn render(
    backend: &mut D2dBackend,
    dpi: f32,
    clear: Color,
    f: impl FnOnce(&mut dyn Canvas),
) -> Vec<u8> {
    let mut frame = backend.begin_frame(dpi).expect("begin_frame");
    frame.canvas().clear(clear);
    f(frame.canvas());
    frame.end_frame().expect("end_frame");
    backend.read_back().expect("read_back")
}

/// `(r, g, b)` of the BGRA pixel at `(x, y)`.
pub fn pixel_at(buf: &[u8], width: u32, x: u32, y: u32) -> (u8, u8, u8) {
    let i = ((y * width + x) * 4) as usize;
    (buf[i + 2], buf[i + 1], buf[i])
}
