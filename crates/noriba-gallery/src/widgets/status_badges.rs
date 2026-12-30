//! Terminal status marks (#158): the one status dot and the monochrome glyph marks every
//! surface draws. Shared by `TerminalListItem`, `PreviewCard`, the labels and the tray popup.

use super::status_motion::{Bounce, DotMotion, MotionPhase, bounce};
use crate::primitives::{IconName, Rect, Spinner};
use crate::tokens::{Palette, Rgb};
use crate::ui_fonts::UiFonts;
use noriba_render::{Bounds, Canvas, HAlign, Paint, TextRun, VAlign};

/// One glyph mark of the right-hand stack, in its right-to-left order (#158: the status
/// variants became `StatusDot`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeKind {
    Dead,
    Bell,
    ViewerOpened,
    MsgAutoEnter,
    MsgManual,
    /// #438: deliveries wait for the person's input; replaces the messaging mark.
    MsgHeld,
    /// #87: the OS of the host a remote terminal runs on.
    RemoteMac,
    RemoteWindows,
    RemoteLinux,
    RemoteOther,
    /// #87: a remote terminal whose connection went quiet.
    RemoteStale,
}

/// Side of a badge slot.
pub const BADGE_SIZE_PX: f32 = 16.0;

/// Size of a brand glyph: 14px fills the 16px slot about as much as a 16px symbol beside it
/// (the logos are 448 / 512 em wide, 12px wide here).
const BRAND_GLYPH_PX: f32 = 14.0;

/// Diameter of the status dot (#158).
pub const STATUS_DOT_PX: f32 = 8.0;

/// The one status dot every surface shows (#158); its color and bounce carry the meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusDot {
    /// An agent waits for permission, an answer or a login.
    Waiting,
    /// An agent finished.
    Done,
    /// An agent stopped on an error.
    Error,
    /// A command failed.
    Failed,
    /// An agent works.
    Running,
    /// An agent is in standby / ready for work (#177).
    AgentIdle,
    /// A plain running process (not an agent).
    Process,
}

/// What the dot is drawn on, which picks the palette variant that keeps 3:1 contrast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DotSurface {
    Panel,
    /// The always-dark terminal header.
    TerminalHeader,
}

impl StatusDot {
    /// The dot of one wait kind (the single mapping, #158).
    pub fn for_wait(kind: super::WaitKind) -> StatusDot {
        use super::WaitKind;
        match kind {
            WaitKind::Permission | WaitKind::Question | WaitKind::Auth => StatusDot::Waiting,
            WaitKind::Done => StatusDot::Done,
            WaitKind::Error => StatusDot::Error,
        }
    }

    pub fn color(self, palette: &Palette, on: DotSurface) -> Rgb {
        match (on, self) {
            (DotSurface::Panel, StatusDot::Waiting) => palette.attention,
            (DotSurface::Panel, StatusDot::Done) => palette.status_success,
            (DotSurface::Panel, StatusDot::Error | StatusDot::Failed) => palette.status_failed,
            (DotSurface::Panel, StatusDot::Running | StatusDot::AgentIdle) => {
                palette.status_running
            }
            (DotSurface::Panel, StatusDot::Process) => palette.on_surface_variant,
            (DotSurface::TerminalHeader, StatusDot::Waiting) => palette.attention_on_header,
            (DotSurface::TerminalHeader, StatusDot::Done) => palette.status_success_on_header,
            (DotSurface::TerminalHeader, StatusDot::Error | StatusDot::Failed) => {
                palette.status_failed_on_header
            }
            (DotSurface::TerminalHeader, StatusDot::Running | StatusDot::AgentIdle) => {
                palette.status_running_on_header
            }
            (DotSurface::TerminalHeader, StatusDot::Process) => {
                palette.terminal_fg.over(palette.terminal_header, 0.55)
            }
        }
    }

