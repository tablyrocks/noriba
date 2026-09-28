#![cfg(target_os = "macos")]

use noriba_render::metal::canvas::intersect_scissor_rect;
use noriba_render::metal::test_support::{Offscreen, metal_backend};
use noriba_render::{
    Bounds, Canvas, ClipShape, Color, FontLoader, HAlign, Paint, Point, RenderBackend, RenderFrame,
    TextRun, VAlign,
};
use objc2_metal::MTLScissorRect;

const WHITE: Color = Color::rgba(1.0, 1.0, 1.0, 1.0);

fn rect_clip(left: f32, top: f32, right: f32, bottom: f32) -> ClipShape {
    ClipShape::Rect {
        bounds: Bounds::new(left, top, right, bottom),
        antialiased: false,
    }
}

/// Every kind of primitive, covering the whole `size`-DIP canvas.
fn draw_everything(canvas: &mut dyn Canvas, size: f32) {
    let full = Bounds::new(0.0, 0.0, size, size);
    canvas.fill_rect(full, WHITE);
    canvas.fill_rounded_rect(full, 2.0, &Paint::Solid(WHITE));
    canvas.stroke_rounded_rect(full, 2.0, WHITE, 4.0);
    canvas.stroke_arc(
        Point::new(size / 2.0, size / 2.0),
        size / 4.0,
        0.0,
        std::f32::consts::TAU,
        WHITE,
        4.0,
    );
}

#[test]
fn test_intersect_scissor_rect_overlapping() {
    let a = MTLScissorRect {
        x: 10,
        y: 20,
        width: 100,
        height: 80,
    };
    let b = MTLScissorRect {
        x: 30,
        y: 40,
        width: 50,
        height: 70,
    };
    let result = intersect_scissor_rect(&a, &b);
    assert_eq!(result.x, 30);
    assert_eq!(result.y, 40);
    assert_eq!(result.width, 50);
    assert_eq!(result.height, 60);
}

#[test]
fn test_intersect_scissor_rect_disjoint() {
    let a = MTLScissorRect {
        x: 10,
        y: 10,
        width: 20,
        height: 20,
    };
    let b = MTLScissorRect {
        x: 50,
        y: 50,
        width: 20,
        height: 20,
    };
    let result = intersect_scissor_rect(&a, &b);
    assert_eq!(
        result.width, 1,
        "Disjoint rect width must be clamped to 1x1 minimum"
    );
    assert_eq!(
        result.height, 1,
        "Disjoint rect height must be clamped to 1x1 minimum"
    );
}

#[test]
fn test_scissor_stack_push_and_pop_restoring_parent_state() {
    let Some(mut backend) = metal_backend("test_scissor_stack_push_and_pop_restoring_parent_state")
    else {
        return;
    };

    backend.resize(800, 600).expect("resize");

    let mut frame = backend.begin_frame(1.0).expect("begin_frame");
    let canvas = &mut frame.canvas;

    assert!(canvas.scissor_stack.is_empty());

    // Push first clip
    canvas.push_clip(ClipShape::Rect {
        bounds: Bounds::new(50.0, 50.0, 200.0, 200.0),
        antialiased: false,
    });
    assert_eq!(canvas.scissor_stack.len(), 1);
    let first = canvas.scissor_stack.last().copied().unwrap();
    assert_eq!(first.x, 50);
    assert_eq!(first.y, 50);
    assert_eq!(first.width, 150);
    assert_eq!(first.height, 150);

    // Push second nested clip (overlapping)
    canvas.push_clip(ClipShape::Rect {
        bounds: Bounds::new(100.0, 100.0, 300.0, 300.0),
        antialiased: false,
    });
    assert_eq!(canvas.scissor_stack.len(), 2);
    let second = canvas.scissor_stack.last().copied().unwrap();
    assert_eq!(second.x, 100);
    assert_eq!(second.y, 100);
    assert_eq!(second.width, 100); // 200 - 100
    assert_eq!(second.height, 100); // 200 - 100

    // Pop nested clip -> restores first clip
    canvas.pop_clip();
    assert_eq!(canvas.scissor_stack.len(), 1);
    let restored = canvas.scissor_stack.last().copied().unwrap();
    assert_eq!(restored.x, first.x);
    assert_eq!(restored.y, first.y);
    assert_eq!(restored.width, first.width);
    assert_eq!(restored.height, first.height);

    // Pop outer clip -> stack is empty
    canvas.pop_clip();
    assert!(canvas.scissor_stack.is_empty());

    frame.end_frame().expect("end_frame");
}

