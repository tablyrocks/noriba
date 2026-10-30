//! v0.4.23: terminal status badges drawn as color emoji (spec §3.2).
//! Shared by `TerminalListItem` and `PreviewCard`.

use super::status_motion::{MotionPhase, bounce};
use crate::primitives::{IconName, Rect, Text};
use crate::tokens::{BRAND_WINDOWS, Palette, Rgb, TextStyle};
use crate::ui_fonts::UiFonts;
use noriba_render::{Bounds, Canvas, HAlign, Paint, TextRun, VAlign};

/// One badge, in the stack's right-to-left order: 👻 🔺 ✋ 🔊 ⏳ 📄 (⚙️, a plain process, takes the ⏳ slot and is hidden while waiting).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeKind {
    Dead,
    Failed,
    Attention,
    Bell,
    Running,
    /// #144: a plain running process (not an agent); static, never animated.
    Process,
    ViewerOpened,
    MsgAutoEnter,
    MsgManual,
    /// #87: the OS of the host a remote terminal runs on.
    RemoteMac,
    RemoteWindows,
    RemoteLinux,
    RemoteOther,
    /// #87: a remote terminal whose connection went quiet.
    RemoteStale,
    /// OSC 7501 Program Status badges (#112).
    AttentionQuestion,
    AttentionAuth,
    AttentionDone,
    AttentionError,
}

impl BadgeKind {
    /// The attention badge of one wait kind (the single mapping, #144).
    pub fn for_wait(kind: super::WaitKind) -> BadgeKind {
        use super::WaitKind;
        match kind {
            WaitKind::Permission => BadgeKind::Attention,
            WaitKind::Question => BadgeKind::AttentionQuestion,
            WaitKind::Auth => BadgeKind::AttentionAuth,
            WaitKind::Done => BadgeKind::AttentionDone,
            WaitKind::Error => BadgeKind::AttentionError,
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            BadgeKind::Dead => "👻",
            BadgeKind::Failed => "🔺",
            BadgeKind::Attention => "✋",
            BadgeKind::Bell => "🔊",
            BadgeKind::Running => "⏳",
            BadgeKind::Process => "⚙️",
            BadgeKind::ViewerOpened => "📄",
            BadgeKind::MsgAutoEnter => "⚡",
            BadgeKind::MsgManual => "⏸️",
            BadgeKind::RemoteMac => "🍎",
            BadgeKind::RemoteWindows => "🪟",
            BadgeKind::RemoteLinux => "🐧",
            BadgeKind::RemoteOther => "🖥️",
            BadgeKind::RemoteStale => "🔌",
            BadgeKind::AttentionQuestion => "❓",
            BadgeKind::AttentionAuth => "🔑",
            BadgeKind::AttentionDone => "✅",
            BadgeKind::AttentionError => "❌",
        }
    }
}

/// Side of a badge slot.
pub const BADGE_SIZE_PX: f32 = 16.0;

/// Draw `kind`'s emoji centred in the 16px slot `rect`. The color glyph
/// comes from the system emoji font (Segoe UI Emoji / Apple Color Emoji);
/// `on_surface` only colours a monochrome fallback.
pub fn draw_emoji_badge(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    rect: Rect,
    kind: BadgeKind,
) {
    let style = TextStyle::BodySm;
    let lh = style.line_height_px();
    Text::new(
        Rect::new(
            rect.x - 2.0,
            rect.y + (rect.height - lh) / 2.0,
            rect.width + 4.0,
            lh,
        ),
        kind.glyph(),
        style,
        palette.on_surface,
    )
    .centered()
    .draw(canvas, fonts);
}

/// The brand glyph (from Font Awesome Free Brands) for `kind`, when it has one: the Windows
/// and Apple logos. Every other kind is an emoji.
pub fn brand_glyph(kind: BadgeKind) -> Option<&'static str> {
    match kind {
        BadgeKind::RemoteWindows => Some("\u{F17A}"),
        BadgeKind::RemoteMac => Some("\u{F179}"),
        _ => None,
    }
}

