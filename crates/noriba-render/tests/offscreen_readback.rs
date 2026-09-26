#![cfg(target_os = "windows")]

use noriba_render::d2d::D2dBackend;
use noriba_render::{Color, RenderBackend, RenderFrame};

#[test]
fn offscreen_clear_reads_back_premultiplied_bgra() {
    let mut backend = D2dBackend::new_offscreen(8, 4, 1.0).expect("D2dBackend::new_offscreen");
    let mut frame = backend.begin_frame(1.0).expect("begin_frame");
    frame.canvas().clear(Color::rgba(1.0, 0.0, 0.0, 1.0));
    frame.end_frame().expect("end_frame");
    let buf = backend.read_back().expect("read_back");
    assert_eq!(buf.len(), 8 * 4 * 4);
    assert_eq!(&buf[0..4], &[0, 0, 255, 255]); // BGRA red

    // The timed path (snapshot tooling) reads back the same bytes and
    // reports a non-zero median.
    let (timed, median) = backend
        .render_offscreen(8, 4, 1.0, |canvas| {
            canvas.clear(Color::rgba(1.0, 0.0, 0.0, 1.0));
        })
        .expect("render_offscreen");
    assert!(median.as_nanos() > 0);
    assert_eq!(timed, buf);
}