#[test]
fn test_stroke_rounded_rect_does_not_panic() {
    let Some(mut backend) = metal_backend("test_stroke_rounded_rect_does_not_panic") else {
        return;
    };

    backend.resize(400, 300).expect("resize");

    let mut frame = backend.begin_frame(1.0).expect("begin_frame");
    let canvas = &mut frame.canvas;

    canvas.stroke_rounded_rect(
        Bounds::new(10.0, 10.0, 100.0, 50.0),
        4.0,
        noriba_render::Color::rgba(1.0, 0.0, 0.0, 1.0),
        2.0,
    );

    frame.end_frame().expect("end_frame");
}

#[test]
fn test_fill_rounded_rect_and_stroke_arc_do_not_panic() {
    use noriba_render::GradientStop;

    let Some(mut backend) = metal_backend("test_fill_rounded_rect_and_stroke_arc_do_not_panic")
    else {
        return;
    };

    backend.resize(400, 300).expect("resize");

    let mut frame = backend.begin_frame(1.0).expect("begin_frame");
    let canvas = &mut frame.canvas;

    // Solid fill rounded rect
    canvas.fill_rounded_rect(
        Bounds::new(10.0, 10.0, 100.0, 50.0),
        8.0,
        &Paint::Solid(noriba_render::Color::rgba(0.0, 1.0, 0.0, 1.0)),
    );

    // Linear gradient fill rounded rect (3 stops)
    canvas.fill_rounded_rect(
        Bounds::new(10.0, 70.0, 200.0, 90.0),
        10.0,
        &Paint::LinearGradient {
            start: Point::new(10.0, 70.0),
            end: Point::new(200.0, 70.0),
            stops: vec![
                GradientStop {
                    offset: 0.0,
                    color: noriba_render::Color::rgba(0.0, 0.8, 0.8, 1.0),
                },
                GradientStop {
                    offset: 0.5,
                    color: noriba_render::Color::rgba(0.0, 0.5, 1.0, 1.0),
                },
                GradientStop {
                    offset: 1.0,
                    color: noriba_render::Color::rgba(0.2, 1.0, 0.6, 1.0),
                },
            ],
        },
    );

    // Stroke arc
    canvas.stroke_arc(
        Point::new(50.0, 150.0),
        16.0,
        0.0,
        std::f32::consts::PI * 1.5,
        noriba_render::Color::rgba(1.0, 1.0, 0.0, 1.0),
        2.0,
    );

    frame.end_frame().expect("end_frame");
}

#[test]
fn disjoint_nested_clip_draws_nothing() {
    let Some(off) = Offscreen::new("disjoint_nested_clip_draws_nothing", 40, 40) else {
        return;
    };
    let fonts = off.font_loader.clone();
    let font = fonts.terminal_font("Menlo", 16.0).unwrap();
    let buf = off.render(1.0, |canvas| {
        canvas.push_clip(rect_clip(0.0, 0.0, 10.0, 10.0));
        canvas.push_clip(rect_clip(20.0, 20.0, 30.0, 30.0));
        draw_everything(canvas, 40.0);
        canvas.draw_text(&TextRun {
            text: "MMMM",
            font,
            bounds: Bounds::new(0.0, 0.0, 40.0, 40.0),
            color: WHITE,
            h_align: HAlign::Leading,
            v_align: VAlign::Top,
            wrap: false,
            clip: false,
            color_glyphs: false,
        });
        canvas.pop_clip();
        canvas.pop_clip();
    });
    assert_eq!(off.count_lit(&buf, 0..40, 0..40, 0), 0);
}

