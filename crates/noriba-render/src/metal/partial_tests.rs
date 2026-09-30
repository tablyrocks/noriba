//! Backend-level partial-frame tests (spec §5-2 G3 / G4).

use crate::backend::{RenderBackend, RenderFrame};
use crate::metal::test_support::{metal_backend, read_texture_bgra};
use crate::{Bounds, Color, Rect};

const RED: Color = Color::rgba(1.0, 0.0, 0.0, 1.0);
const BLUE: Color = Color::rgba(0.0, 0.0, 1.0, 1.0);

fn full_red(backend: &mut crate::metal::MetalBackend) {
    let mut f = backend.begin_frame(1.0).unwrap();
    f.canvas().clear(RED);
    f.end_frame().unwrap();
}

fn px(buf: &[u8], width: usize, x: usize, y: usize) -> (u8, u8, u8) {
    let i = (y * width + x) * 4;
    (buf[i + 2], buf[i + 1], buf[i])
}

#[test]
fn first_partial_request_falls_back_to_full() {
    let Some(mut b) = metal_backend("first_partial_request_falls_back_to_full") else {
        return;
    };
    b.resize(64, 64).unwrap();
    let f = b
        .begin_partial_frame(1.0, Rect::new(0.0, 0.0, 8.0, 8.0))
        .unwrap();
    f.end_frame().unwrap();
    assert_eq!(b.partial_frame_count(), 0, "no retained frame yet -> full");
    assert!(b.has_retained_frame());
}

#[test]
fn partial_frame_never_touches_pixels_outside_dirty() {
    let Some(mut b) = metal_backend("partial_frame_never_touches_pixels_outside_dirty") else {
        return;
    };
    b.resize(64, 64).unwrap();
    full_red(&mut b);
    {
        let mut f = b
            .begin_partial_frame(1.0, Rect::new(16.0, 16.0, 16.0, 16.0))
            .unwrap();
        // Poison: both calls cover the whole surface; the frame clip must
        // keep them inside the dirty rect.
        f.canvas().clear(BLUE);
        f.canvas()
            .fill_rect(Bounds::new(0.0, 0.0, 64.0, 64.0), BLUE);
        f.end_frame().unwrap();
    }
    assert_eq!(b.partial_frame_count(), 1);
    let buf = read_texture_bgra(&b).expect("retained texture");
    assert_eq!(
        px(&buf, 64, 20, 20),
        (0, 0, 255),
        "inside dirty is repainted"
    );
    for &(x, y) in &[(0, 0), (15, 20), (32, 20), (20, 15), (20, 32), (63, 63)] {
        assert_eq!(
            px(&buf, 64, x, y),
            (255, 0, 0),
            "outside dirty at ({x},{y}) changed"
        );
    }
}

#[test]
fn resize_drops_retained_frame() {
    let Some(mut b) = metal_backend("resize_drops_retained_frame") else {
        return;
    };
    b.resize(64, 64).unwrap();
    full_red(&mut b);
    b.resize(80, 64).unwrap();
    assert!(!b.has_retained_frame());
    let f = b
        .begin_partial_frame(1.0, Rect::new(0.0, 0.0, 8.0, 8.0))
        .unwrap();
    f.end_frame().unwrap();
    assert_eq!(b.partial_frame_count(), 0);
}

#[test]
fn scale_change_falls_back_to_full() {
    let Some(mut b) = metal_backend("scale_change_falls_back_to_full") else {
        return;
    };
    b.resize(64, 64).unwrap();
    full_red(&mut b);
    let f = b
        .begin_partial_frame(2.0, Rect::new(0.0, 0.0, 8.0, 8.0))
        .unwrap();
    f.end_frame().unwrap();
    assert_eq!(b.partial_frame_count(), 0);
}