    /// Only the dots that ask for the user bounce; a working agent spins instead (#177, #272).
    pub fn bounces(self) -> bool {
        matches!(
            self,
            StatusDot::Waiting | StatusDot::Done | StatusDot::Error
        )
    }

    /// Only a working agent spins (#272): its dot is a spinner, not a disc.
    pub fn spins(self) -> bool {
        matches!(self, StatusDot::Running)
    }
}

/// The bounds of a `size` px dot centred on `center` (pure). With a bounce it hops by
/// `dy * hop_scale` and squashes by the full `sx` / `sy`, anchored on its bottom edge. Shared
/// by `draw_status_dot` and the rail's tile dot, which keeps half the hop inside its list clip.
pub fn bounced_dot_bounds(
    center: (f32, f32),
    size: f32,
    bounce: Option<Bounce>,
    hop_scale: f32,
) -> Bounds {
    let (dy, sx, sy) = bounce.map_or((0.0, 1.0, 1.0), |b| (b.dy * hop_scale, b.sx, b.sy));
    let (w, h) = (size * sx, size * sy);
    let cy = center.1 + dy + size / 2.0 - h / 2.0;
    Bounds {
        left: center.0 - w / 2.0,
        top: cy - h / 2.0,
        right: center.0 + w / 2.0,
        bottom: cy + h / 2.0,
    }
}

/// Outer diameter of the working-agent spinner (#272).
pub const SPINNER_PX: f32 = 9.0;
/// Stroke width of the spinner's track ring and arc (#272).
pub const SPINNER_STROKE_PX: f32 = 2.0;
/// Alpha of the spinner's track ring (#272).
pub const SPINNER_TRACK_ALPHA: f32 = 0.25;
/// Length of the spinner's arc in degrees (#272).
pub const SPINNER_SWEEP_DEG: f32 = 90.0;

/// Draw the working-agent spinner (#272): a faint track ring and a 90° arc turning clockwise.
/// Phase 0 starts the arc at 12 o'clock; `None` draws it at phase 0.
pub fn draw_working_spinner(
    canvas: &mut dyn Canvas,
    center: (f32, f32),
    color: Rgb,
    phase: Option<MotionPhase>,
) {
    // The stroke is centred on this radius, so the outer diameter is `SPINNER_PX`.
    let r = (SPINNER_PX - SPINNER_STROKE_PX) / 2.0;
    canvas.stroke_rounded_rect(
        Bounds {
            left: center.0 - r,
            top: center.1 - r,
            right: center.0 + r,
            bottom: center.1 + r,
        },
        r,
        color.with_alpha(SPINNER_TRACK_ALPHA),
        SPINNER_STROKE_PX,
    );
    let p = phase.map_or(0.0, |m| m.0);
    Spinner {
        center,
        radius: r,
        color: (color.r, color.g, color.b, 255),
        // `stroke_arc` measures angle 0 at 3 o'clock; a quarter turn back puts phase 0 at 12.
        phase: (p - 0.25).rem_euclid(1.0),
        sweep_deg: SPINNER_SWEEP_DEG,
        width: SPINNER_STROKE_PX,
    }
    .draw(canvas);
}

/// Draw `dot`: a working agent as the spinner (#272), any other dot as an 8 px disc that, with a bounce phase, hops and squashes anchored on its bottom edge.
pub fn draw_status_dot(
    canvas: &mut dyn Canvas,
    palette: &Palette,
    center: (f32, f32),
    dot: StatusDot,
    on: DotSurface,
    motion: DotMotion,
) {
    if dot.spins() {
        draw_working_spinner(canvas, center, dot.color(palette, on), motion.spin);
        return;
    }
    let bounce_phase = motion.bounce.filter(|_| dot.bounces());
    let bounds = bounced_dot_bounds(center, STATUS_DOT_PX, bounce_phase.map(bounce), 1.0);
    canvas.fill_rounded_rect(
        bounds,
        (bounds.right - bounds.left).min(bounds.bottom - bounds.top) / 2.0,
        &Paint::Solid(dot.color(palette, on).with_alpha(1.0)),
    );
}

