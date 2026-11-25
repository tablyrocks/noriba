//! #272: the rail tile draws a running project as the working spinner (split out of
//! `project_rail_tests.rs` to keep that file under the ~1,000 line guideline).

use super::tests::{bouncing, count_strokes, disc_of_width, draw_rail, rail};
use super::*;
use crate::widgets::{MotionPhase, SPINNER_PX};
use noriba_render::DrawCmd;

fn spinning(phase: f32) -> Option<RailMotion> {
    Some(RailMotion {
        bounce: None,
        spin: Some(MotionPhase(phase)),
    })
}

/// The `(track ring centre, arc centre, arc start)` of the single spinner in `cmds`.
fn spinner_of(cmds: &[DrawCmd]) -> (Bounds, noriba_render::Point, f32) {
    let ring = cmds
        .iter()
        .filter_map(|c| match c {
            DrawCmd::StrokeRoundedRect { bounds, .. }
                if bounds.right - bounds.left < SPINNER_PX + 1.0 =>
            {
                Some(*bounds)
            }
            _ => None,
        })
        .next_back()
        .expect("the spinner's track ring");
    let (center, start) = cmds
        .iter()
        .filter_map(|c| match c {
            DrawCmd::StrokeArc {
                center, start_rad, ..
            } => Some((*center, *start_rad)),
            _ => None,
        })
        .next_back()
        .expect("the spinner's arc");
    (ring, center, start)
}

#[test]
fn a_running_tile_spins_on_its_halo() {
    // #272: a working agent spins instead of hopping.
    let mut r = rail(1, 600.0);
    r.tiles[0].running = true;
    r.tiles[0].appeal = true;
    let tile = r.tile_rects()[0];
    let dot = ProjectRail::run_dot_rect(tile);
    let c = (dot.x + dot.width / 2.0, dot.y + dot.height / 2.0);
    let halo = ProjectRail::RUN_HALO_PX;

    let still = draw_rail(&r.clone().with_motion(None));
    let h = disc_of_width(&still, halo);
    assert!(((h.left + h.right) / 2.0 - c.0).abs() < 1e-3);
    assert!(
        ((h.top + h.bottom) / 2.0 - c.1).abs() < 1e-3,
        "no dy at rest"
    );

    // Tile border + the spinner's track ring + its arc, nothing else.
    assert_eq!(count_strokes(&still), 3);
    let (ring, arc_center, start0) = spinner_of(&still);
    assert!(((ring.left + ring.right) / 2.0 - c.0).abs() < 1e-3);
    assert!(((ring.top + ring.bottom) / 2.0 - c.1).abs() < 1e-3);
    assert!((arc_center.x - c.0).abs() < 1e-3 && (arc_center.y - c.1).abs() < 1e-3);

    let turned = draw_rail(&r.clone().with_motion(spinning(0.5)));
    let (_, _, start_half) = spinner_of(&turned);
    let d = (start_half - start0 - std::f32::consts::PI).rem_euclid(std::f32::consts::TAU);
    assert!(
        d < 1e-4 || d > std::f32::consts::TAU - 1e-4,
        "half a turn: {start0} -> {start_half}"
    );
    // Only the arc moved: the halo and the ring stay put.
    assert_eq!(disc_of_width(&turned, halo), h);
    assert_eq!(spinner_of(&turned).0, ring);

    // A bounce phase does not move anything.
    assert_eq!(draw_rail(&r.with_motion(bouncing())), still);
}

#[test]
fn a_still_running_tile_draws_the_spinner_at_twelve() {
    let mut r = rail(1, 600.0);
    r.tiles[0].running = true;
    let (_, _, start) = spinner_of(&draw_rail(&r.with_motion(None)));
    let d = (start - 3.0 * std::f32::consts::FRAC_PI_2).rem_euclid(std::f32::consts::TAU);
    assert!(
        d < 1e-4 || d > std::f32::consts::TAU - 1e-4,
        "start {start}"
    );
}

#[test]
fn the_spinner_stays_inside_the_list_clip() {
    let mut r = rail(1, 600.0);
    r.tiles[0].running = true;
    r.tiles[0].appeal = true;
    let list = r.list_rect();
    let (_, c, _) = spinner_of(&draw_rail(&r.with_motion(spinning(0.3))));
    let half = SPINNER_PX / 2.0;
    assert!(c.x - half >= list.x && c.x + half <= list.x + list.width);
    assert!(c.y - half >= list.y && c.y + half <= list.y + list.height);
}
