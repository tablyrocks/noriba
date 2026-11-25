//! Badge-stack, tint and dot tests of `TerminalListItem`, split out of `terminal_list_item.rs` (Directive 4).

use super::*;
use crate::widgets::status_badges::StatusDot;

#[test]
fn elision_margin_grows_with_visible_badge_count() {
    let none = TerminalBadges {
        viewer_unseen: false,
        running: false,
        agent_idle: false,
        process: false,
        attention: None,
        bell: false,
        failed: false,
        dead: false,
        messaging_badge: None,
        remote: None,
        stale: false,
    };
    let one = TerminalBadges {
        bell: true,
        ..TerminalBadges::default()
    };
    let three = TerminalBadges {
        bell: true,
        dead: true,
        viewer_unseen: true,
        ..TerminalBadges::default()
    };
    assert!(elision_margin_for(one) > elision_margin_for(none));
    assert!(elision_margin_for(three) > elision_margin_for(one));
}

#[test]
fn elision_margin_is_zero_when_no_badges_visible() {
    let none = TerminalBadges {
        viewer_unseen: false,
        running: false,
        agent_idle: false,
        process: false,
        attention: None,
        bell: false,
        failed: false,
        dead: false,
        messaging_badge: None,
        remote: None,
        stale: false,
    };
    // The badge stack takes nothing without badges.
    assert_eq!(elision_margin_for(none), 0);
}

#[test]
fn elision_margin_adds_20_per_badge() {
    // 16px icon + 4px gap = 20px per badge
    let one = TerminalBadges {
        bell: true,
        ..TerminalBadges::default()
    };
    assert_eq!(elision_margin_for(one), 20);
    let two = TerminalBadges {
        bell: true,
        dead: true,
        ..TerminalBadges::default()
    };
    assert_eq!(elision_margin_for(two), 40);
}

#[test]
fn with_badges_mirrors_bell_onto_has_unread_bell() {
    let i = TerminalListItem::new(Rect::new(0.0, 0.0, 220.0, TerminalListItem::HEIGHT_PX), "x")
        .with_badges(TerminalBadges {
            viewer_unseen: false,
            running: false,
            agent_idle: false,
            process: false,
            attention: None,
            bell: true,
            failed: false,
            dead: false,
            messaging_badge: None,
            remote: None,
            stale: false,
        });
    assert!(i.has_unread_bell);
    assert!(i.badges.bell);
}

#[test]
fn mark_stack_is_right_to_left_and_the_dot_states_stay_out_of_it() {
    let all = TerminalBadges {
        viewer_unseen: false,
        running: true,
        agent_idle: false,
        process: false,
        attention: Some(WaitKind::Permission),
        bell: true,
        failed: true,
        dead: true,
        messaging_badge: None,
        remote: None,
        stale: false,
    };
    assert_eq!(all.stack(), vec![BadgeKind::Dead]);
    let running = TerminalBadges {
        running: true,
        ..TerminalBadges::default()
    };
    assert!(running.stack().is_empty());
    let bell = TerminalBadges {
        bell: true,
        attention: None,
        ..TerminalBadges::default()
    };
    assert_eq!(bell.stack(), vec![BadgeKind::Bell]);
}

#[test]
fn the_attention_dot_takes_nothing_from_the_mark_stack() {
    let b = TerminalBadges {
        attention: Some(WaitKind::Permission),
        ..TerminalBadges::default()
    };
    assert_eq!(elision_margin_for(b), 0);
}

fn item() -> TerminalListItem {
    TerminalListItem::new(
        Rect::new(0.0, 0.0, 220.0, TerminalListItem::HEIGHT_PX),
        "Next.js (:3000)",
    )
}

fn draw_cmds(row: &TerminalListItem, palette: &Palette) -> Vec<noriba_render::DrawCmd> {
    use noriba_render::{FakeFontLoader, RecordingCanvas};
    use std::rc::Rc;
    let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
    let mut canvas = RecordingCanvas::new(1.0);
    row.draw(&mut canvas, &fonts, palette);
    canvas.cmds
}