/// Which bundled icon font a mark glyph comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlyphFont {
    Symbols,
    Brands,
}

impl BadgeKind {
    /// The monochrome glyph of a mark (#158).
    pub fn mark_glyph(self) -> (char, GlyphFont) {
        let symbol = |i: IconName| (i.codepoint(), GlyphFont::Symbols);
        match self {
            BadgeKind::MsgAutoEnter => symbol(IconName::Bolt),
            BadgeKind::MsgManual => symbol(IconName::Pause),
            BadgeKind::MsgHeld => symbol(IconName::Hourglass),
            BadgeKind::Dead => symbol(IconName::PowerOff),
            BadgeKind::Bell => symbol(IconName::Bell),
            BadgeKind::ViewerOpened => symbol(IconName::Description),
            BadgeKind::RemoteStale => symbol(IconName::LinkOff),
            BadgeKind::RemoteOther => symbol(IconName::Computer),
            BadgeKind::RemoteMac => ('\u{F179}', GlyphFont::Brands),
            BadgeKind::RemoteWindows => ('\u{F17A}', GlyphFont::Brands),
            BadgeKind::RemoteLinux => ('\u{F17C}', GlyphFont::Brands),
        }
    }
}

/// Size of a Material Symbols mark inside the 16 px slot.
const MARK_SYMBOL_PX: f32 = 16.0;