#[test]
fn off_screen_clip_draws_nothing() {
    let Some(off) = Offscreen::new("off_screen_clip_draws_nothing", 40, 40) else {
        return;
    };
    for clip in [
        rect_clip(100.0, 100.0, 120.0, 120.0),
        rect_clip(-50.0, -50.0, -10.0, -10.0),
        rect_clip(10.0, 10.0, 10.0, 30.0),
    ] {
        let buf = off.render(1.0, |canvas| {
            canvas.push_clip(clip);
            draw_everything(canvas, 40.0);
            canvas.pop_clip();
        });
        assert_eq!(
            off.count_lit(&buf, 0..40, 0..40, 0),
            0,
            "clip {clip:?} must not leak"
        );
    }
}

#[test]
fn drawing_resumes_after_popping_an_empty_clip() {
    let Some(off) = Offscreen::new("drawing_resumes_after_popping_an_empty_clip", 40, 40) else {
        return;
    };
    let buf = off.render(1.0, |canvas| {
        canvas.push_clip(rect_clip(0.0, 0.0, 20.0, 20.0));
        canvas.push_clip(rect_clip(30.0, 30.0, 40.0, 40.0));
        canvas.pop_clip();
        // Back inside the non-empty parent clip.
        canvas.fill_rect(Bounds::new(0.0, 0.0, 40.0, 40.0), WHITE);
        canvas.pop_clip();
    });
    assert_eq!(off.count_lit(&buf, 0..20, 0..20, 200), 400);
    assert_eq!(off.count_lit(&buf, 0..40, 0..40, 0), 400);
}

#[test]
fn scissor_scales_clip_by_dpi() {
    let Some(off) = Offscreen::new("scissor_scales_clip_by_dpi", 80, 80) else {
        return;
    };
    // 10..20 DIP at dpi 2.0 is 20..40 physical px.
    let buf = off.render(2.0, |canvas| {
        canvas.push_clip(rect_clip(10.0, 10.0, 20.0, 20.0));
        canvas.fill_rect(Bounds::new(0.0, 0.0, 40.0, 40.0), WHITE);
        canvas.pop_clip();
    });
    assert_eq!(off.count_lit(&buf, 20..40, 20..40, 200), 400);
    assert_eq!(off.count_lit(&buf, 0..80, 0..80, 0), 400);
}

#[test]
fn rounded_rect_coverage_is_full_inside_and_empty_outside() {
    let Some(off) = Offscreen::new(
        "rounded_rect_coverage_is_full_inside_and_empty_outside",
        40,
        40,
    ) else {
        return;
    };
    let buf = off.render(1.0, |canvas| {
        canvas.fill_rounded_rect(Bounds::new(5.0, 5.0, 35.0, 35.0), 8.0, &Paint::Solid(WHITE));
    });
    // Interior and edge midpoints are fully covered.
    assert_eq!(off.rgb(&buf, 20, 20), (255, 255, 255));
    assert_eq!(off.rgb(&buf, 20, 5).0, 255);
    assert_eq!(off.rgb(&buf, 5, 20).0, 255);
    // Outside the rect and inside the cut-off corner stay empty.
    assert_eq!(off.rgb(&buf, 2, 20).0, 0);
    assert_eq!(off.rgb(&buf, 5, 5).0, 0);
    // The corner arc is anti-aliased, not a hard step.
    let arc_edge = (5..20).map(|i| off.rgb(&buf, i, i).0).collect::<Vec<_>>();
    assert!(
        arc_edge.iter().any(|&v| v > 0 && v < 255),
        "corner diagonal must contain partial coverage: {arc_edge:?}"
    );
}

// --- ClipShape::BottomRounded (Task 11c) --------------------------------

/// A 40×40-DIP card at (10, 10) with 12-DIP bottom corners, in a 60×60-DIP
/// canvas.
const CARD: Bounds = Bounds::new(10.0, 10.0, 50.0, 50.0);
const CARD_RADIUS: f32 = 12.0;

fn bottom_rounded() -> ClipShape {
    ClipShape::BottomRounded {
        bounds: CARD,
        radius: CARD_RADIUS,
    }
}

/// Physical pixel for a DIP coordinate at `dpi`.
fn px(dip: f32, dpi: f32) -> usize {
    (dip * dpi) as usize
}

