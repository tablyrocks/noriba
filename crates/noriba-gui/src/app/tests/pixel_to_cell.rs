// Kept pure — factor out the scale-aware math so tests don't need
// a live GridPainter. Both App::pixel_to_cell and this helper route
// through it.
use super::super::render::pixel_to_cell_math;

#[test]
fn scale_one_matches_direct_division() {
    // 100px wide cell, click at x=250 → col 2
    let (col, row) = pixel_to_cell_math(250, 50, 100.0, 20.0, 1.0, 80, 24);
    assert_eq!(col, 2);
    assert_eq!(row, 2);
}

#[test]
fn scale_one_point_five_scales_hits_back() {
    // The scale argument is `present_scale()`. A 100 DIP cell at
    // scale 1.5 is 150 physical pixels wide, so a click at physical
    // x=300 divides by 150 → col 2.
    let (col, _row) = pixel_to_cell_math(300, 0, 100.0, 20.0, 1.5, 80, 24);
    assert_eq!(col, 2);
}

#[test]
fn a_two_hundred_percent_display_divides_once() {
    // 200% DPI puts a 100 DIP cell at 200 physical pixels wide, so a
    // click at physical x=200 lands on col 1.
    let (col, _row) = pixel_to_cell_math(200, 0, 100.0, 20.0, 2.0, 80, 24);
    assert_eq!(col, 1);
}

#[test]
fn negative_pixels_clamp_to_origin() {
    let (col, row) = pixel_to_cell_math(-10, -10, 100.0, 20.0, 1.5, 80, 24);
    assert_eq!(col, 0);
    assert_eq!(row, 0);
}

#[test]
fn overflow_clamps_to_last_cell() {
    let (col, row) = pixel_to_cell_math(999_999, 999_999, 100.0, 20.0, 1.5, 80, 24);
    assert_eq!(col, 79);
    assert_eq!(row, 23);
}
