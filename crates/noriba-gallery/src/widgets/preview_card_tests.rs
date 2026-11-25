use super::*;
use crate::widgets::WaitKind;
use crate::widgets::status_badges::StatusDot;

#[test]
fn the_neutral_tone_matches_the_process_dot_on_every_surface() {
    use crate::widgets::DotSurface;
    use noriba_config::{AppTheme, ThemeConcept, ThemeMode};
    for concept in ThemeConcept::ALL {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let theme = AppTheme { concept, mode };
            let palette = Palette::for_theme(theme);
            for on in [DotSurface::Panel, DotSurface::TerminalHeader] {
                assert_eq!(
                    StatusTone::Neutral.color_on(&palette, on),
                    StatusDot::Process.color(&palette, on),
                    "{theme:?} {on:?}"
                );
            }
            assert_eq!(
                StatusTone::Neutral.color(&palette),
                palette.on_surface_variant
            );
        }
    }
}

fn card() -> PreviewCard {
    PreviewCard::new(
        Rect::new(0.0, 0.0, 180.0, PreviewCard::HEIGHT_PX),
        "Next.js :3000",
    )
}

#[test]
fn a_card_that_is_not_closable_has_no_close_hit_and_badges_use_its_slot() {
    let c = card().with_closable(false).with_badges(TerminalBadges {
        remote: Some(BadgeKind::RemoteMac),
        ..TerminalBadges::default()
    });
    let close = c.close_button().rect;
    let centre = (close.x + close.width / 2.0, close.y + close.height / 2.0);
    assert_eq!(c.hit_test(centre), Some(PreviewCardHit::Card));
    assert_eq!(
        c.badge_rect(BadgeKind::RemoteMac).unwrap().right(),
        close.right()
    );
    let closable = card();
    assert_eq!(closable.hit_test(centre), Some(PreviewCardHit::Close));
}

#[test]
fn header_and_body_tile_the_card_without_overlap() {
    let c = card();
    assert_eq!(c.header_rect().y, c.rect.y);
    assert_eq!(c.header_rect().bottom(), c.body_rect().y);
    assert_eq!(c.body_rect().bottom(), c.rect.bottom());
}

#[test]
fn close_button_sits_at_the_right_of_the_header() {
    let c = card();
    let b = c.close_button().rect;
    assert_eq!(b.right(), 180.0 - PreviewCard::HEADER_PAD_X);
    assert!(b.y >= c.header_rect().y);
    assert!(b.bottom() <= c.header_rect().bottom());
}

#[test]
fn gradient_bar_appears_only_while_active() {
    assert!(card().gradient_bar_rect().is_none());
    assert!(
        card()
            .with_state(InteractionState::Hover)
            .gradient_bar_rect()
            .is_none()
    );
    assert!(
        card()
            .with_state(InteractionState::Active)
            .gradient_bar_rect()
            .is_some()
    );
}

#[test]
fn gradient_bar_is_inset_clear_of_the_rounded_corners() {
    let c = card().with_state(InteractionState::Active);
    let bar = c.gradient_bar_rect().unwrap();
    let radius = PreviewCard::RADIUS.px(c.rect.height);
    assert!(bar.x >= c.rect.x);
    assert!(bar.right() <= c.rect.right());
    assert!(PreviewCard::GRADIENT_BAR_INSET_X < radius);
    assert_eq!(
        bar.bottom(),
        c.rect.bottom() - PreviewCard::GRADIENT_BAR_BOTTOM_GAP
    );
}

#[test]
fn gradient_bar_visible_with_explicit_alpha_even_when_idle() {
    assert!(
        card()
            .with_gradient_alpha(0.5)
            .gradient_bar_rect()
            .is_some()
    );
}

#[test]
fn gradient_bar_hidden_with_explicit_zero_alpha_even_when_active() {
    assert!(
        card()
            .with_state(InteractionState::Active)
            .with_gradient_alpha(0.0)
            .gradient_bar_rect()
            .is_none()
    );
}