#[test]
fn dropped_or_failed_frame_drops_retained_frame() {
    let Some(mut b) = metal_backend("dropped_or_failed_frame_drops_retained_frame") else {
        return;
    };
    b.resize(64, 64).unwrap();
    full_red(&mut b);
    drop(b.begin_frame(1.0).unwrap());
    assert!(!b.has_retained_frame(), "Drop without end_frame");

    full_red(&mut b);
    let mut f = b.begin_frame(1.0).unwrap();
    f.canvas()
        .draw_shadow(crate::ShadowId(999), Bounds::new(0.0, 0.0, 4.0, 4.0));
    assert!(f.end_frame().is_err());
    assert!(!b.has_retained_frame(), "errored end_frame");
}

#[test]
fn empty_dirty_falls_back_to_full() {
    let Some(mut b) = metal_backend("empty_dirty_falls_back_to_full") else {
        return;
    };
    b.resize(64, 64).unwrap();
    full_red(&mut b);
    let f = b
        .begin_partial_frame(1.0, Rect::new(100.0, 100.0, 4.0, 4.0))
        .unwrap();
    f.end_frame().unwrap();
    assert_eq!(b.partial_frame_count(), 0);
}

#[test]
fn draw_outside_root_clip_is_culled_and_inside_is_kept() {
    use crate::canvas::Canvas;
    use crate::metal::test_support::Offscreen;
    use objc2_metal::MTLScissorRect;

    let Some(off) = Offscreen::new(
        "draw_outside_root_clip_is_culled_and_inside_is_kept",
        40,
        40,
    ) else {
        return;
    };
    let buf = off.render(1.0, |canvas| {
        canvas.push_root_clip(MTLScissorRect {
            x: 10,
            y: 10,
            width: 10,
            height: 10,
        });
        assert!(!canvas.visible(Bounds::new(25.0, 25.0, 35.0, 35.0)));
        assert!(canvas.visible(Bounds::new(5.0, 5.0, 12.0, 12.0)));
        canvas.pop_clip(); // unbalanced: must keep the root
        canvas.fill_rect(Bounds::new(0.0, 0.0, 40.0, 40.0), RED);
    });
    assert_eq!(off.rgb(&buf, 15, 15).0, 255);
    assert_eq!(off.rgb(&buf, 5, 5).0, 0);
    assert_eq!(off.rgb(&buf, 30, 30).0, 0);
}

#[test]
fn retained_size_is_the_drawn_textures_not_the_layers() {
    let Some(mut b) = metal_backend("retained_size_is_the_drawn_textures_not_the_layers") else {
        return;
    };
    b.resize(64, 64).unwrap();
    let layer = b.layer.clone();
    {
        // The layer is resized behind the backend while a 64x64 drawable
        // is in flight (e.g. AppKit adjusting `drawableSize`).
        let mut f = b.begin_frame(1.0).unwrap();
        f.canvas().clear(RED);
        layer.setDrawableSize(objc2_core_foundation::CGSize::new(80.0, 64.0));
        f.end_frame().unwrap();
    }
    assert_eq!(b.last_presented.as_ref().unwrap().size_px, (64, 64));
    let f = b
        .begin_partial_frame(1.0, Rect::new(0.0, 0.0, 8.0, 8.0))
        .unwrap();
    f.end_frame().unwrap();
    assert_eq!(b.partial_frame_count(), 0, "size mismatch -> full");
}

#[test]
fn drawable_size_mismatch_skips_the_blit_and_draws_full() {
    let Some(mut b) = metal_backend("drawable_size_mismatch_skips_the_blit_and_draws_full") else {
        return;
    };
    b.resize(64, 64).unwrap();
    full_red(&mut b);
    // Defence in depth: even if the recorded size agrees with the layer,
    // a retained texture whose own dims differ from the new drawable's
    // must never be blitted into it.
    b.layer
        .setDrawableSize(objc2_core_foundation::CGSize::new(80.0, 64.0));
    b.last_presented.as_mut().unwrap().size_px = (80, 64);
    let f = b
        .begin_partial_frame(1.0, Rect::new(0.0, 0.0, 8.0, 8.0))
        .unwrap();
    f.end_frame().unwrap();
    assert_eq!(b.partial_frame_count(), 0, "texture dims differ -> full");
}
