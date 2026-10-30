//! #140: sidebar status motion (spinning ring, breathing tile, ripple); every motion is a pure function of a 0..1 phase, drawn through existing `Canvas` methods on both backends.

use std::f32::consts::{PI, TAU};
use std::time::Duration;

use crate::primitives::{Rect, Spinner};
use crate::tokens::{Palette, Rgb};
use crate::widgets::WaitKind;
use noriba_render::{Bounds, Canvas};

/// One full turn of the Running ring.
pub const SPIN_PERIOD: Duration = Duration::from_millis(1000);
/// One breath of the Running project tile.
pub const BREATHE_PERIOD: Duration = Duration::from_millis(1400);
/// One expanding ripple of a waiting terminal.
pub const RIPPLE_PERIOD: Duration = Duration::from_millis(1400);

pub const RING_RADIUS_PX: f32 = 6.0;
pub const RING_STROKE_PX: f32 = 1.5;
pub const RIPPLE_BASE_RADIUS_PX: f32 = 7.0;
pub const RIPPLE_EXPAND_PX: f32 = 7.0;
pub const RIPPLE_STROKE_PX: f32 = 1.5;
/// Tiles expand the ripple by 3 px at most, so it stays inside the rail.
pub const TILE_RIPPLE_SCALE: f32 = 3.0 / 7.0;

/// One full cycle of the appealing-dot bounce: a hop, then rest.
pub const BOUNCE_PERIOD: Duration = Duration::from_millis(2400);
/// The part of each cycle the dot spends hopping.
pub const BOUNCE_HOP: Duration = Duration::from_millis(650);
/// Redraw interval while the dot hops (about 30 fps); the rest of the cycle needs no frames.
pub const BOUNCE_FRAME: Duration = Duration::from_millis(33);

/// Keyframes of the hop from the approved mockup: `(hop time, dy px, sx, sy)`.
const BOUNCE_KEYS: [(f32, f32, f32, f32); 6] = [
    (0.0, 0.0, 1.0, 1.0),
    (0.17, 0.0, 1.15, 0.85),
    (0.42, -7.0, 0.92, 1.08),
    (0.67, 0.0, 1.15, 0.85),
    (0.83, -2.0, 1.0, 1.0),
    (1.0, 0.0, 1.0, 1.0),
];

/// Vertical offset (px, negative is up) and scale of the bouncing dot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounce {
    pub dy: f32,
    pub sx: f32,
    pub sy: f32,
}

/// Position of `phase` within the hop (`0.0..1.0`), or `None` while the dot rests.
fn hop_time(phase: MotionPhase) -> Option<f32> {
    let t = phase.0 * BOUNCE_PERIOD.as_secs_f32() / BOUNCE_HOP.as_secs_f32();
    (t < 1.0).then_some(t.max(0.0))
}

/// True while the dot is hopping, so the caller only needs frames then.
pub fn in_hop(phase: MotionPhase) -> bool {
    hop_time(phase).is_some()
}

/// The bounce at `phase`: keyframes interpolated per segment with smoothstep, still outside the hop.
pub fn bounce(phase: MotionPhase) -> Bounce {
    let rest = Bounce {
        dy: 0.0,
        sx: 1.0,
        sy: 1.0,
    };
    let Some(t) = hop_time(phase) else {
        return rest;
    };
    for pair in BOUNCE_KEYS.windows(2) {
        let (t0, dy0, sx0, sy0) = pair[0];
        let (t1, dy1, sx1, sy1) = pair[1];
        if t <= t1 {
            let u = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
            let e = u * u * (3.0 - 2.0 * u);
            let lerp = |a: f32, b: f32| a + (b - a) * e;
            return Bounce {
                dy: lerp(dy0, dy1),
                sx: lerp(sx0, sx1),
                sy: lerp(sy0, sy1),
            };
        }
    }
    rest
}

/// Animation cursor in `0.0..1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionPhase(pub f32);

impl MotionPhase {
    /// The phase reached `elapsed` into a repeating `period`, wrapped into `0.0..1.0`.
    pub fn from_elapsed(elapsed: Duration, period: Duration) -> MotionPhase {
        let period_ns = period.as_nanos().max(1);
        let rem = elapsed.as_nanos() % period_ns;
        let phase = rem as f64 / period_ns as f64;
        MotionPhase((phase as f32).min(0.999_999))
    }
}