/// Probe pixels of the card at `dpi`, all in physical px: the two bottom
/// corners' outer region (inside the bounds, outside the arc) and points
/// that must stay covered (interior, bottom edge centre, square top
/// corners).
struct Probes {
    outside: [(usize, usize); 2],
    inside: [(usize, usize); 4],
}

fn probes(dpi: f32) -> Probes {
    let last = |dip: f32| px(dip, dpi) - 1;
    Probes {
        outside: [
            (px(CARD.left, dpi) + 1, last(CARD.bottom) - 1),
            (last(CARD.right) - 1, last(CARD.bottom) - 1),
        ],
        inside: [
            (px(30.0, dpi), px(30.0, dpi)),
            (px(30.0, dpi), last(CARD.bottom)),
            (px(CARD.left, dpi), px(CARD.top, dpi)),
            (last(CARD.right), px(CARD.top, dpi)),
        ],
    }
}

fn assert_rounded(off: &Offscreen, buf: &[u8], dpi: f32, what: &str) {
    let p = probes(dpi);
    for (x, y) in p.outside {
        assert_eq!(
            off.rgb(buf, x, y),
            (0, 0, 0),
            "{what} @dpi {dpi}: corner pixel ({x}, {y}) outside the arc must stay background"
        );
    }
    for (x, y) in p.inside {
        assert_eq!(
            off.rgb(buf, x, y),
            (255, 255, 255),
            "{what} @dpi {dpi}: pixel ({x}, {y}) inside the clip must be filled"
        );
    }
}

fn card_offscreen(test: &str, dpi: f32) -> Option<Offscreen> {
    let side = px(60.0, dpi);
    Offscreen::new(test, side, side)
}

#[test]
fn bottom_rounded_clip_rounds_fill_rect_corners() {
    for dpi in [1.0, 2.0] {
        let Some(off) = card_offscreen("bottom_rounded_clip_rounds_fill_rect_corners", dpi) else {
            return;
        };
        let buf = off.render(dpi, |canvas| {
            canvas.push_clip(bottom_rounded());
            canvas.fill_rect(CARD, WHITE);
            canvas.pop_clip();
        });
        assert_rounded(&off, &buf, dpi, "fill_rect");
        // The corner arc is anti-aliased, not a hard step.
        let (x0, y1) = (px(CARD.left, dpi), px(CARD.bottom, dpi) - 1);
        let arc_edge: Vec<u8> = (0..px(CARD_RADIUS, dpi))
            .map(|i| off.rgb(&buf, x0 + i, y1 - i).0)
            .collect();
        assert!(
            arc_edge.iter().any(|&v| v > 0 && v < 255),
            "@dpi {dpi}: corner diagonal must contain partial coverage: {arc_edge:?}"
        );
    }
}

#[test]
fn bottom_rounded_clip_rounds_sdf_and_arc_primitives() {
    for dpi in [1.0, 2.0] {
        let Some(off) = card_offscreen("bottom_rounded_clip_rounds_sdf_and_arc_primitives", dpi)
        else {
            return;
        };
        // A square rounded-rect fill (SDF pipeline) over the whole card.
        let buf = off.render(dpi, |canvas| {
            canvas.push_clip(bottom_rounded());
            canvas.fill_rounded_rect(CARD, 0.0, &Paint::Solid(WHITE));
            canvas.pop_clip();
        });
        assert_rounded(&off, &buf, dpi, "fill_rounded_rect");

        // A thick arc (solid pipeline, triangle strip) through both
        // bottom corners.
        let p = probes(dpi);
        let buf = off.render(dpi, |canvas| {
            canvas.push_clip(bottom_rounded());
            canvas.stroke_arc(
                Point::new(30.0, 30.0),
                20.0,
                0.0,
                std::f32::consts::TAU,
                WHITE,
                20.0,
            );
            canvas.pop_clip();
        });
        for (x, y) in p.outside {
            assert_eq!(
                off.rgb(&buf, x, y),
                (0, 0, 0),
                "stroke_arc @dpi {dpi}: corner pixel ({x}, {y}) must be clipped"
            );
        }
    }
}

