//! v0.5.0 plan 3: an overlay backend clears to transparent so the views
//! below (WKWebView, the terminal) show through its non-opaque layer.
#![cfg(target_os = "macos")]

use noriba_render::metal::test_support::Offscreen;

#[test]
fn a_transparent_clear_leaves_alpha_zero() {
    let test = "a_transparent_clear_leaves_alpha_zero";
    let Some(mut off) = Offscreen::new(test, 8, 8) else {
        return;
    };
    off.backend.set_clear_color([0.0, 0.0, 0.0, 0.0]);
    let px = off.render(1.0, |_canvas| {});
    assert!(px.chunks(4).all(|p| p[3] == 0), "every pixel transparent");
}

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

#[test]
fn the_layer_opacity_can_be_switched() {
    let test = "the_layer_opacity_can_be_switched";
    let Some(off) = Offscreen::new(test, 8, 8) else {
        return;
    };
    off.backend.set_layer_opaque(false);
    assert!(!off.backend.layer.isOpaque());
    off.backend.set_layer_opaque(true);
    assert!(off.backend.layer.isOpaque());
}
