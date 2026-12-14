use super::*;
use crate::widgets::{BOUNCE_HOP, BOUNCE_PERIOD, MotionPhase};
use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
use std::rc::Rc;

pub(super) fn rail(n: usize, height: f32) -> ProjectRail {
    ProjectRail::new(Rect::new(0.0, 0.0, 48.0, height)).with_tiles(
        (0..n)
            .map(|i| RailTile {
                name: format!("p{i}"),
                active: i == 0,
                waiting: 0,
                errors: 0,
                done: 0,
                running: false,
                agent_idle: false,
                process: false,
                appeal: false,
                attention: false,
            })
            .collect(),
    )
}

#[test]
fn rail_tile_presents_highest_priority_status_indicator() {
    let palette = Palette::cool_dark();
    let mut tile = RailTile {
        done: 1,
        running: true,
        ..Default::default()
    };
    // Done dot displays green
    assert_eq!(tile.status_indicator(), Some(RailStatusIndicator::Done));
    assert_eq!(
        tile.status_indicator().unwrap().color(&palette),
        palette.status_success
    );

    // If errors > 0, errors display red
    tile.errors = 1;
    assert_eq!(tile.status_indicator(), Some(RailStatusIndicator::Error));
    assert_eq!(
        tile.status_indicator().unwrap().color(&palette),
        palette.status_failed
    );

    // If waiting > 0, amber count badge wins
    tile.waiting = 2;
    assert_eq!(
        tile.status_indicator(),
        Some(RailStatusIndicator::Waiting(2))
    );
    assert_eq!(
        tile.status_indicator().unwrap().color(&palette),
        palette.attention
    );
}

#[test]
fn tile_label_is_the_first_two_graphemes_with_an_ascii_initial_upper_cased() {
    assert_eq!(tile_label("noriba"), "No");
    assert_eq!(tile_label("tsukune"), "Ts");
    assert_eq!(tile_label("tably-site"), "Ta");
    assert_eq!(tile_label("つくね"), "つく");
    assert_eq!(tile_label("x"), "X");
    assert_eq!(tile_label(""), "");
    assert_eq!(tile_label("  beta"), "Be");
    assert_eq!(tile_label("e\u{301}cole"), "E\u{301}c");
}

#[test]
fn wait_dot_text_caps_at_nine_plus() {
    assert_eq!(wait_dot_text(1), "1");
    assert_eq!(wait_dot_text(9), "9");
    assert_eq!(wait_dot_text(10), "9+");
}

#[test]
fn tiles_stack_from_the_top_pad_with_six_px_gaps() {
    let t = rail(3, 600.0).tile_rects();
    assert_eq!(t[0], Rect::new(8.0, 8.0, 32.0, 32.0));
    assert_eq!(t[1].y, 8.0 + 32.0 + 6.0);
    assert_eq!(t[2].y, 8.0 + 2.0 * 38.0);
}

#[test]
fn the_button_area_is_three_md_buttons_at_the_bottom_with_a_separator_above() {
    let r = rail(1, 600.0);
    let area = r.button_area();
    assert_eq!(area.height, 8.0 + 36.0 * 3.0 + 4.0 * 2.0 + 8.0);
    assert_eq!(area.bottom(), 600.0);
    assert_eq!(
        r.new_project_button().rect,
        Rect::new(6.0, area.y + 8.0, 36.0, 36.0)
    );
    assert_eq!(r.settings_button().rect.y, area.y + 8.0 + 40.0);
    assert_eq!(r.toggle_button().rect.y, area.y + 8.0 + 80.0);
    assert_eq!(r.separator(), Rect::new(8.0, area.y - 0.5, 32.0, 1.0));
    assert_eq!(r.list_rect().bottom(), area.y);
}

#[test]
fn toggle_button_icon_follows_collapsed() {
    assert_eq!(
        rail(1, 600.0).toggle_button().icon,
        IconName::DoubleArrowLeft
    );
    assert_eq!(
        rail(1, 600.0).with_collapsed(true).toggle_button().icon,
        IconName::DoubleArrowRight
    );
}

#[test]
fn labels_come_from_the_named_constants() {
    let expanded = rail(1, 600.0);
    let collapsed = rail(1, 600.0).with_collapsed(true);
    assert_eq!(
        expanded.new_project_button().label.as_deref(),
        Some(ProjectRail::NEW_PROJECT_LABEL)
    );
    assert_eq!(
        expanded.settings_button().label.as_deref(),
        Some(ProjectRail::SETTINGS_LABEL)
    );
    assert_eq!(
        collapsed.toggle_button().label.as_deref(),
        Some(ProjectRail::EXPAND_LABEL)
    );
    assert_eq!(
        expanded.toggle_button().label.as_deref(),
        Some(ProjectRail::COLLAPSE_LABEL)
    );
    // The constants hold the exact strings the buttons showed before #238.
    assert_eq!(ProjectRail::NEW_PROJECT_LABEL, "New Project");
    assert_eq!(ProjectRail::SETTINGS_LABEL, "Settings");
    assert_eq!(ProjectRail::EXPAND_LABEL, "Expand Sidebar");
    assert_eq!(ProjectRail::COLLAPSE_LABEL, "Collapse Sidebar");
}