#[test]
fn gradient_alpha_clamps_to_0_1() {
    assert!(
        card()
            .with_gradient_alpha(5.0)
            .gradient_bar_rect()
            .is_some()
    );
    assert!(
        card()
            .with_gradient_alpha(-5.0)
            .gradient_bar_rect()
            .is_none()
    );
}

#[test]
fn backdrop_fills_the_body() {
    let c = card();
    let b = c.backdrop();
    assert_eq!(b.rect, c.body_rect());
}

#[test]
fn hit_test_prefers_close_then_card_then_misses() {
    let c = card();
    let b = c.close_button().rect;
    assert_eq!(
        c.hit_test((b.x + b.width / 2.0, b.y + b.height / 2.0)),
        Some(PreviewCardHit::Close)
    );
    assert_eq!(c.hit_test((60.0, 70.0)), Some(PreviewCardHit::Card));
    assert_eq!(c.hit_test((-5.0, 70.0)), None);
}

#[test]
fn active_name_uses_the_terminal_accent_and_other_states_the_terminal_fg() {
    use noriba_config::{AppTheme, ThemeConcept, ThemeMode};
    for concept in ThemeConcept::ALL {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_theme(AppTheme { concept, mode });
            assert_eq!(
                resolve_name_color(InteractionState::Active, &palette),
                palette.terminal_accent_1
            );
            for state in [
                InteractionState::Idle,
                InteractionState::Hover,
                InteractionState::Pressed,
            ] {
                assert_eq!(resolve_name_color(state, &palette), palette.terminal_fg);
            }
        }
    }
}

#[test]
fn active_border_is_wider_than_idle() {
    let palette = Palette::for_theme(noriba_config::AppTheme::default());
    let active = resolve_border(InteractionState::Active, &palette);
    let idle = resolve_border(InteractionState::Idle, &palette);
    assert!(active.width_px > idle.width_px);
}

#[test]
fn active_border_color_differs_from_idle() {
    let palette = Palette::for_theme(noriba_config::AppTheme::default());
    let active = resolve_border(InteractionState::Active, &palette);
    let idle = resolve_border(InteractionState::Idle, &palette);
    assert_ne!(active.color, idle.color);
}

#[test]
fn hover_and_pressed_resolve_to_the_same_stroke() {
    let palette = Palette::for_theme(noriba_config::AppTheme::default());
    let hover = resolve_border(InteractionState::Hover, &palette);
    let pressed = resolve_border(InteractionState::Pressed, &palette);
    assert_eq!(hover.color, pressed.color);
    assert_eq!(hover.alpha, pressed.alpha);
    assert_eq!(hover.width_px, pressed.width_px);
}

#[test]
fn idle_focused_and_disabled_resolve_to_the_same_stroke() {
    let palette = Palette::for_theme(noriba_config::AppTheme::default());
    let idle = resolve_border(InteractionState::Idle, &palette);
    let focused = resolve_border(InteractionState::Focused, &palette);
    let disabled = resolve_border(InteractionState::Disabled, &palette);
    assert_eq!(idle.color, focused.color);
    assert_eq!(idle.alpha, focused.alpha);
    assert_eq!(idle.width_px, focused.width_px);
    assert_eq!(idle.color, disabled.color);
    assert_eq!(idle.alpha, disabled.alpha);
    assert_eq!(idle.width_px, disabled.width_px);
}

#[test]
fn dead_badge_is_a_16px_slot_left_of_the_close_button() {
    let c = card();
    assert!(c.dead_badge_rect().is_none());
    let c = c.with_dead(true);
    let badge = c.dead_badge_rect().expect("dead badge");
    assert_eq!((badge.width, badge.height), (16.0, 16.0));
    assert_eq!(badge.right(), c.close_button().rect.x - 6.0);
}

