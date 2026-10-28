//! v0.4.23: terminal status badges drawn as color emoji (spec §3.2).
//! Shared by `TerminalListItem` and `PreviewCard`.

use crate::primitives::{Rect, Text};
use crate::tokens::{BRAND_WINDOWS, Palette, TextStyle};
use crate::ui_fonts::UiFonts;
use noriba_render::{Bounds, Canvas, HAlign, TextRun, VAlign};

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
}
