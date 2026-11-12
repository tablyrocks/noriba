//! The default clear of a full frame is opaque black.
#![cfg(target_os = "macos")]

use noriba_render::metal::test_support::Offscreen;

#[test]
fn the_default_clear_stays_opaque_black() {
    let test = "the_default_clear_stays_opaque_black";
    let Some(off) = Offscreen::new(test, 8, 8) else {
        return;
    };
    let px = off.render(1.0, |_canvas| {});
    // BGRA read-back: opaque black is [0, 0, 0, 255] in either order.
    assert!(px.chunks(4).all(|p| p == [0, 0, 0, 255]));
}