fn waiting_badges(kind: WaitKind) -> TerminalBadges {
    TerminalBadges {
        attention: Some(kind),
        ..Default::default()
    }
}

#[test]
fn a_waiting_row_has_a_tint_and_no_bar() {
    use noriba_render::{Bounds, DrawCmd, Paint};
    let p = Palette::cool_dark();
    let row = item().with_badges(waiting_badges(WaitKind::Permission));
    let cmds = draw_cmds(&row, &p);
    let fills: Vec<_> = cmds
        .iter()
        .filter_map(|c| match c {
            DrawCmd::FillRoundedRect {
                bounds,
                paint: Paint::Solid(color),
                ..
            } => Some((*bounds, *color)),
            _ => None,
        })
        .collect();
    assert_eq!(fills[0].0, Bounds::from(row.rect));
    assert_eq!(fills[0].1, p.attention_soft.with_alpha(1.0));
    assert!(
        !fills
            .iter()
            .any(|(b, _)| (b.right - b.left - 3.0).abs() < 1e-3),
        "no 3px bar"
    );
}

#[test]
fn the_status_dot_sits_left_of_the_name() {
    use crate::text_layout::FixedAdvance;
    let row = item().with_badges(waiting_badges(WaitKind::Done));
    let c = row.status_dot_center().expect("dot");
    assert_eq!(c.0, row.rect.x + TerminalListItem::PAD_X + 4.0);
    assert_eq!(c.1, row.rect.y + row.rect.height / 2.0);
    let layout = row.text_layout(&FixedAdvance::new(8.0));
    assert_eq!(layout.name.x, row.rect.x + TerminalListItem::PAD_X + 16.0);
    // The slot is reserved without a dot too, so names line up.
    let plain = item();
    assert!(plain.status_dot_center().is_none());
    assert_eq!(
        plain.text_layout(&FixedAdvance::new(8.0)).name.x,
        layout.name.x
    );
}