/// Draw the monochrome mark of `kind` centred in the 16 px slot `rect` in `color`.
pub fn draw_mark(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    rect: Rect,
    kind: BadgeKind,
    color: Rgb,
) {
    let (ch, font) = kind.mark_glyph();
    let font = match font {
        GlyphFont::Symbols => fonts.symbols_font(MARK_SYMBOL_PX),
        GlyphFont::Brands => fonts.brands_font(BRAND_GLYPH_PX),
    };
    let mut buf = [0u8; 4];
    canvas.draw_text(&TextRun {
        text: ch.encode_utf8(&mut buf),
        font,
        bounds: Bounds::from(rect),
        color: color.with_alpha(1.0),
        h_align: HAlign::Center,
        v_align: VAlign::Center,
        wrap: false,
        clip: false,
        color_glyphs: false,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
    use std::rc::Rc;

    fn setup() -> (UiFonts, Palette) {
        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
        (
            fonts,
            Palette::for_theme(noriba_config::AppTheme::default()),
        )
    }

    #[test]
    fn the_stack_leaves_process_running_and_wait_to_the_dot() {
        use crate::widgets::terminal_badges::{TerminalBadges, WaitKind};
        let b = TerminalBadges {
            process: true,
            running: true,
            attention: Some(WaitKind::Question),
            ..Default::default()
        };
        assert!(b.stack().is_empty());
    }

    #[test]
    fn for_wait_maps_kinds_to_dots() {
        use super::super::WaitKind;
        assert_eq!(
            StatusDot::for_wait(WaitKind::Permission),
            StatusDot::Waiting
        );
        assert_eq!(StatusDot::for_wait(WaitKind::Question), StatusDot::Waiting);
        assert_eq!(StatusDot::for_wait(WaitKind::Auth), StatusDot::Waiting);
        assert_eq!(StatusDot::for_wait(WaitKind::Done), StatusDot::Done);
        assert_eq!(StatusDot::for_wait(WaitKind::Error), StatusDot::Error);
    }

    #[test]
    fn waits_bounce_and_only_running_spins() {
        assert!(
            StatusDot::Waiting.bounces() && StatusDot::Done.bounces() && StatusDot::Error.bounces()
        );
        assert!(
            !StatusDot::Running.bounces()
                && !StatusDot::Failed.bounces()
                && !StatusDot::AgentIdle.bounces()
                && !StatusDot::Process.bounces()
        );
        assert!(StatusDot::Running.spins());
        assert!(
            !StatusDot::Waiting.spins()
                && !StatusDot::Done.spins()
                && !StatusDot::Error.spins()
                && !StatusDot::Failed.spins()
                && !StatusDot::AgentIdle.spins()
                && !StatusDot::Process.spins()
        );
    }

    #[test]
    fn dot_colors_come_from_the_palette() {
        let p = Palette::for_theme(noriba_config::AppTheme::default());
        assert_eq!(StatusDot::Waiting.color(&p, DotSurface::Panel), p.attention);
        assert_eq!(
            StatusDot::Done.color(&p, DotSurface::Panel),
            p.status_success
        );
        assert_eq!(
            StatusDot::Error.color(&p, DotSurface::Panel),
            p.status_failed
        );
        assert_eq!(
            StatusDot::Failed.color(&p, DotSurface::Panel),
            p.status_failed
        );
        assert_eq!(
            StatusDot::Running.color(&p, DotSurface::Panel),
            p.status_running
        );
        assert_eq!(
            StatusDot::AgentIdle.color(&p, DotSurface::Panel),
            p.status_running
        );
        assert_eq!(
            StatusDot::Process.color(&p, DotSurface::Panel),
            p.on_surface_variant
        );
    }

    #[test]
    fn dot_colors_on_the_terminal_header_use_the_header_tuned_colors() {
        let p = Palette::for_theme(noriba_config::AppTheme::default());
        let h = DotSurface::TerminalHeader;
        assert_eq!(StatusDot::Waiting.color(&p, h), p.attention_on_header);
        assert_eq!(StatusDot::Done.color(&p, h), p.status_success_on_header);
        assert_eq!(StatusDot::Error.color(&p, h), p.status_failed_on_header);
        assert_eq!(StatusDot::Failed.color(&p, h), p.status_failed_on_header);
        assert_eq!(StatusDot::Running.color(&p, h), p.status_running_on_header);
        assert_eq!(
            StatusDot::AgentIdle.color(&p, h),
            p.status_running_on_header
        );
    }

    #[test]
    fn process_dot_on_terminal_header_uses_dimmed_terminal_fg() {
        let p = Palette::for_theme(noriba_config::AppTheme::default());
        assert_eq!(
            StatusDot::Process.color(&p, DotSurface::TerminalHeader),
            p.terminal_fg.over(p.terminal_header, 0.55)
        );
    }

    #[test]
    fn a_still_dot_is_one_8px_disc_centred() {
        let p = Palette::for_theme(noriba_config::AppTheme::default());
        let mut c = RecordingCanvas::new(1.0);
        draw_status_dot(
            &mut c,
            &p,
            (20.0, 30.0),
            StatusDot::AgentIdle,
            DotSurface::Panel,
            DotMotion::default(),
        );
        assert_eq!(c.cmds.len(), 1);
        let DrawCmd::FillRoundedRect {
            bounds,
            radius,
            paint,
        } = &c.cmds[0]
        else {
            panic!("{:?}", c.cmds[0]);
        };
        assert_eq!(
            (bounds.left, bounds.top, bounds.right, bounds.bottom),
            (16.0, 26.0, 24.0, 34.0)
        );
        assert_eq!(*radius, 4.0);
        assert_eq!(
            *paint,
            noriba_render::Paint::Solid(p.status_running.with_alpha(1.0))
        );
    }

    /// Whether two angles are the same turn position (modulo 2π, 1e-4).
    fn same_angle(a: f32, b: f32) -> bool {
        use std::f32::consts::TAU;
        let d = (a - b).rem_euclid(TAU);
        d < 1e-4 || d > TAU - 1e-4
    }

    /// The commands of a working dot: the track ring and the arc.
    fn working_cmds(on: DotSurface, motion: DotMotion) -> Vec<DrawCmd> {
        let p = Palette::for_theme(noriba_config::AppTheme::default());
        let mut c = RecordingCanvas::new(1.0);
        draw_status_dot(&mut c, &p, (20.0, 30.0), StatusDot::Running, on, motion);
        c.cmds
    }

    #[test]
    fn a_working_dot_is_a_track_ring_and_a_quarter_arc() {
        use super::super::status_motion::MotionPhase;
        use std::f32::consts::{FRAC_PI_2, TAU};
        let p = Palette::for_theme(noriba_config::AppTheme::default());
        let cmds = working_cmds(
            DotSurface::Panel,
            DotMotion {
                bounce: None,
                spin: Some(MotionPhase(0.25)),
            },
        );
        assert_eq!(cmds.len(), 2, "{cmds:?}");
        let r = (SPINNER_PX - SPINNER_STROKE_PX) / 2.0;
        assert_eq!(r, 3.5);
        let DrawCmd::StrokeRoundedRect {
            bounds,
            radius,
            color,
            width,
        } = &cmds[0]
        else {
            panic!("{:?}", cmds[0]);
        };
        assert_eq!(
            (bounds.left, bounds.top, bounds.right, bounds.bottom),
            (20.0 - r, 30.0 - r, 20.0 + r, 30.0 + r)
        );
        assert_eq!(*radius, r);
        assert_eq!(*color, p.status_running.with_alpha(SPINNER_TRACK_ALPHA));
        assert_eq!(*width, 2.0);
        let DrawCmd::StrokeArc {
            center,
            radius,
            start_rad,
            sweep_rad,
            color,
            width,
        } = &cmds[1]
        else {
            panic!("{:?}", cmds[1]);
        };
        assert_eq!((center.x, center.y), (20.0, 30.0));
        assert_eq!(*radius, r);
        assert!((sweep_rad - FRAC_PI_2).abs() < 1e-4);
        assert_eq!(*width, 2.0);
        assert_eq!(*color, p.status_running.with_alpha(1.0));
        assert!(
            same_angle(*start_rad, 0.25 * TAU - FRAC_PI_2),
            "{start_rad}"
        );
    }

    #[test]
    fn a_still_working_dot_starts_at_twelve_o_clock() {
        use std::f32::consts::FRAC_PI_2;
        let cmds = working_cmds(DotSurface::Panel, DotMotion::default());
        let DrawCmd::StrokeArc { start_rad, .. } = &cmds[1] else {
            panic!("{:?}", cmds[1]);
        };
        assert!(same_angle(*start_rad, -FRAC_PI_2), "{start_rad}");
    }

    #[test]
    fn a_working_dot_ignores_a_bounce_phase() {
        use super::super::status_motion::MotionPhase;
        let still = working_cmds(DotSurface::Panel, DotMotion::default());
        let bounced = working_cmds(
            DotSurface::Panel,
            DotMotion {
                bounce: Some(MotionPhase(0.1)),
                spin: None,
            },
        );
        assert_eq!(still, bounced);
    }

    #[test]
    fn a_working_dot_on_the_header_uses_the_header_color() {
        let p = Palette::for_theme(noriba_config::AppTheme::default());
        let cmds = working_cmds(DotSurface::TerminalHeader, DotMotion::default());
        let DrawCmd::StrokeArc { color, .. } = &cmds[1] else {
            panic!("{:?}", cmds[1]);
        };
        assert_eq!(*color, p.status_running_on_header.with_alpha(1.0));
    }

    #[test]
    fn a_bouncing_dot_hops_up_and_squashes_on_the_ground() {
        use super::super::status_motion::{BOUNCE_PERIOD, MotionPhase};
        let p = Palette::for_theme(noriba_config::AppTheme::default());
        let disc = |phase: f32| {
            let mut c = RecordingCanvas::new(1.0);
            draw_status_dot(
                &mut c,
                &p,
                (20.0, 30.0),
                StatusDot::Waiting,
                DotSurface::Panel,
                DotMotion {
                    bounce: Some(MotionPhase(phase)),
                    spin: None,
                },
            );
            let DrawCmd::FillRoundedRect { bounds, .. } = &c.cmds[0] else {
                panic!()
            };
            *bounds
        };
        let hop = 650.0 / BOUNCE_PERIOD.as_millis() as f32;
        let peak = disc(hop * 0.42);
        assert!((peak.bottom - (34.0 - 7.0)).abs() < 0.3, "{peak:?}");
        let squash = disc(hop * 0.17);
        assert!(squash.right - squash.left > 8.0 && squash.bottom - squash.top < 8.0);
        assert_eq!(squash.bottom, 34.0, "bottom stays anchored on the ground");
        let rest = disc(0.5);
        assert_eq!(
            (rest.left, rest.top, rest.right, rest.bottom),
            (16.0, 26.0, 24.0, 34.0)
        );
    }

    #[test]
    fn every_mark_is_a_monochrome_glyph() {
        use BadgeKind::*;
        for k in [
            MsgAutoEnter,
            MsgManual,
            MsgHeld,
            Dead,
            Bell,
            ViewerOpened,
            RemoteStale,
            RemoteMac,
            RemoteWindows,
            RemoteLinux,
            RemoteOther,
        ] {
            let (ch, _) = k.mark_glyph();
            assert!(
                ('\u{E000}'..='\u{F8FF}').contains(&ch),
                "{k:?} is a private-use icon glyph, not an emoji"
            );
        }
        assert_eq!(RemoteMac.mark_glyph(), ('\u{F179}', GlyphFont::Brands));
        assert_eq!(RemoteWindows.mark_glyph(), ('\u{F17A}', GlyphFont::Brands));
        assert_eq!(RemoteLinux.mark_glyph(), ('\u{F17C}', GlyphFont::Brands));
    }

    #[test]
    fn the_held_mark_is_the_hourglass() {
        assert_eq!(
            BadgeKind::MsgHeld.mark_glyph(),
            ('\u{ea5b}', GlyphFont::Symbols)
        );
    }

    #[test]
    fn draw_mark_uses_the_given_color_without_color_glyphs() {
        let (fonts, _) = setup();
        let given = Rgb::new(10, 120, 200);
        let mut c = RecordingCanvas::new(1.0);
        draw_mark(
            &mut c,
            &fonts,
            Rect::new(0.0, 0.0, 16.0, 16.0),
            BadgeKind::Bell,
            given,
        );
        assert_eq!(c.cmds.len(), 1);
        let DrawCmd::Text {
            color,
            color_glyphs,
            ..
        } = &c.cmds[0]
        else {
            panic!()
        };
        assert_eq!(*color, given.with_alpha(1.0));
        assert!(!*color_glyphs);
    }

    #[test]
    fn bounced_dot_bounds_scales_only_the_hop() {
        let center = (20.0, 30.0);
        let still = bounced_dot_bounds(center, STATUS_DOT_PX, None, 1.0);
        assert_eq!(
            still,
            Bounds {
                left: 16.0,
                top: 26.0,
                right: 24.0,
                bottom: 34.0
            }
        );
        let b = bounce(MotionPhase(0.42 * 650.0 / 2400.0));
        let full = bounced_dot_bounds(center, STATUS_DOT_PX, Some(b), 1.0);
        let half = bounced_dot_bounds(center, STATUS_DOT_PX, Some(b), 0.5);
        assert!(((full.bottom - still.bottom) - b.dy).abs() < 1e-4);
        assert!(((half.bottom - still.bottom) - b.dy * 0.5).abs() < 1e-4);
        assert!(
            ((full.right - full.left) - (half.right - half.left)).abs() < 1e-4,
            "the squash is not scaled"
        );
    }
}
