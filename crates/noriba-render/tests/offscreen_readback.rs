#![cfg(target_os = "windows")]

use noriba_render::GraphicsDevice;
use noriba_render::offscreen::OffscreenTarget;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

#[test]
fn offscreen_clear_reads_back_premultiplied_bgra() {
    let device = GraphicsDevice::new().expect("device");
    let target = OffscreenTarget::new(&device, 8, 4, 1.0);
    let elapsed = target.draw_timed(&device, |ctx| unsafe {
        // SAFETY: ctx is inside BeginDraw/EndDraw owned by draw_timed.
        ctx.Clear(Some(&D2D1_COLOR_F {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        }));
    });
    assert!(elapsed.as_nanos() > 0);
    let buf = target.read_back();
    assert_eq!(buf.len(), 8 * 4 * 4);
    assert_eq!(&buf[0..4], &[0, 0, 255, 255]); // BGRA red
}