/// Motion state of one terminal row.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RowMotion {
    pub spin: Option<MotionPhase>,
    pub ripple: Option<MotionPhase>,
}

/// Motion state of one project tile.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RailMotion {
    pub breathe: Option<MotionPhase>,
    pub ripple: Option<MotionPhase>,
}

/// Start angle of the spinning arc: one full turn per period.
pub fn spin_start_rad(phase: MotionPhase) -> f32 {
    phase.0 * TAU
}

/// Breathing `(scale, alpha)`, peaking at mid phase.
pub fn breathe(phase: MotionPhase) -> (f32, f32) {
    let s = (phase.0 * PI).sin();
    (1.0 + 0.35 * s, 1.0 - 0.4 * s)
}

/// Ripple `(expand_px, alpha)`: ease-out expansion while fading out.
pub fn ripple(phase: MotionPhase) -> (f32, f32) {
    let inv = 1.0 - phase.0;
    let eased = 1.0 - inv * inv;
    (RIPPLE_EXPAND_PX * eased, 0.8 * inv)
}

/// Ripple colour for a wait kind.
pub fn ripple_color(kind: WaitKind, palette: &Palette) -> Rgb {
    match kind {
        WaitKind::Permission | WaitKind::Question | WaitKind::Auth => palette.attention,
        WaitKind::Done => palette.status_success,
        WaitKind::Error => palette.status_failed,
    }
}

/// Draw the spinning Running ring centred in the badge `slot`.
pub fn draw_spin_badge(canvas: &mut dyn Canvas, palette: &Palette, slot: Rect, phase: MotionPhase) {
    let c = palette.status_running;
    Spinner {
        center: (slot.x + slot.width / 2.0, slot.y + slot.height / 2.0),
        radius: RING_RADIUS_PX,
        color: (c.r, c.g, c.b, 255),
        phase: phase.0,
    }
    .draw(canvas);
}

/// Draw a full-circle ripple; rows pass `1.0` as `expand_scale`, tiles `TILE_RIPPLE_SCALE`.
/// It strokes a full-radius rounded rect because a 2π `stroke_arc` has start == end and Direct2D's `AddArc` draws nothing.
pub fn draw_ripple_circle(
    canvas: &mut dyn Canvas,
    center: (f32, f32),
    base_radius: f32,
    expand_scale: f32,
    phase: MotionPhase,
    color: Rgb,
) {
    let (expand, alpha) = ripple(phase);
    let r = base_radius + expand * expand_scale;
    canvas.stroke_rounded_rect(
        Bounds {
            left: center.0 - r,
            top: center.1 - r,
            right: center.0 + r,
            bottom: center.1 + r,
        },
        r,
        color.with_alpha(alpha),
        RIPPLE_STROKE_PX,
    );
}