#[test]
fn the_status_states_stay_out_of_the_glyph_stack() {
    let c = card().with_badges(TerminalBadges {
        attention: Some(WaitKind::Permission),
        bell: true,
        failed: true,
        running: true,
        dead: true,
        ..TerminalBadges::default()
    });
    assert_eq!(c.badges.stack(), vec![BadgeKind::Dead]);
    assert!(c.unread_bell_rect().is_none());
    assert_eq!(c.badges.status_dot(), Some(StatusDot::Waiting));
}

#[test]
fn a_waiting_card_keeps_the_idle_border() {
    let p = Palette::for_theme(noriba_config::AppTheme::default());
    // The wait no longer reaches `resolve_border`: only the state picks the border.
    let waiting = card().with_badges(TerminalBadges {
        attention: Some(WaitKind::Done),
        ..TerminalBadges::default()
    });
    let (got, idle) = (
        resolve_border(waiting.state, &p),
        resolve_border(InteractionState::Idle, &p),
    );
    assert_eq!(
        (got.color, got.alpha, got.width_px),
        (idle.color, idle.alpha, idle.width_px)
    );
    let active = resolve_border(InteractionState::Active, &p);
    assert_eq!(active.color, p.secondary);
    assert_eq!(active.width_px, 2.0);
}

fn draw_cmds(card: &PreviewCard, palette: &Palette) -> Vec<noriba_render::DrawCmd> {
    use noriba_render::{FakeFontLoader, RecordingCanvas};
    use std::rc::Rc;
    let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
    let mut canvas = RecordingCanvas::new(1.0);
    card.draw_above_body(&mut canvas, &fonts, palette);
    canvas.cmds
}

#[test]
fn the_card_dot_sits_left_of_the_name_and_glyphs_use_terminal_fg() {
    use noriba_render::DrawCmd;
    let p = Palette::cool_dark();
    let c = PreviewCard::new(Rect::new(0.0, 0.0, 240.0, PreviewCard::HEIGHT_PX), "codex")
        .with_badges(TerminalBadges {
            attention: Some(WaitKind::Done),
            dead: true,
            ..TerminalBadges::default()
        });
    let header = c.header_rect();
    let centre = c.status_dot_center().expect("dot");
    assert_eq!(centre.0, header.x + PreviewCard::HEADER_PAD_X + 4.0);
    assert_eq!(centre.1, header.y + header.height / 2.0);
    let cmds = draw_cmds(&c, &p);
    let name = cmds
        .iter()
        .find_map(|cmd| match cmd {
            DrawCmd::Text { text, bounds, .. } if *text == c.session_name => Some(*bounds),
            _ => None,
        })
        .expect("name");
    assert_eq!(name.left, header.x + PreviewCard::HEADER_PAD_X + 16.0);
    // Marks are the texts that are neither the name nor the close icon.
    let close_font = c.close_button().rect;
    let marks: Vec<_> = cmds
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::Text {
                text,
                color,
                bounds,
                ..
            } if *text != c.session_name
                && !(bounds.left >= close_font.x - 1.0
                    && bounds.right <= close_font.right() + 1.0) =>
            {
                Some(*color)
            }
            _ => None,
        })
        .collect();
    assert_eq!(marks.len(), c.badges.stack().len());
    assert!(
        marks
            .iter()
            .all(|col| *col == p.terminal_fg.with_alpha(1.0))
    );
}

#[test]
fn a_process_card_dot_is_visible_on_the_dark_header() {
    use noriba_render::{DrawCmd, Paint};
    let p = Palette::for_theme(noriba_config::AppTheme {
        concept: noriba_config::ThemeConcept::Sky,
        mode: noriba_config::ThemeMode::Light,
    });
    let c = card().with_badges(TerminalBadges {
        process: true,
        ..TerminalBadges::default()
    });
    let want = StatusDot::Process
        .color(&p, DotSurface::TerminalHeader)
        .with_alpha(1.0);
    let dot = draw_cmds(&c, &p).into_iter().any(|cmd| match cmd {
        DrawCmd::FillRoundedRect {
            bounds,
            paint: Paint::Solid(color),
            ..
        } => bounds.right - bounds.left == STATUS_DOT_PX && color == want,
        _ => false,
    });
    assert!(dot);
}