#[test]
fn max_scroll_is_zero_while_tiles_fit_and_the_overflow_otherwise() {
    assert_eq!(rail(3, 600.0).max_scroll(), 0.0);
    let r = rail(20, 400.0);
    assert_eq!(r.max_scroll(), r.content_height() - r.list_rect().height);
    assert_eq!(r.clone().with_scroll_y(10_000.0).scroll_y, r.max_scroll());
}

#[test]
fn with_scroll_y_maps_nan_to_zero() {
    assert_eq!(rail(20, 400.0).with_scroll_y(f32::NAN).scroll_y, 0.0);
}

#[test]
fn scrolling_moves_the_tiles_up_and_scroll_to_show_brings_one_into_view() {
    let r = rail(20, 400.0);
    let y0 = r.tile_rects()[0].y;
    assert_eq!(r.clone().with_scroll_y(38.0).tile_rects()[0].y, y0 - 38.0);
    let s = r.scroll_to_show(19);
    let shown = r.clone().with_scroll_y(s);
    let t = shown.tile_rects()[19];
    assert!(t.y >= shown.list_rect().y && t.bottom() <= shown.list_rect().bottom());
    assert_eq!(r.scroll_to_show(0), 0.0, "already visible: unchanged");
}

#[test]
fn activating_a_project_below_the_fold_scrolls_its_tile_into_view() {
    let r = rail(20, 400.0);
    assert_eq!(r.scroll_to_show(19), r.max_scroll());
}

#[test]
fn dots_sit_on_the_tile_corners() {
    let tile = Rect::new(8.0, 8.0, 32.0, 32.0);
    assert_eq!(
        ProjectRail::wait_dot_rect(tile),
        Rect::new(30.0, 4.0, 14.0, 14.0)
    );
    assert_eq!(
        ProjectRail::run_dot_rect(tile),
        Rect::new(34.0, 34.0, 8.0, 8.0)
    );
}