/// Draw a rounded-rect ripple that grows at most 3 px on every side; tiles only.
pub fn draw_ripple_rounded(
    canvas: &mut dyn Canvas,
    rect: Rect,
    radius: f32,
    phase: MotionPhase,
    color: Rgb,
) {
    let (expand, alpha) = ripple(phase);
    let grow = expand * TILE_RIPPLE_SCALE;
    let bounds = Bounds::from(rect);
    canvas.stroke_rounded_rect(
        Bounds {
            left: bounds.left - grow,
            top: bounds.top - grow,
            right: bounds.right + grow,
            bottom: bounds.bottom + grow,
        },
        radius + grow,
        color.with_alpha(alpha),
        RIPPLE_STROKE_PX,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_fonts::UiFonts;
    use crate::widgets::status_badges::BadgeKind;
    use crate::widgets::{TerminalBadges, TerminalListItem};
    use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
    use std::rc::Rc;

    fn running_row() -> TerminalListItem {
        TerminalListItem::new(
            Rect::new(0.0, 0.0, 220.0, TerminalListItem::HEIGHT_PX),
            "noriba",
        )
        .with_badges(TerminalBadges {
            running: true,
            ..Default::default()
        })
    }

    fn waiting_row(kind: WaitKind) -> TerminalListItem {
        TerminalListItem::new(
            Rect::new(0.0, 0.0, 220.0, TerminalListItem::HEIGHT_PX),
            "noriba",
        )
        .with_badges(TerminalBadges {
            attention: Some(kind),
            ..Default::default()
        })
    }

    fn draw(row: &TerminalListItem) -> Vec<DrawCmd> {
        let mut canvas = RecordingCanvas::new(1.0);
        row.draw(
            &mut canvas,
            &UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts"),
            &Palette::cool_dark(),
        );
        canvas.cmds
    }

    #[test]
    fn phase_wraps_within_the_period() {
        assert_eq!(
            MotionPhase::from_elapsed(Duration::ZERO, SPIN_PERIOD).0,
            0.0
        );
        assert!(
            (MotionPhase::from_elapsed(Duration::from_millis(500), SPIN_PERIOD).0 - 0.5).abs()
                < 1e-6
        );
        assert!(
            (MotionPhase::from_elapsed(Duration::from_millis(1700), BREATHE_PERIOD).0
                - 300.0 / 1400.0)
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn periods_match_the_spec() {
        assert_eq!(SPIN_PERIOD, Duration::from_millis(1000));
        assert_eq!(BREATHE_PERIOD, Duration::from_millis(1400));
        assert_eq!(RIPPLE_PERIOD, Duration::from_millis(1400));
    }

    #[test]
    fn spin_turns_once_per_period() {
        assert_eq!(spin_start_rad(MotionPhase(0.0)), 0.0);
        assert!((spin_start_rad(MotionPhase(0.5)) - std::f32::consts::PI).abs() < 1e-6);
    }

    #[test]
    fn breathe_peaks_mid_period() {
        assert_eq!(breathe(MotionPhase(0.0)), (1.0, 1.0));
        let (s, a) = breathe(MotionPhase(0.5));
        assert!((s - 1.35).abs() < 1e-5 && (a - 0.6).abs() < 1e-5);
        let (s1, a1) = breathe(MotionPhase(0.999));
        assert!(s1 < 1.01 && a1 > 0.99);
    }

    #[test]
    fn ripple_expands_and_fades() {
        assert_eq!(ripple(MotionPhase(0.0)), (0.0, 0.8));
        let (e, a) = ripple(MotionPhase(0.5));
        assert!(
            e > 3.5 && e < 7.0 && a > 0.0 && a < 0.8,
            "ease-out: past half way at mid phase"
        );
        let (e1, a1) = ripple(MotionPhase(0.999));
        assert!(e1 > 6.9 && a1 < 0.01);
    }

    #[test]
    fn ripple_colors_follow_the_wait_kind() {
        let p = Palette::cool_dark();
        assert_eq!(ripple_color(WaitKind::Permission, &p), p.attention);
        assert_eq!(ripple_color(WaitKind::Question, &p), p.attention);
        assert_eq!(ripple_color(WaitKind::Auth, &p), p.attention);
        assert_eq!(ripple_color(WaitKind::Done, &p), p.status_success);
        assert_eq!(ripple_color(WaitKind::Error, &p), p.status_failed);
    }

    #[test]
    fn spin_badge_is_one_arc_centred_in_the_slot() {
        let mut c = RecordingCanvas::new(1.0);
        draw_spin_badge(
            &mut c,
            &Palette::cool_dark(),
            Rect::new(100.0, 10.0, 16.0, 16.0),
            MotionPhase(0.25),
        );
        let arcs: Vec<_> = c
            .cmds
            .iter()
            .filter(|k| matches!(k, DrawCmd::StrokeArc { .. }))
            .collect();
        assert_eq!(arcs.len(), 1);
        let DrawCmd::StrokeArc {
            center,
            radius,
            start_rad,
            width,
            ..
        } = arcs[0]
        else {
            unreachable!()
        };
        assert_eq!((center.x, center.y), (108.0, 18.0));
        assert_eq!(*radius, RING_RADIUS_PX);
        assert!((start_rad - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        assert_eq!(*width, RING_STROKE_PX);
    }

    #[test]
    fn ripple_circle_is_a_full_radius_rounded_rect_at_the_expanded_radius() {
        let mut c = RecordingCanvas::new(1.0);
        draw_ripple_circle(
            &mut c,
            (50.0, 17.0),
            RIPPLE_BASE_RADIUS_PX,
            1.0,
            MotionPhase(0.0),
            Rgb::new(255, 0, 0),
        );
        let DrawCmd::StrokeRoundedRect {
            bounds,
            radius,
            color,
            width,
        } = &c.cmds[0]
        else {
            panic!("rounded rect")
        };
        assert_eq!(c.cmds.len(), 1);
        assert_eq!(*radius, 7.0);
        assert_eq!(*width, RIPPLE_STROKE_PX);
        assert_eq!(
            (bounds.left, bounds.top, bounds.right, bounds.bottom),
            (43.0, 10.0, 57.0, 24.0)
        );
        assert!((color.a - 0.8).abs() < 1e-5);
    }

    #[test]
    fn ripple_rounded_grows_at_most_three_px_on_a_tile() {
        let mut c = RecordingCanvas::new(1.0);
        draw_ripple_rounded(
            &mut c,
            Rect::new(30.0, 4.0, 14.0, 14.0),
            7.0,
            MotionPhase(0.999),
            Rgb::new(255, 0, 0),
        );
        let DrawCmd::StrokeRoundedRect { bounds, .. } = &c.cmds[0] else {
            panic!("rounded")
        };
        assert!(
            bounds.left >= 27.0 - 0.05 && bounds.right <= 47.0 + 0.05 && bounds.top >= 1.0 - 0.05
        );
    }

    #[test]
    fn a_running_row_with_spin_draws_an_arc_instead_of_the_hourglass() {
        let row = running_row().with_motion(Some(RowMotion {
            spin: Some(MotionPhase(0.0)),
            ripple: None,
        }));
        let cmds = draw(&row);
        assert!(cmds.iter().any(|c| matches!(c, DrawCmd::StrokeArc { .. })));
        assert!(
            !cmds
                .iter()
                .any(|c| matches!(c, DrawCmd::Text { text, .. } if text == "⏳"))
        );
    }

    #[test]
    fn a_running_row_without_motion_keeps_the_hourglass() {
        let cmds = draw(&running_row());
        assert!(
            cmds.iter()
                .any(|c| matches!(c, DrawCmd::Text { text, .. } if text == "⏳"))
        );
        assert!(!cmds.iter().any(|c| matches!(c, DrawCmd::StrokeArc { .. })));
    }

    #[test]
    fn a_waiting_row_with_ripple_draws_one_full_circle_around_the_attention_slot() {
        let row = waiting_row(WaitKind::Question).with_motion(Some(RowMotion {
            spin: None,
            ripple: Some(MotionPhase(0.0)),
        }));
        let slot = row
            .badge_rects()
            .iter()
            .find(|(k, _)| *k == BadgeKind::AttentionQuestion)
            .map(|(_, r)| *r)
            .expect("slot");
        let ripples: Vec<_> = draw(&row)
            .into_iter()
            .filter_map(|c| match c {
                DrawCmd::StrokeRoundedRect { bounds, .. }
                    if (
                        (bounds.left + bounds.right) / 2.0,
                        (bounds.top + bounds.bottom) / 2.0,
                    ) == (slot.x + 8.0, slot.y + 8.0) =>
                {
                    Some(bounds)
                }
                _ => None,
            })
            .collect();
        assert_eq!(ripples.len(), 1);
        assert!(ripples[0].right - ripples[0].left <= TerminalListItem::HEIGHT_PX);
    }

    #[test]
    fn motion_does_not_move_the_badge_geometry() {
        let a = waiting_row(WaitKind::Done);
        let b = a.clone().with_motion(Some(RowMotion {
            spin: Some(MotionPhase(0.3)),
            ripple: Some(MotionPhase(0.7)),
        }));
        assert_eq!(a.badge_rects(), b.badge_rects());
    }

    #[test]
    fn bounce_is_still_outside_the_hop() {
        let rest = MotionPhase(0.5);
        assert_eq!(
            bounce(rest),
            Bounce {
                dy: 0.0,
                sx: 1.0,
                sy: 1.0
            }
        );
        assert!(!in_hop(rest));
    }

    #[test]
    fn bounce_peaks_seven_px_up() {
        let hop = BOUNCE_HOP.as_secs_f32() / BOUNCE_PERIOD.as_secs_f32();
        let top = (0..=200)
            .map(|i| bounce(MotionPhase(hop * i as f32 / 200.0)).dy)
            .fold(0.0, f32::min);
        assert!((top + 7.0).abs() < 0.25, "{top}");
        assert!(in_hop(MotionPhase(hop * 0.5)));
    }

    #[test]
    fn bounce_squashes_on_take_off_and_landing() {
        let hop = BOUNCE_HOP.as_secs_f32() / BOUNCE_PERIOD.as_secs_f32();
        for t in [0.17, 0.67] {
            let b = bounce(MotionPhase(hop * t));
            assert!(
                (b.sx - 1.15).abs() < 0.01 && (b.sy - 0.85).abs() < 0.01,
                "{t}: {b:?}"
            );
        }
    }
}