/// Size of a brand glyph: 14px fills the 16px slot about as much as the
/// 12px emoji beside it (the logos are 448 / 512 em wide, 12px wide here).
const BRAND_GLYPH_PX: f32 = 14.0;

/// Draw `kind` in the 16px slot `rect`: the Windows and Apple logos from the
/// bundled "Noriba Brand Glyphs" font (spec D9), an emoji for every other
/// kind.
pub fn draw_badge(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    rect: Rect,
    kind: BadgeKind,
) {
    let Some(glyph) = brand_glyph(kind) else {
        draw_emoji_badge(canvas, fonts, palette, rect, kind);
        return;
    };
    let color = match kind {
        BadgeKind::RemoteWindows => BRAND_WINDOWS,
        _ => palette.on_surface,
    };
    canvas.draw_text(&TextRun {
        text: glyph,
        font: fonts.brands_font(BRAND_GLYPH_PX),
        bounds: Bounds::from(rect),
        color: color.with_alpha(1.0),
        h_align: HAlign::Center,
        v_align: VAlign::Center,
        wrap: false,
        clip: false,
        color_glyphs: false,
    });
}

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
            (DotSurface::Panel, StatusDot::Running) => palette.status_running,
            (DotSurface::Panel, StatusDot::Process) => palette.on_surface_variant,
            (DotSurface::TerminalHeader, StatusDot::Waiting) => palette.attention_on_header,
            (DotSurface::TerminalHeader, StatusDot::Done) => palette.status_success_on_header,
            (DotSurface::TerminalHeader, StatusDot::Error | StatusDot::Failed) => {
                palette.status_failed_on_header
            }
            (DotSurface::TerminalHeader, StatusDot::Running) => palette.status_running_on_header,
            (DotSurface::TerminalHeader, StatusDot::Process) => {
                palette.terminal_fg.over(palette.terminal_header, 0.55)
            }
        }
    }

    /// Only the dots that ask for the user bounce.
    pub fn bounces(self) -> bool {
        matches!(
            self,
            StatusDot::Waiting | StatusDot::Done | StatusDot::Error
        )
    }
}