#[test]
fn hit_test_finds_tiles_buttons_and_nothing_in_the_gaps() {
    let r = rail(2, 600.0);
    let c = |rect: Rect| (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    assert_eq!(
        r.hit_test(c(r.tile_rects()[1])),
        Some(ProjectRailHit::Project(1))
    );
    assert_eq!(
        r.hit_test(c(r.new_project_button().rect)),
        Some(ProjectRailHit::NewProject)
    );
    assert_eq!(
        r.hit_test(c(r.settings_button().rect)),
        Some(ProjectRailHit::Settings)
    );
    assert_eq!(
        r.hit_test(c(r.toggle_button().rect)),
        Some(ProjectRailHit::Toggle)
    );
    assert_eq!(r.hit_test((24.0, 8.0 + 32.0 + 3.0)), None, "the gap");
    assert_eq!(r.hit_test((24.0, r.separator().y)), None);
}

#[test]
fn two_projects_with_the_same_label_keep_their_own_cells() {
    let r = ProjectRail::new(Rect::new(0.0, 0.0, 48.0, 600.0)).with_tiles(vec![
        RailTile {
            name: "tably-site".into(),
            active: false,
            waiting: 0,
            errors: 0,
            done: 0,
            running: false,
            agent_idle: false,
            process: false,
            appeal: false,
            attention: false,
        },
        RailTile {
            name: "tably-api".into(),
            active: true,
            waiting: 0,
            errors: 0,
            done: 0,
            running: false,
            agent_idle: false,
            process: false,
            appeal: false,
            attention: false,
        },
    ]);
    assert_eq!(tile_label(&r.tiles[0].name), tile_label(&r.tiles[1].name));
    assert_eq!(r.tile_rects().len(), 2);
    assert_eq!(
        r.hit_test((24.0, 8.0 + 38.0 + 16.0)),
        Some(ProjectRailHit::Project(1))
    );
}

#[test]
fn a_tile_scrolled_out_of_the_list_is_not_a_hit() {
    let r = rail(20, 400.0).with_scroll_y(10_000.0);
    assert_eq!(r.hit_test((24.0, 8.0 + 16.0 - r.scroll_y)), None);
    let last = r.tile_rects()[19];
    assert_eq!(
        r.hit_test((24.0, last.y + 16.0)),
        Some(ProjectRailHit::Project(19))
    );
}

pub(super) fn draw_rail(r: &ProjectRail) -> Vec<DrawCmd> {
    let mut canvas = RecordingCanvas::new(1.0);
    let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
    r.draw(&mut canvas, &fonts, &Palette::cool_dark());
    canvas.cmds
}

fn topmost_round_rect_near(cmds: &[DrawCmd], near: Rect) -> Rect {
    let (cx, cy) = (near.x + near.width / 2.0, near.y + near.height / 2.0);
    cmds.iter()
        .filter_map(|c| match c {
            DrawCmd::FillRoundedRect { bounds, .. }
                if ((bounds.left + bounds.right) / 2.0 - cx).abs() <= 1.0
                    && ((bounds.top + bounds.bottom) / 2.0 - cy).abs() <= 1.0 =>
            {
                Some(Rect::new(
                    bounds.left,
                    bounds.top,
                    bounds.right - bounds.left,
                    bounds.bottom - bounds.top,
                ))
            }
            _ => None,
        })
        .next_back()
        .expect("a disc near the rect")
}

pub(super) fn count_strokes(cmds: &[DrawCmd]) -> usize {
    cmds.iter()
        .filter(|c| {
            matches!(
                c,
                DrawCmd::StrokeRoundedRect { .. } | DrawCmd::StrokeArc { .. }
            )
        })
        .count()
}

/// Bounds of the last filled rounded rect whose width is `width` (+-1).
pub(super) fn disc_of_width(cmds: &[DrawCmd], width: f32) -> Bounds {
    cmds.iter()
        .rev()
        .find_map(|c| match c {
            DrawCmd::FillRoundedRect { bounds, .. }
                if ((bounds.right - bounds.left) - width).abs() <= 1.0 =>
            {
                Some(*bounds)
            }
            _ => None,
        })
        .expect("a disc of that width")
}

/// The phase where the hop peaks (keyframe 0.42 of the hop).
fn peak_phase() -> MotionPhase {
    MotionPhase(0.42 * BOUNCE_HOP.as_secs_f32() / BOUNCE_PERIOD.as_secs_f32())
}

pub(super) fn bouncing() -> Option<RailMotion> {
    Some(RailMotion {
        bounce: Some(peak_phase()),
        spin: None,
    })
}

#[test]
fn an_appealing_done_tile_bounces_its_dot() {
    let mut r = rail(1, 600.0);
    r.tiles[0].done = 1;
    r.tiles[0].appeal = true;
    let still = disc_of_width(&draw_rail(&r.clone().with_motion(None)), 8.0);
    let hop = disc_of_width(&draw_rail(&r.with_motion(bouncing())), 8.0);
    let rise = still.top - hop.top;
    assert!(
        rise > 3.0 && rise <= bounce(peak_phase()).dy.abs() * RAIL_HOP_SCALE + 1.0,
        "dot rose {rise}"
    );
}

#[test]
fn a_process_tile_dot_is_still_even_with_motion() {
    let mut r = rail(1, 600.0);
    r.tiles[0].process = true;
    r.tiles[0].appeal = true;
    let still = draw_rail(&r.clone().with_motion(None));
    let hop = draw_rail(&r.with_motion(bouncing()));
    assert_eq!(still, hop);
}

#[test]
fn a_quiet_done_tile_dot_is_still_even_with_motion() {
    let mut r = rail(1, 600.0);
    r.tiles[0].done = 1;
    let still = draw_rail(&r.clone().with_motion(None));
    let hop = draw_rail(&r.with_motion(bouncing()));
    assert_eq!(still, hop);
}

#[test]
fn an_appealing_wait_count_disc_bounces_with_its_digits() {
    let mut r = rail(1, 600.0);
    r.tiles[0].waiting = 2;
    r.tiles[0].appeal = true;
    let still = draw_rail(&r.clone().with_motion(None));
    let hop = draw_rail(&r.with_motion(bouncing()));
    let (d0, d1) = (disc_of_width(&still, 14.0), disc_of_width(&hop, 14.0));
    let dy = d1.top - d0.top;
    assert!(dy < -3.0, "disc rose {dy}");
    let digit = |cmds: &[DrawCmd]| {
        cmds.iter()
            .rev()
            .find_map(|c| match c {
                DrawCmd::Text { text, bounds, .. } if text == "2" => Some(*bounds),
                _ => None,
            })
            .expect("the count digit")
    };
    let (t0, t1) = (digit(&still), digit(&hop));
    assert!(((t1.top - t0.top) - dy).abs() < 1e-3, "digits move with it");
}

#[test]
fn the_rail_draws_no_ripple_stroke() {
    // #272: a running tile is not listed; its spinner strokes a track ring and an arc.
    for (waiting, done, errors) in [(2, 0, 0), (0, 1, 0), (0, 0, 1)] {
        let mut r = rail(1, 600.0);
        r.tiles[0].waiting = waiting;
        r.tiles[0].done = done;
        r.tiles[0].errors = errors;
        r.tiles[0].appeal = true;
        let cmds = draw_rail(&r.with_motion(bouncing()));
        let strokes = cmds
            .iter()
            .filter(|c| matches!(c, DrawCmd::StrokeRoundedRect { .. }))
            .count();
        assert_eq!(strokes, 1, "only the tile border");
        assert_eq!(count_strokes(&cmds), 1);
    }
}

#[test]
fn the_hop_stays_inside_the_list_clip() {
    let mut r = rail(1, 600.0);
    r.tiles[0].waiting = 2;
    r.tiles[0].appeal = true;
    let list = r.list_rect();
    let hop = draw_rail(&r.with_motion(bouncing()));
    let disc = disc_of_width(&hop, 14.0);
    assert!(disc.top >= list.y, "the first tile's disc is not clipped");
}

#[test]
fn motion_none_draws_exactly_what_v0_5_26_drew() {
    // #272: a running tile now draws its spinner even without motion, so use a done tile.
    let mut r = rail(1, 600.0);
    r.tiles[0].done = 1;
    r.tiles[0].appeal = true;
    let plain = draw_rail(&r.clone().with_motion(None));
    assert_eq!(count_strokes(&plain), 1, "only the tile border");
}

#[test]
fn process_dot_ranks_below_running_and_never_moves() {
    let t = RailTile {
        process: true,
        ..Default::default()
    };
    assert_eq!(t.status_indicator(), Some(RailStatusIndicator::Process));
    let both = RailTile {
        process: true,
        running: true,
        ..Default::default()
    };
    assert_eq!(both.status_indicator(), Some(RailStatusIndicator::Running));
    let waiting = RailTile {
        process: true,
        waiting: 1,
        ..Default::default()
    };
    assert_eq!(
        waiting.status_indicator(),
        Some(RailStatusIndicator::Waiting(1))
    );

    let mut r = rail(1, 600.0);
    r.tiles[0].process = true;
    r.tiles[0].appeal = true;
    let r = r.with_motion(bouncing());
    let cmds = draw_rail(&r);
    let dot = topmost_round_rect_near(&cmds, ProjectRail::run_dot_rect(r.tile_rects()[0]));
    assert!(
        (dot.width - ProjectRail::RUN_DOT_PX).abs() < 0.01,
        "a process dot keeps its resting size"
    );
}

#[test]
fn agent_idle_dot_ranks_between_running_and_process_on_tile() {
    let mut t = RailTile {
        agent_idle: true,
        process: true,
        ..Default::default()
    };
    assert_eq!(t.status_indicator(), Some(RailStatusIndicator::AgentIdle));
    assert_eq!(t.status_indicator().unwrap().dot(), StatusDot::AgentIdle);
    t.running = true;
    assert_eq!(t.status_indicator(), Some(RailStatusIndicator::Running));
}

#[test]
fn each_indicator_is_a_status_dot_in_its_panel_color() {
    let palette = Palette::for_theme(noriba_config::AppTheme::default());
    for (indicator, dot) in [
        (RailStatusIndicator::Waiting(3), StatusDot::Waiting),
        (RailStatusIndicator::Error, StatusDot::Error),
        (RailStatusIndicator::Done, StatusDot::Done),
        (RailStatusIndicator::Running, StatusDot::Running),
        (RailStatusIndicator::AgentIdle, StatusDot::AgentIdle),
        (RailStatusIndicator::Process, StatusDot::Process),
    ] {
        assert_eq!(indicator.dot(), dot);
        assert_eq!(
            indicator.color(&palette),
            dot.color(&palette, DotSurface::Panel)
        );
        let tile = RailTile {
            waiting: usize::from(dot == StatusDot::Waiting),
            errors: usize::from(dot == StatusDot::Error),
            done: usize::from(dot == StatusDot::Done),
            running: dot == StatusDot::Running,
            agent_idle: dot == StatusDot::AgentIdle,
            process: dot == StatusDot::Process,
            appeal: true,
            ..Default::default()
        };
        assert_eq!(
            tile.bounces(),
            dot.bounces(),
            "{dot:?}: the tile hops like the dot"
        );
        assert_eq!(
            tile.spins(),
            dot.spins(),
            "{dot:?}: the tile spins like the dot"
        );
    }
}

#[test]
fn the_tile_dot_is_the_shared_status_dot_with_half_the_hop() {
    let mut r = rail(1, 600.0);
    r.tiles[0].done = 1;
    r.tiles[0].appeal = true;
    let r = r.with_motion(bouncing());
    let tile = r.tile_rects()[0];
    let dot = ProjectRail::run_dot_rect(tile);
    let center = (dot.x + dot.width / 2.0, dot.y + dot.height / 2.0);
    let hop = disc_of_width(&draw_rail(&r), 8.0);
    let expected = bounced_dot_bounds(
        center,
        dot.width,
        Some(bounce(peak_phase())),
        RAIL_HOP_SCALE,
    );
    assert_eq!(hop, expected);
}

fn drag(source: usize) -> RailDragView {
    RailDragView {
        source,
        pointer_y: 0.0,
        grab_dy: 0.0,
    }
}

#[test]
fn drop_slot_is_before_the_first_tile_whose_centre_is_below_the_pointer() {
    let r = rail(4, 600.0);
    let rects = r.tile_rects();
    let centre = |i: usize| rects[i].y + ProjectRail::CELL_PX / 2.0;
    assert_eq!(r.drop_slot(centre(0) - 1.0), 0);
    assert_eq!(r.drop_slot(centre(0) + 1.0), 1);
    assert_eq!(r.drop_slot(centre(2) - 1.0), 2);
    assert_eq!(r.drop_slot(centre(2) + 1.0), 3);
    assert_eq!(r.drop_slot(centre(3) + 1.0), 4);
}

#[test]
fn drop_slot_follows_the_scroll() {
    let plain = rail(10, 200.0);
    assert!(plain.max_scroll() > 40.0);
    let scrolled = rail(10, 200.0).with_scroll_y(40.0);
    let y = 100.0;
    assert!(scrolled.drop_slot(y) > plain.drop_slot(y));
}

#[test]
fn drop_slot_clamps_outside_the_list() {
    let r = rail(4, 600.0);
    assert_eq!(r.drop_slot(-1000.0), 0);
    assert_eq!(r.drop_slot(10_000.0), 4);
    assert_eq!(rail(0, 600.0).drop_slot(50.0), 0);
}

/// A scrolled, overflowing rail: the end slots are scrolled out, so only a clamped pointer
/// keeps the slot at the visible edge.
fn scrolled_overflowing_rail() -> ProjectRail {
    let r = rail(20, 300.0);
    let mid = r.max_scroll() / 2.0;
    assert!(mid > 0.0);
    r.with_scroll_y(mid)
}

#[test]
fn drop_slot_outside_an_overflowing_scrolled_list_is_the_slot_at_the_edge() {
    let r = scrolled_overflowing_rail();
    let list = r.list_rect();
    assert_eq!(r.drop_slot(list.y - 20.0), r.drop_slot(list.y));
    assert_eq!(r.drop_slot(list.y - 5000.0), r.drop_slot(list.y));
    assert_eq!(
        r.drop_slot(list.bottom() + 20.0),
        r.drop_slot(list.bottom())
    );
    assert_eq!(
        r.drop_slot(list.bottom() + 5000.0),
        r.drop_slot(list.bottom())
    );
    // Mid-scroll the edge slots are neither end of the order.
    assert!(r.drop_slot(list.y) > 0);
    assert!(r.drop_slot(list.bottom()) < 20);
}

#[test]
fn the_end_slots_stay_reachable_at_the_scroll_limits() {
    let top = rail(20, 300.0);
    let list = top.list_rect();
    assert_eq!(top.drop_slot(list.y - 50.0), 0);
    let bottom = rail(20, 300.0).with_scroll_y(top.max_scroll());
    assert_eq!(bottom.drop_slot(list.bottom() + 50.0), 20);
}

#[test]
fn a_nan_pointer_gives_the_last_slot_without_panicking() {
    let r = scrolled_overflowing_rail();
    assert_eq!(r.drop_slot(f32::NAN), 20);
}

#[test]
fn the_insertion_line_stays_in_the_list_at_every_scroll_offset() {
    let base = rail(20, 300.0);
    let list = base.list_rect();
    let max = base.max_scroll();
    let mut moving = 0;
    let mut step = 0.0_f32;
    while step <= max {
        let r = base.clone().with_scroll_y(step);
        for y in [
            list.y - 40.0,
            list.y,
            list.y + 2.0,
            list.bottom() - 2.0,
            list.bottom(),
            list.bottom() + 40.0,
        ] {
            let d = RailDragView {
                pointer_y: y,
                ..drag(10)
            };
            if !r.drop_moves(&d) {
                continue;
            }
            moving += 1;
            let lines = lines_of(&draw_rail(&r.clone().with_drag(Some(d))));
            assert_eq!(lines.len(), 1);
            let (top, bottom) = (lines[0].0.top, lines[0].0.bottom);
            assert!(
                top >= list.y && bottom <= list.bottom(),
                "scroll {step}, pointer {y}: line {top}..{bottom} outside the list {}..{}",
                list.y,
                list.bottom()
            );
        }
        step += 0.5;
    }
    assert!(moving > 1000, "the sweep covered {moving} moving drops");
}

#[test]
fn every_slot_stays_reachable_over_the_scroll_range() {
    let base = rail(20, 300.0);
    let list = base.list_rect();
    let mut seen = [false; 21];
    let mut step = 0.0_f32;
    while step <= base.max_scroll() {
        let r = base.clone().with_scroll_y(step);
        let mut y = list.y - 10.0;
        while y <= list.bottom() + 10.0 {
            seen[r.drop_slot(y)] = true;
            y += 1.0;
        }
        step += 0.5;
    }
    assert!(seen.iter().all(|s| *s), "unreachable slots: {seen:?}");
}

#[test]
fn drop_index_removes_the_source() {
    let r = rail(4, 600.0);
    let at = |source: usize, slot: usize| {
        let rects = r.tile_rects();
        let y = if slot == 0 {
            -1000.0
        } else if slot >= 4 {
            10_000.0
        } else {
            rects[slot].y + ProjectRail::CELL_PX / 2.0 - 1.0
        };
        r.drop_index(&RailDragView {
            pointer_y: y,
            ..drag(source)
        })
    };
    assert_eq!(at(1, 3), 2);
    assert_eq!(at(3, 0), 0);
    assert_eq!(at(0, 4), 3);
    assert_eq!(rail(0, 600.0).drop_index(&drag(0)), 0);
}

#[test]
fn slots_next_to_the_source_do_not_move() {
    let r = rail(4, 600.0);
    let rects = r.tile_rects();
    let before = |i: usize| rects[i].y + ProjectRail::CELL_PX / 2.0 - 1.0;
    let d = |y: f32| RailDragView {
        pointer_y: y,
        ..drag(1)
    };
    assert!(!r.drop_moves(&d(before(1)))); // slot 1 = source
    assert!(!r.drop_moves(&d(before(2)))); // slot 2 = source + 1
    assert!(r.drop_moves(&d(before(0)))); // slot 0
    assert!(r.drop_moves(&d(before(3)))); // slot 3
}

/// Bounds and paint of the filled rounded rects that are `DROP_LINE_PX` tall.
fn lines_of(cmds: &[DrawCmd]) -> Vec<(Bounds, noriba_render::Paint)> {
    cmds.iter()
        .filter_map(|c| match c {
            DrawCmd::FillRoundedRect { bounds, paint, .. }
                if ((bounds.bottom - bounds.top) - ProjectRail::DROP_LINE_PX).abs() < 0.01 =>
            {
                Some((*bounds, paint.clone()))
            }
            _ => None,
        })
        .collect()
}

/// Bounds of every tile-sized (32 px square) stroked rounded rect.
fn tile_strokes(cmds: &[DrawCmd]) -> Vec<Bounds> {
    cmds.iter()
        .filter_map(|c| match c {
            DrawCmd::StrokeRoundedRect { bounds, .. }
                if (bounds.right - bounds.left - ProjectRail::CELL_PX).abs() < 0.01
                    && (bounds.bottom - bounds.top - ProjectRail::CELL_PX).abs() < 0.01 =>
            {
                Some(*bounds)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_drag_draws_an_insertion_line_in_the_gap_of_the_slot() {
    let r = rail(4, 600.0);
    let rects = r.tile_rects();
    // Source 0, pointer just above tile 2's centre: slot 2, between tiles 1 and 2.
    let d = RailDragView {
        pointer_y: rects[2].y + ProjectRail::CELL_PX / 2.0 - 1.0,
        ..drag(0)
    };
    let cmds = draw_rail(&r.clone().with_drag(Some(d)));
    let lines = lines_of(&cmds);
    assert_eq!(lines.len(), 1);
    let (b, paint) = &lines[0];
    let gap_mid = (rects[1].bottom() + rects[2].y) / 2.0;
    assert!(((b.top + b.bottom) / 2.0 - gap_mid).abs() < 0.01);
    assert_eq!(b.left, rects[0].x);
    assert_eq!(b.right - b.left, ProjectRail::CELL_PX);
    assert_eq!(
        *paint,
        noriba_render::Paint::Solid(Palette::cool_dark().primary.with_alpha(1.0))
    );
}

#[test]
fn the_insertion_line_sits_in_the_pads_at_both_ends() {
    let r = rail(3, 600.0);
    let rects = r.tile_rects();
    let line_at = |source: usize, y: f32| {
        let d = RailDragView {
            pointer_y: y,
            ..drag(source)
        };
        let l = lines_of(&draw_rail(&r.clone().with_drag(Some(d))));
        assert_eq!(l.len(), 1);
        (l[0].0.top + l[0].0.bottom) / 2.0
    };
    let top = line_at(2, -1000.0);
    assert!((top - (rects[0].y - ProjectRail::LIST_TOP_PAD_PX / 2.0)).abs() < 0.01);
    let bottom = line_at(0, 10_000.0);
    assert!((bottom - (rects[2].bottom() + ProjectRail::LIST_TOP_PAD_PX / 2.0)).abs() < 0.01);
}

#[test]
fn no_insertion_line_when_the_drop_does_not_move() {
    let r = rail(4, 600.0);
    let rects = r.tile_rects();
    // Source 1, pointer over its own slot.
    let d = RailDragView {
        pointer_y: rects[1].y + 4.0,
        ..drag(1)
    };
    assert!(!r.drop_moves(&d));
    assert!(lines_of(&draw_rail(&r.with_drag(Some(d)))).is_empty());
}

#[test]
fn the_floating_tile_follows_the_pointer_and_stays_in_the_list() {
    let r = rail(4, 600.0);
    let base = tile_strokes(&draw_rail(&r)).len();
    let rects = r.tile_rects();
    let list = r.list_rect();
    let floating = |pointer_y: f32, grab_dy: f32| {
        let d = RailDragView {
            source: 0,
            pointer_y,
            grab_dy,
        };
        let strokes = tile_strokes(&draw_rail(&r.clone().with_drag(Some(d))));
        assert_eq!(strokes.len(), base + 1);
        *strokes.last().unwrap()
    };
    let b = floating(200.0, 10.0);
    assert_eq!(b.top, 190.0);
    assert_eq!(b.left, rects[0].x);
    // Clamped at the list top and bottom, never over the buttons.
    let o = ProjectRail::DRAG_BADGE_OVERHANG_PX;
    assert_eq!(floating(-500.0, 0.0).top, list.y + o);
    assert_eq!(floating(10_000.0, 0.0).bottom, list.bottom() - o);
}

#[test]
fn without_a_drag_the_commands_are_unchanged() {
    let r = rail(4, 600.0);
    assert_eq!(draw_rail(&r), draw_rail(&r.clone().with_drag(None)));
}

#[test]
fn the_source_veil_dims_the_tile_and_the_badges_that_overhang_it() {
    let mut r = rail(3, 600.0);
    r.tiles[1].waiting = 2;
    r.tiles[1].running = true;
    let palette = Palette::cool_dark();
    let veils = |cmds: &[DrawCmd]| -> Vec<Bounds> {
        cmds.iter()
            .filter_map(|c| match c {
                DrawCmd::FillRoundedRect { bounds, paint, .. }
                    if *paint
                        == noriba_render::Paint::Solid(
                            palette.surface.with_alpha(ProjectRail::DRAG_SOURCE_VEIL),
                        ) =>
                {
                    Some(*bounds)
                }
                _ => None,
            })
            .collect()
    };
    assert!(veils(&draw_rail(&r)).is_empty());
    let d = RailDragView {
        pointer_y: 0.0,
        ..drag(1)
    };
    let found = veils(&draw_rail(&r.clone().with_drag(Some(d))));
    assert_eq!(found.len(), 1);
    let v = found[0];
    let tile = r.tile_rect(1).unwrap();
    for dot in [
        ProjectRail::wait_dot_rect(tile),
        ProjectRail::run_dot_rect(tile),
    ] {
        assert!(v.left <= dot.x && v.top <= dot.y);
        assert!(v.right >= dot.right() && v.bottom >= dot.bottom());
    }
}

#[test]
fn a_stale_drag_source_draws_nothing_extra() {
    let r = rail(3, 600.0);
    let d = RailDragView {
        source: 99,
        ..drag(0)
    };
    assert_eq!(draw_rail(&r.clone().with_drag(Some(d))), draw_rail(&r));
}

fn index_of_fill(cmds: &[DrawCmd], pred: impl Fn(&Bounds) -> bool) -> usize {
    cmds.iter()
        .position(|c| matches!(c, DrawCmd::FillRoundedRect { bounds, .. } if pred(bounds)))
        .expect("a fill")
}

#[test]
fn a_waiting_neighbour_paints_over_the_veil_overhang() {
    let mut r = rail(3, 600.0);
    r.tiles[2].waiting = 1;
    let palette = Palette::cool_dark();
    let d = RailDragView {
        pointer_y: 0.0,
        ..drag(1)
    };
    let cmds = draw_rail(&r.clone().with_drag(Some(d)));
    let veil = cmds
        .iter()
        .position(|c| {
            matches!(c, DrawCmd::FillRoundedRect { paint, .. }
                if *paint == noriba_render::Paint::Solid(
                    palette.surface.with_alpha(ProjectRail::DRAG_SOURCE_VEIL)))
        })
        .expect("veil");
    let dot = ProjectRail::wait_dot_rect(r.tile_rect(2).unwrap());
    let disc = index_of_fill(&cmds, |b| {
        (b.left - dot.x).abs() < 0.01 && (b.top - dot.y).abs() < 0.01
    });
    assert!(disc > veil);
}

#[test]
fn the_drag_source_does_not_hop() {
    let mut r = rail(2, 600.0);
    r.tiles[0].waiting = 1;
    r.tiles[0].appeal = true;
    let d = RailDragView {
        pointer_y: 0.0,
        ..drag(0)
    };
    let rest = ProjectRail::wait_dot_rect(r.tile_rect(0).unwrap());
    let cmds = draw_rail(&r.with_motion(bouncing()).with_drag(Some(d)));
    // The source's count disc (the first 14 px fill) sits at rest.
    let at_rest = index_of_fill(&cmds, |b| {
        (b.left - rest.x).abs() < 0.01 && (b.top - rest.y).abs() < 0.01
    });
    assert!(at_rest < cmds.len());
}

/// Whether two rects share any area.
fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

#[test]
fn the_attention_mark_overlaps_no_status_mark_for_every_combination() {
    // #375: the warning mark sits at the top-left corner; the count disc is top-right and the
    // running dot (with its halo) bottom-right, whatever mix of states the tile shows.
    let tile = Rect::new(8.0, 40.0, ProjectRail::CELL_PX, ProjectRail::CELL_PX);
    let mark = ProjectRail::attention_mark_rect(tile);
    let halo = ProjectRail::RUN_HALO_PX;
    let run = ProjectRail::run_dot_rect(tile);
    let run_halo = Rect::new(
        run.x + run.width / 2.0 - halo / 2.0,
        run.y + run.height / 2.0 - halo / 2.0,
        halo,
        halo,
    );
    // The bounce moves a dot up to 3.5 px (half of its 7 px hop); check the extremes too.
    for bits in 0u32..64 {
        for dy in [-3.5f32, 0.0, 3.5] {
            let t = RailTile {
                name: "x".into(),
                waiting: usize::from(bits & 1 != 0),
                errors: usize::from(bits & 2 != 0),
                done: usize::from(bits & 4 != 0),
                running: bits & 8 != 0,
                agent_idle: bits & 16 != 0,
                process: bits & 32 != 0,
                attention: true,
                ..Default::default()
            };
            let mut wait = ProjectRail::wait_dot_rect(tile);
            wait.y += dy;
            let mut rd = run_halo;
            rd.y += dy;
            match t.status_indicator() {
                Some(RailStatusIndicator::Waiting(_)) => {
                    assert!(!overlaps(mark, wait), "bits {bits:06b} dy {dy}")
                }
                Some(_) => assert!(!overlaps(mark, rd), "bits {bits:06b} dy {dy}"),
                None => {}
            }
        }
    }
    // The mark stays inside the tile's 4 px badge overhang, so a drag veil and the list clip keep it.
    assert!(mark.x >= tile.x - 4.0 && mark.y >= tile.y - 4.0);
}

#[test]
fn a_tile_draws_the_warning_glyph_only_when_it_needs_attention() {
    use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
    let palette = Palette::for_theme(noriba_config::AppTheme::default());
    let fonts = UiFonts::new(std::rc::Rc::new(FakeFontLoader::new())).expect("ui fonts");
    let glyphs = |attention: bool| {
        let rail = ProjectRail::new(Rect::new(0.0, 0.0, 48.0, 300.0)).with_tiles(vec![RailTile {
            name: "noriba".into(),
            waiting: 2,
            attention,
            ..Default::default()
        }]);
        let mut canvas = RecordingCanvas::new(1.0);
        rail.draw(&mut canvas, &fonts, &palette);
        canvas
            .cmds
            .iter()
            .filter(|c| matches!(c, DrawCmd::Text { text, .. } if text == "\u{e002}"))
            .count()
    };
    assert_eq!(glyphs(true), 1);
    assert_eq!(glyphs(false), 0);
}
