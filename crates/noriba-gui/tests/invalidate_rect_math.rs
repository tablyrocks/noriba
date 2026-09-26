#![cfg(target_os = "windows")]

//! v0.4.7 — DIP → physical RECT conversion for Window::invalidate_body_rect.
//! The math is pure; extract it into `noriba_gui::platform::windows::dip_rect_to_physical`
//! so tests can drive it without a real HWND.

use noriba_gallery::primitives::Rect;
use noriba_gui::platform::windows::dip_rect_to_physical;

#[test]
fn dip_to_physical_at_100_percent_is_identity() {
    let rect_dip = Rect::new(10.0, 20.0, 100.0, 50.0);
    let (l, t, r, b) = dip_rect_to_physical(rect_dip, 1.0);
    assert_eq!((l, t, r, b), (10, 20, 110, 70));
}

#[test]
fn dip_to_physical_at_150_percent_encloses_fractional_source() {
    // Review Focus #5 — no 1-px seam at fractional DIP origin.
    // rect_dip = (100.3, 50.7, 200.9, 100.4) → physical origin (150.45, 76.05)
    // extent (451.35 - 150.45 = 300.9, 226.65 - 76.05 = 150.6)
    // floor origin, ceil extent → left=150, top=76, right=452, bottom=227
    let rect_dip = Rect::new(100.3, 50.7, 200.9, 100.4);
    let (l, t, r, b) = dip_rect_to_physical(rect_dip, 1.5);
    assert_eq!(l, 150);
    assert_eq!(t, 76);
    assert_eq!(
        r, 452,
        "right must ceil to enclose the source (no 1-px seam)"
    );
    assert_eq!(
        b, 227,
        "bottom must ceil to enclose the source (no 1-px seam)"
    );
}

#[test]
fn dip_to_physical_clamps_negative_dip_to_zero() {
    let rect_dip = Rect::new(-5.0, -3.0, 100.0, 50.0);
    let (l, t, r, b) = dip_rect_to_physical(rect_dip, 1.0);
    assert_eq!(l, 0);
    assert_eq!(t, 0);
    assert!(r >= 0);
    assert!(b >= 0);
}

#[test]
fn dip_to_physical_at_200_percent_scales_both_axes() {
    let rect_dip = Rect::new(0.0, 0.0, 50.0, 25.0);
    let (l, t, r, b) = dip_rect_to_physical(rect_dip, 2.0);
    assert_eq!((l, t, r, b), (0, 0, 100, 50));
}

#[test]
fn dip_to_physical_zero_extent_produces_zero_extent_rect() {
    let rect_dip = Rect::new(10.0, 20.0, 0.0, 0.0);
    let (l, t, r, b) = dip_rect_to_physical(rect_dip, 1.5);
    assert_eq!(l, 15);
    assert_eq!(t, 30);
    assert_eq!(r, 15);
    assert_eq!(b, 30);
}