/// Draw `dot` as an 8 px disc centred on `center`; with a bounce phase it hops and squashes, anchored on its bottom edge.
pub fn draw_status_dot(
    canvas: &mut dyn Canvas,
    palette: &Palette,
    center: (f32, f32),
    dot: StatusDot,
    on: DotSurface,
    bounce_phase: Option<MotionPhase>,
) {
    let (dy, sx, sy) = bounce_phase
        .map(bounce)
        .map_or((0.0, 1.0, 1.0), |b| (b.dy, b.sx, b.sy));
    let (w, h) = (STATUS_DOT_PX * sx, STATUS_DOT_PX * sy);
    let cy = center.1 + dy + STATUS_DOT_PX / 2.0 - h / 2.0;
    canvas.fill_rounded_rect(
        Bounds {
            left: center.0 - w / 2.0,
            top: cy - h / 2.0,
            right: center.0 + w / 2.0,
            bottom: cy + h / 2.0,
        },
        w.min(h) / 2.0,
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
    /// The monochrome glyph of a mark (#158); `None` for the status variants that became dots.
    pub fn mark_glyph(self) -> Option<(char, GlyphFont)> {
        let symbol = |i: IconName| Some((i.codepoint(), GlyphFont::Symbols));
        match self {
            BadgeKind::MsgAutoEnter => symbol(IconName::Bolt),
            BadgeKind::MsgManual => symbol(IconName::Pause),
            BadgeKind::Dead => symbol(IconName::PowerOff),
            BadgeKind::Bell => symbol(IconName::Bell),
            BadgeKind::ViewerOpened => symbol(IconName::Description),
            BadgeKind::RemoteStale => symbol(IconName::LinkOff),
            BadgeKind::RemoteOther => symbol(IconName::Computer),
            BadgeKind::RemoteMac => Some(('\u{F179}', GlyphFont::Brands)),
            BadgeKind::RemoteWindows => Some(('\u{F17A}', GlyphFont::Brands)),
            BadgeKind::RemoteLinux => Some(('\u{F17C}', GlyphFont::Brands)),
            _ => None,
        }
    }
}

/// Size of a Material Symbols mark inside the 16 px slot.
const MARK_SYMBOL_PX: f32 = 16.0;

/// Draw the monochrome mark of `kind` centred in the 16 px slot `rect` in `color`; draws nothing for a kind without a mark.
pub fn draw_mark(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    rect: Rect,
    kind: BadgeKind,
    color: Rgb,
) {
    let Some((ch, font)) = kind.mark_glyph() else {
        return;
    };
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
    use noriba_render::{Color, DrawCmd, FakeFontLoader, FontHandle, RecordingCanvas};
    use std::rc::Rc;

    fn setup() -> (UiFonts, Palette) {
        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
        (
            fonts,
            Palette::for_theme(noriba_config::AppTheme::default()),
        )
    }

    #[test]
    fn badge_kinds_render_correct_glyphs() {
        assert_eq!(BadgeKind::Dead.glyph(), "👻");
        assert_eq!(BadgeKind::Failed.glyph(), "🔺");
        assert_eq!(BadgeKind::Attention.glyph(), "✋");
        assert_eq!(BadgeKind::Bell.glyph(), "🔊");
        assert_eq!(BadgeKind::Running.glyph(), "⏳");
        assert_eq!(BadgeKind::Process.glyph(), "⚙️");
        assert_eq!(BadgeKind::ViewerOpened.glyph(), "📄");
        assert_eq!(BadgeKind::MsgAutoEnter.glyph(), "⚡");
        assert_eq!(BadgeKind::MsgManual.glyph(), "⏸️");
    }

    #[test]
    fn for_wait_maps_every_wait_kind_to_its_attention_badge() {
        use super::super::WaitKind;
        assert_eq!(
            BadgeKind::for_wait(WaitKind::Permission),
            BadgeKind::Attention
        );
        assert_eq!(
            BadgeKind::for_wait(WaitKind::Question),
            BadgeKind::AttentionQuestion
        );
        assert_eq!(
            BadgeKind::for_wait(WaitKind::Auth),
            BadgeKind::AttentionAuth
        );
        assert_eq!(
            BadgeKind::for_wait(WaitKind::Done),
            BadgeKind::AttentionDone
        );
        assert_eq!(
            BadgeKind::for_wait(WaitKind::Error),
            BadgeKind::AttentionError
        );
    }

    #[test]
    fn osc7501_badge_glyphs_match_spec() {
        assert_eq!(BadgeKind::AttentionQuestion.glyph(), "❓");
        assert_eq!(BadgeKind::AttentionAuth.glyph(), "🔑");
        assert_eq!(BadgeKind::AttentionDone.glyph(), "✅");
        assert_eq!(BadgeKind::AttentionError.glyph(), "❌");
    }

    #[test]
    fn brand_glyph_maps_only_windows_and_apple() {
        assert_eq!(brand_glyph(BadgeKind::RemoteWindows), Some("\u{F17A}"));
        assert_eq!(brand_glyph(BadgeKind::RemoteMac), Some("\u{F179}"));
        for kind in [
            BadgeKind::RemoteLinux,
            BadgeKind::RemoteOther,
            BadgeKind::RemoteStale,
            BadgeKind::Dead,
            BadgeKind::Failed,
            BadgeKind::Attention,
            BadgeKind::Bell,
            BadgeKind::Running,
            BadgeKind::Process,
            BadgeKind::ViewerOpened,
            BadgeKind::MsgAutoEnter,
            BadgeKind::MsgManual,
            BadgeKind::AttentionQuestion,
            BadgeKind::AttentionAuth,
            BadgeKind::AttentionDone,
            BadgeKind::AttentionError,
        ] {
            assert_eq!(brand_glyph(kind), None, "{kind:?}");
        }
    }

    fn texts(canvas: &RecordingCanvas) -> Vec<(String, FontHandle, Color)> {
        canvas
            .cmds
            .iter()
            .filter_map(|c| match c {
                DrawCmd::Text {
                    text, font, color, ..
                } => Some((text.clone(), *font, *color)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn windows_and_apple_are_one_brand_glyph_in_the_brands_font() {
        let (fonts, palette) = setup();
        let slot = Rect::new(0.0, 0.0, 16.0, 16.0);
        let brands = fonts.brands_font(BRAND_GLYPH_PX);

        let mut win = RecordingCanvas::new(1.0);
        draw_badge(&mut win, &fonts, &palette, slot, BadgeKind::RemoteWindows);
        assert_eq!(
            texts(&win),
            vec![(
                "\u{F17A}".to_string(),
                brands,
                BRAND_WINDOWS.with_alpha(1.0)
            )]
        );
        assert!(
            !win.cmds
                .iter()
                .any(|c| matches!(c, DrawCmd::FillRoundedRect { .. }))
        );

        let mut mac = RecordingCanvas::new(1.0);
        draw_badge(&mut mac, &fonts, &palette, slot, BadgeKind::RemoteMac);
        assert_eq!(
            texts(&mac),
            vec![(
                "\u{F179}".to_string(),
                brands,
                palette.on_surface.with_alpha(1.0)
            )]
        );
    }

    #[test]
    fn linux_stays_an_emoji_in_the_body_font() {
        let (fonts, palette) = setup();
        let mut c = RecordingCanvas::new(1.0);
        draw_badge(
            &mut c,
            &fonts,
            &palette,
            Rect::new(0.0, 0.0, 16.0, 16.0),
            BadgeKind::RemoteLinux,
        );
        let t = texts(&c);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].0, "🐧");
        assert_ne!(t[0].1, fonts.brands_font(BRAND_GLYPH_PX));
    }

    #[test]
    fn process_badge_is_a_gear() {
        assert_eq!(BadgeKind::Process.glyph(), "⚙️");
        assert_eq!(brand_glyph(BadgeKind::Process), None);
    }

    #[test]
    fn stack_puts_process_where_running_would_be_and_hides_it_while_waiting() {
        use crate::widgets::terminal_list_item::{TerminalBadges, WaitKind};
        let b = TerminalBadges {
            process: true,
            ..Default::default()
        };
        assert_eq!(b.stack(), vec![BadgeKind::Process]);
        let w = TerminalBadges {
            process: true,
            attention: Some(WaitKind::Question),
            ..Default::default()
        };
        assert_eq!(w.stack(), vec![BadgeKind::AttentionQuestion]);
        let r = TerminalBadges {
            process: true,
            running: true,
            ..Default::default()
        };
        assert_eq!(r.stack(), vec![BadgeKind::Running]);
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
    fn only_waits_bounce() {
        assert!(
            StatusDot::Waiting.bounces() && StatusDot::Done.bounces() && StatusDot::Error.bounces()
        );
        assert!(
            !StatusDot::Failed.bounces()
                && !StatusDot::Running.bounces()
                && !StatusDot::Process.bounces()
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
            StatusDot::Running,
            DotSurface::Panel,
            None,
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
                Some(MotionPhase(phase)),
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
            Dead,
            Bell,
            ViewerOpened,
            RemoteStale,
            RemoteMac,
            RemoteWindows,
            RemoteLinux,
            RemoteOther,
        ] {
            let (ch, _) = k.mark_glyph().unwrap();
            assert!(
                ('\u{E000}'..='\u{F8FF}').contains(&ch),
                "{k:?} is a private-use icon glyph, not an emoji"
            );
        }
        assert_eq!(
            RemoteMac.mark_glyph(),
            Some(('\u{F179}', GlyphFont::Brands))
        );
        assert_eq!(
            RemoteWindows.mark_glyph(),
            Some(('\u{F17A}', GlyphFont::Brands))
        );
        assert_eq!(
            RemoteLinux.mark_glyph(),
            Some(('\u{F17C}', GlyphFont::Brands))
        );
        for k in [
            Failed,
            Attention,
            Running,
            Process,
            AttentionQuestion,
            AttentionAuth,
            AttentionDone,
            AttentionError,
        ] {
            assert_eq!(k.mark_glyph(), None, "{k:?}");
        }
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
}