#[test]
fn a_bouncing_card_dot_moves_and_nothing_else() {
    use crate::widgets::status_motion::{DotMotion, MotionPhase};
    let p = Palette::cool_dark();
    let waiting = card().with_badges(TerminalBadges {
        attention: Some(WaitKind::Permission),
        dead: true,
        ..TerminalBadges::default()
    });
    let hop = DotMotion {
        bounce: Some(MotionPhase(0.1)),
        spin: None,
    };
    let moved = waiting.clone().with_motion(hop);
    assert_eq!(waiting.badge_rects(), moved.badge_rects());
    assert_eq!(waiting.status_dot_center(), moved.status_dot_center());
    assert_ne!(draw_cmds(&waiting, &p), draw_cmds(&moved, &p));
    // A working agent spins instead of hopping (#272): a bounce phase leaves it alone.
    let running = card().with_badges(TerminalBadges {
        running: true,
        ..TerminalBadges::default()
    });
    assert_eq!(
        draw_cmds(&running, &p),
        draw_cmds(&running.clone().with_motion(hop), &p)
    );
    // An agent in idle standby stays still.
    let idle = card().with_badges(TerminalBadges {
        agent_idle: true,
        ..TerminalBadges::default()
    });
    assert_eq!(
        draw_cmds(&idle, &p),
        draw_cmds(&idle.clone().with_motion(hop), &p)
    );
}

/// The recording with its (single) arc's start angle zeroed, plus that start angle.
fn without_arc_start(cmds: Vec<noriba_render::DrawCmd>) -> (Vec<noriba_render::DrawCmd>, f32) {
    use noriba_render::DrawCmd;
    let mut arcs = 0;
    let mut start = 0.0;
    let normalized = cmds
        .into_iter()
        .map(|cmd| match cmd {
            DrawCmd::StrokeArc {
                center,
                radius,
                start_rad,
                sweep_rad,
                color,
                width,
            } => {
                arcs += 1;
                start = start_rad;
                DrawCmd::StrokeArc {
                    center,
                    radius,
                    start_rad: 0.0,
                    sweep_rad,
                    color,
                    width,
                }
            }
            other => other,
        })
        .collect();
    assert_eq!(arcs, 1, "exactly one arc expected");
    (normalized, start)
}

#[test]
fn a_spinning_card_dot_changes_only_the_arc_start() {
    use crate::widgets::status_motion::{DotMotion, MotionPhase};
    let p = Palette::cool_dark();
    let running = card().with_badges(TerminalBadges {
        running: true,
        ..TerminalBadges::default()
    });
    let at = |phase: f32| {
        let m = DotMotion {
            bounce: None,
            spin: Some(MotionPhase(phase)),
        };
        without_arc_start(draw_cmds(&running.clone().with_motion(m), &p))
    };
    let (still, start_a) = at(0.0);
    let (turned, start_b) = at(0.5);
    assert_eq!(still, turned);
    assert!((start_a - start_b).abs() > 1e-3, "{start_a} vs {start_b}");
}

#[test]
fn unread_bell_defaults_to_false() {
    let c = card();
    assert!(!c.has_unread_bell);
    assert!(c.unread_bell_rect().is_none());
}

#[test]
fn unread_bell_builder_sets_flag_and_computes_rect() {
    let c = card().with_unread_bell(true);
    assert!(c.has_unread_bell);
    let bell = c.unread_bell_rect().expect("bell rect");
    assert_eq!(bell.width, 16.0);
    assert_eq!(bell.height, 16.0);
    let close = c.close_button().rect;
    assert!(bell.right() <= close.x);
}