#[test]
fn bottom_rounded_clip_rounds_text_quads() {
    for dpi in [1.0, 2.0] {
        let Some(off) = card_offscreen("bottom_rounded_clip_rounds_text_quads", dpi) else {
            return;
        };
        let font = off.font_loader.terminal_font("Menlo", 24.0).unwrap();
        // Full blocks hugging each bottom corner of the card.
        let draw_blocks = |canvas: &mut noriba_render::metal::MetalCanvas| {
            for (bounds, h_align) in [
                (Bounds::new(10.0, 30.0, 30.0, 50.0), HAlign::Leading),
                (Bounds::new(30.0, 30.0, 50.0, 50.0), HAlign::Trailing),
            ] {
                canvas.draw_text(&TextRun {
                    text: "\u{2588}",
                    font,
                    bounds,
                    color: WHITE,
                    h_align,
                    v_align: VAlign::Top,
                    wrap: false,
                    clip: false,
                    color_glyphs: false,
                });
            }
        };
        let p = probes(dpi);

        // Precondition: without the clip the glyphs do cover the corners.
        let buf = off.render(dpi, |canvas| draw_blocks(canvas));
        for (x, y) in p.outside {
            assert!(
                off.rgb(&buf, x, y).0 > 200,
                "precondition @dpi {dpi}: full block must cover corner pixel ({x}, {y})"
            );
        }

        let buf = off.render(dpi, |canvas| {
            canvas.push_clip(bottom_rounded());
            draw_blocks(canvas);
            canvas.pop_clip();
        });
        for (x, y) in p.outside {
            assert_eq!(
                off.rgb(&buf, x, y),
                (0, 0, 0),
                "draw_text @dpi {dpi}: corner pixel ({x}, {y}) must be clipped"
            );
        }
    }
}

#[test]
fn bottom_rounded_clip_survives_a_nested_rect_clip() {
    // ScaledTerminalRenderer pushes a Rect clip inside the preview card's
    // BottomRounded clip: the rounding must still apply underneath it.
    let dpi = 1.0;
    let Some(off) = card_offscreen("bottom_rounded_clip_survives_a_nested_rect_clip", dpi) else {
        return;
    };
    let buf = off.render(dpi, |canvas| {
        canvas.push_clip(bottom_rounded());
        canvas.push_clip(rect_clip(0.0, 0.0, 60.0, 60.0));
        canvas.fill_rect(CARD, WHITE);
        canvas.pop_clip();
        canvas.pop_clip();
    });
    assert_rounded(&off, &buf, dpi, "nested Rect clip");
}

#[test]
fn popping_bottom_rounded_clip_restores_square_corners() {
    for dpi in [1.0, 2.0] {
        let Some(off) = card_offscreen("popping_bottom_rounded_clip_restores_square_corners", dpi)
        else {
            return;
        };
        let buf = off.render(dpi, |canvas| {
            canvas.push_clip(bottom_rounded());
            canvas.pop_clip();
            canvas.fill_rect(CARD, WHITE);
            // A Rect clip over the same bounds keeps the corners square.
            canvas.push_clip(rect_clip(CARD.left, CARD.top, CARD.right, CARD.bottom));
            canvas.fill_rounded_rect(CARD, 0.0, &Paint::Solid(WHITE));
            canvas.pop_clip();
        });
        let p = probes(dpi);
        for (x, y) in p.outside.into_iter().chain(p.inside) {
            assert_eq!(
                off.rgb(&buf, x, y),
                (255, 255, 255),
                "@dpi {dpi}: pixel ({x}, {y}) must be filled once the rounded clip is popped"
            );
        }
    }
}

#[test]
fn rect_clip_output_is_identical_to_no_clip() {
    let Some(off) = Offscreen::new("rect_clip_output_is_identical_to_no_clip", 40, 40) else {
        return;
    };
    let unclipped = off.render(1.0, |canvas| draw_everything(canvas, 40.0));
    let clipped = off.render(1.0, |canvas| {
        canvas.push_clip(rect_clip(0.0, 0.0, 40.0, 40.0));
        draw_everything(canvas, 40.0);
        canvas.pop_clip();
    });
    assert!(
        unclipped == clipped,
        "a covering Rect clip must not change any pixel"
    );
}