fn dot_cmds(cmds: &[noriba_render::DrawCmd]) -> Vec<noriba_render::Bounds> {
    use noriba_render::{DrawCmd, Paint};
    cmds.iter()
        .filter_map(|c| match c {
            DrawCmd::FillRoundedRect {
                bounds,
                paint: Paint::Solid(_),
                ..
            } if bounds.right - bounds.left <= 12.0 && bounds.bottom - bounds.top <= 12.0 => {
                Some(*bounds)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn an_active_done_row_without_motion_has_a_still_dot_and_no_tint() {
    let p = Palette::cool_dark();
    let row = item()
        .with_state(InteractionState::Active)
        .with_badges(waiting_badges(WaitKind::Done));
    assert!(row.attention_fill(&p).is_none());
    let dots = dot_cmds(&draw_cmds(&row, &p));
    assert_eq!(dots.len(), 1);
    let rest = TerminalListItem::STATUS_SLOT_PX;
    assert_eq!(dots[0].right - dots[0].left, rest);
    assert_eq!(dots[0].bottom - dots[0].top, rest);
}

#[test]
fn an_active_row_in_a_background_window_hops_its_dot() {
    use crate::widgets::status_motion::MotionPhase;
    let p = Palette::cool_dark();
    let still = item()
        .with_state(InteractionState::Active)
        .with_badges(waiting_badges(WaitKind::Done));
    let moved = still.clone().with_motion(Some(RowMotion {
        bounce: Some(MotionPhase(0.1)),
        spin: None,
    }));
    assert!(moved.attention_fill(&p).is_none(), "still no tint");
    assert_ne!(
        dot_cmds(&draw_cmds(&still, &p)),
        dot_cmds(&draw_cmds(&moved, &p))
    );
}

#[test]
fn an_inactive_appealing_dot_hops_and_an_agent_idle_dot_never_does() {
    use crate::widgets::status_motion::MotionPhase;
    let p = Palette::cool_dark();
    let hop = Some(RowMotion {
        bounce: Some(MotionPhase(0.1)),
        spin: None,
    });
    let waiting = item().with_badges(waiting_badges(WaitKind::Permission));
    let moved = waiting.clone().with_motion(hop);
    assert_ne!(
        dot_cmds(&draw_cmds(&waiting, &p)),
        dot_cmds(&draw_cmds(&moved, &p))
    );
    let idle = item().with_badges(TerminalBadges {
        agent_idle: true,
        ..Default::default()
    });
    assert_eq!(
        dot_cmds(&draw_cmds(&idle, &p)),
        dot_cmds(&draw_cmds(&idle.clone().with_motion(hop), &p))
    );
    // #272: a working agent spins instead of hopping, so a bounce phase leaves it alone
    // and only a spin phase moves the arc.
    let running = item().with_badges(TerminalBadges {
        running: true,
        ..Default::default()
    });
    assert_eq!(
        draw_cmds(&running, &p),
        draw_cmds(&running.clone().with_motion(hop), &p)
    );
    let arc_start = |motion: Option<RowMotion>| {
        draw_cmds(&running.clone().with_motion(motion), &p)
            .iter()
            .find_map(|c| match c {
                noriba_render::DrawCmd::StrokeArc { start_rad, .. } => Some(*start_rad),
                _ => None,
            })
            .expect("a working row draws a spinner arc")
    };
    let spin = |phase: f32| {
        Some(RowMotion {
            bounce: None,
            spin: Some(MotionPhase(phase)),
        })
    };
    assert_ne!(arc_start(spin(0.0)), arc_start(spin(0.5)));
    // Nothing but the arc moves between two spin phases: the track ring, marks and text stay put.
    let without_arc = |motion: Option<RowMotion>| {
        let cmds = draw_cmds(&running.clone().with_motion(motion), &p);
        let arcs = cmds
            .iter()
            .filter(|c| matches!(c, noriba_render::DrawCmd::StrokeArc { .. }))
            .count();
        assert_eq!(arcs, 1, "exactly one spinner arc");
        cmds.into_iter()
            .filter(|c| !matches!(c, noriba_render::DrawCmd::StrokeArc { .. }))
            .collect::<Vec<_>>()
    };
    assert_eq!(without_arc(spin(0.0)), without_arc(spin(0.5)));
}

#[test]
fn a_bouncing_row_moves_only_its_dot() {
    use crate::widgets::status_motion::MotionPhase;
    let p = Palette::cool_dark();
    let a = item().with_badges(TerminalBadges {
        bell: true,
        dead: true,
        ..waiting_badges(WaitKind::Done)
    });
    // The hop peak: the dot is 7 px up and stretched.
    let b = a.clone().with_motion(Some(RowMotion {
        bounce: Some(MotionPhase(0.46 * 650.0 / 2400.0)),
        spin: None,
    }));
    let (still, hopped) = (draw_cmds(&a, &p), draw_cmds(&b, &p));
    let dot = |c: &noriba_render::DrawCmd| {
        use noriba_render::{DrawCmd, Paint};
        matches!(c, DrawCmd::FillRoundedRect { paint: Paint::Solid(_), bounds, .. }
            if bounds.right - bounds.left <= 12.0 && bounds.bottom - bounds.top <= 12.0)
    };
    assert_eq!(still.iter().filter(|c| dot(c)).count(), 1);
    assert_eq!(hopped.iter().filter(|c| dot(c)).count(), 1);
    assert_ne!(
        still.iter().find(|c| dot(c)),
        hopped.iter().find(|c| dot(c)),
        "the dot itself moves"
    );
    let rest =
        |v: &[noriba_render::DrawCmd]| v.iter().filter(|c| !dot(c)).cloned().collect::<Vec<_>>();
    assert_eq!(rest(&still), rest(&hopped));
}

#[test]
fn a_row_draws_no_emoji() {
    use noriba_render::DrawCmd;
    let p = Palette::cool_dark();
    let row = TerminalListItem::new(Rect::new(0.0, 0.0, 400.0, 34.0), "codex").with_badges(
        TerminalBadges {
            attention: Some(WaitKind::Question),
            failed: true,
            dead: true,
            bell: true,
            viewer_unseen: true,
            messaging_badge: Some(BadgeKind::MsgAutoEnter),
            remote: Some(BadgeKind::RemoteLinux),
            stale: true,
            ..Default::default()
        },
    );
    let texts: Vec<String> = draw_cmds(&row, &p)
        .into_iter()
        .filter_map(|c| match c {
            DrawCmd::Text { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    // The name, then one private-use or brand glyph per mark; never an emoji.
    assert_eq!(texts[0], row.name);
    for t in &texts[1..] {
        assert!(
            t.chars()
                .all(|c| c.is_ascii() || ('\u{E000}'..='\u{F8FF}').contains(&c)),
            "{t:?}"
        );
    }
    assert_eq!(texts.len(), 1 + row.badges.stack().len());
}

#[test]
fn badge_rects_march_left_from_the_padding() {
    let b = TerminalBadges {
        dead: true,
        bell: true,
        ..TerminalBadges::default()
    };
    let i = item().with_badges(b);
    let rects = i.badge_rects();
    assert_eq!(rects.len(), 2);
    assert_eq!(rects[0].0, BadgeKind::Dead);
    assert_eq!(rects[0].1.right(), i.rect.right() - TerminalListItem::PAD_X);
    assert_eq!(rects[1].1.right(), rects[0].1.x - 4.0);
}

#[test]
fn viewer_badge_is_last_and_coexists_with_attention() {
    let b = TerminalBadges {
        attention: Some(WaitKind::Permission),
        viewer_unseen: true,
        ..Default::default()
    };
    assert_eq!(b.stack(), vec![BadgeKind::ViewerOpened]);
    let only = TerminalBadges {
        viewer_unseen: true,
        ..Default::default()
    };
    assert_eq!(only.stack(), vec![BadgeKind::ViewerOpened]);
    assert_eq!(elision_margin_for(only), 20);
}

#[test]
fn wait_kind_picks_the_dot_and_hides_the_bell() {
    let mut b = TerminalBadges {
        running: true,
        bell: true,
        attention: Some(WaitKind::Question),
        ..Default::default()
    };
    assert_eq!(b.status_dot(), Some(StatusDot::Waiting));
    assert!(!b.stack().contains(&BadgeKind::Bell));

    b.attention = Some(WaitKind::Done);
    assert_eq!(b.status_dot(), Some(StatusDot::Done));
    b.attention = Some(WaitKind::Error);
    assert_eq!(b.status_dot(), Some(StatusDot::Error));
}

#[test]
fn item_tints_for_wait_kinds_and_not_when_active() {
    let mut item = item();
    let p = Palette::cool_dark();

    item.badges.attention = Some(WaitKind::Done);
    assert_eq!(item.attention_fill(&p), Some((p.status_success, 0.15)));
    item.badges.attention = Some(WaitKind::Error);
    assert_eq!(item.attention_fill(&p), Some((p.status_failed, 0.15)));
    for kind in [WaitKind::Permission, WaitKind::Question, WaitKind::Auth] {
        item.badges.attention = Some(kind);
        assert_eq!(item.attention_fill(&p), Some((p.attention_soft, 1.0)));
    }
    // The active row keeps its own look.
    let active = item.with_state(InteractionState::Active);
    assert!(active.attention_fill(&p).is_none());
}

#[test]
fn draw_renders_the_soft_fill_for_done_and_error() {
    use noriba_render::{Bounds, DrawCmd, Paint};
    let palette = Palette::cool_dark();
    for (kind, color) in [
        (WaitKind::Done, palette.status_success),
        (WaitKind::Error, palette.status_failed),
    ] {
        let row = item().with_badges(waiting_badges(kind));
        let first = draw_cmds(&row, &palette).into_iter().find_map(|c| match c {
            DrawCmd::FillRoundedRect {
                bounds,
                paint: Paint::Solid(color),
                ..
            } => Some((bounds, color)),
            _ => None,
        });
        assert_eq!(
            first,
            Some((Bounds::from(row.rect), color.with_alpha(0.15)))
        );
    }
}
