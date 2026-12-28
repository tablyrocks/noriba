//! Material Symbols Rounded icon primitive.
//!
//! Codepoints come from the Material Symbols codepoint list
//! (https://fonts.google.com/icons — click any icon, then check the
//! Ligature / Codepoint pane). Kept as an explicit enum here so a typo
//! in `Icon::new("erdit")` is a compile error, not a mystery blank
//! glyph at runtime.

use crate::primitives::Rect;
use crate::tokens::Rgb;
use crate::ui_fonts::UiFonts;
use noriba_render::{Bounds, Canvas, HAlign, TextRun, VAlign};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconName {
    /// `+` — new terminal / new project button
    Add,
    /// pencil — edit / rename
    Edit,
    /// trash bin — delete
    Delete,
    /// `x` — close card / dismiss
    Close,
    /// `<` — carousel scroll left
    ChevronLeft,
    /// `>` — carousel scroll right
    ChevronRight,
    /// `v` — project node expand/collapse chevron
    ChevronDown,
    /// terminal glyph — placeholder for empty state / branding
    Terminal,
    /// gear — terminal settings
    Settings,
    /// bell — notifications
    Bell,
    /// `«` — collapse the sidebar into the rail (v0.5.1).
    DoubleArrowLeft,
    /// `»` — expand the rail back into the sidebar (v0.5.1).
    DoubleArrowRight,
    /// `^^` — hide the preview carousel (#139).
    DoubleArrowUp,
    /// `vv` — show the preview carousel again (#139).
    DoubleArrowDown,
    /// lightning bolt: messages are typed and sent automatically (#158).
    Bolt,
    /// pause: messages wait for a manual send (#158).
    Pause,
    /// power symbol: the terminal's process has exited (#158).
    PowerOff,
    /// document: a file is open in the viewer (#158).
    Description,
    /// broken link: the remote connection went quiet (#158).
    LinkOff,
    /// monitor: a remote host of an unknown OS (#158).
    Computer,
    /// `<-`: browser back (#169).
    ArrowBack,
    /// `->`: browser forward (#169).
    ArrowForward,
    /// circular arrow: browser reload (#169).
    Refresh,
    /// filled square: stop loading (#169).
    Stop,
    /// closed padlock: https without errors (#169).
    Lock,
    /// open padlock: plain http (#169).
    LockOpen,
    /// arrow out of a box: open in the OS browser (#169).
    OpenInNew,
    /// globe: the web pane of a terminal (#169).
    Language,
    /// triangle with an exclamation mark: a project has a PC that does not connect (#375).
    Warning,
    /// check mark: mark a pin done (#446).
    Check,
    /// push pin: the open pins (#446).
    PushPin,
}

impl IconName {
    /// Material Symbols codepoints (PUA range). Verified against the
    /// Google Fonts Material Symbols codepoint list on 2026-09-11. If a
    /// symbol renders as a blank .notdef box at runtime, the codepoint
    /// here is stale — regenerate the mapping from the current font
    /// version.
    pub fn codepoint(&self) -> char {
        match self {
            Self::Add => '\u{e145}',
            Self::Edit => '\u{e3c9}',
            Self::Delete => '\u{e872}',
            Self::Close => '\u{e5cd}',
            Self::ChevronLeft => '\u{e5cb}',
            Self::ChevronRight => '\u{e5cc}',
            Self::ChevronDown => '\u{e5cf}',
            Self::Terminal => '\u{eb8e}',
            Self::Settings => '\u{e8b8}',
            Self::Bell => '\u{e7f4}',
            Self::DoubleArrowLeft => '\u{eac3}',
            Self::DoubleArrowRight => '\u{eac9}',
            Self::DoubleArrowUp => '\u{eacf}',
            Self::DoubleArrowDown => '\u{ead0}',
            Self::Bolt => '\u{ea0b}',
            Self::Pause => '\u{e034}',
            Self::PowerOff => '\u{e8ac}',
            Self::Description => '\u{e873}',
            Self::LinkOff => '\u{e16f}',
            Self::Computer => '\u{e30a}',
            Self::ArrowBack => '\u{e5c4}',
            Self::ArrowForward => '\u{e5c8}',
            Self::Refresh => '\u{e5d5}',
            Self::Stop => '\u{e047}',
            Self::Lock => '\u{e897}',
            Self::LockOpen => '\u{e898}',
            Self::OpenInNew => '\u{e89e}',
            Self::Language => '\u{e894}',
            Self::Warning => '\u{e002}',
            Self::Check => '\u{e5ca}',
            Self::PushPin => '\u{f10d}',
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Icon {
    pub rect: Rect,
    pub name: IconName,
    /// Nominal size in px. Material Symbols is designed at 24/40/48; use
    /// 24 for buttons, 20 for chip decorations, 48 for empty-state.
    pub size_px: f32,
    pub color: Rgb,
    pub alpha: f32,
}

impl Icon {
    pub fn new(rect: Rect, name: IconName, size_px: f32, color: Rgb) -> Self {
        Self {
            rect,
            name,
            size_px,
            color,
            alpha: 1.0,
        }
    }

    /// Draw the glyph centered in `rect` in the Material Symbols font at
    /// `size_px` (icons are not part of the Typography tokens, so the
    /// font comes from `UiFonts::symbols_font` rather than a TextStyle).
    pub fn draw(&self, canvas: &mut dyn Canvas, fonts: &UiFonts) {
        let mut buf = [0u8; 4];
        let s = self.name.codepoint().encode_utf8(&mut buf);
        canvas.draw_text(&TextRun {
            text: s,
            font: fonts.symbols_font(self.size_px),
            bounds: Bounds::from(self.rect),
            color: self.color.with_alpha(self.alpha),
            h_align: HAlign::Center,
            v_align: VAlign::Center,
            wrap: false,
            clip: false,
            color_glyphs: true,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bell_icon_codepoint() {
        assert_eq!(IconName::Bell.codepoint(), '\u{e7f4}');
    }

    #[test]
    fn add_icon_codepoint_is_pua() {
        // Sanity: every Material Symbols codepoint lives in the
        // Unicode Private Use Area (E000..F8FF).
        for icon in [
            IconName::Add,
            IconName::Edit,
            IconName::Delete,
            IconName::Close,
            IconName::ChevronLeft,
            IconName::ChevronRight,
            IconName::ChevronDown,
            IconName::Terminal,
            IconName::Settings,
            IconName::Bell,
            IconName::Check,
            IconName::PushPin,
            IconName::DoubleArrowLeft,
            IconName::DoubleArrowRight,
            IconName::DoubleArrowUp,
            IconName::DoubleArrowDown,
        ] {
            let cp = icon.codepoint() as u32;
            assert!((0xE000..=0xF8FF).contains(&cp), "{:?} = U+{:04X}", icon, cp);
        }
    }

    #[test]
    fn double_arrows_use_the_material_symbols_codepoints() {
        assert_eq!(IconName::DoubleArrowLeft.codepoint(), '\u{eac3}');
        assert_eq!(IconName::DoubleArrowRight.codepoint(), '\u{eac9}');
        assert_eq!(IconName::DoubleArrowUp.codepoint(), '\u{eacf}');
        assert_eq!(IconName::DoubleArrowDown.codepoint(), '\u{ead0}');
    }

    #[test]
    fn add_and_close_have_distinct_codepoints() {
        // Regression guard: an earlier attempt used the same codepoint
        // for two icons and both rendered as `x`.
        assert_ne!(IconName::Add.codepoint(), IconName::Close.codepoint());
    }

    #[test]
    fn draw_emits_a_centered_unclipped_run_of_the_codepoint() {
        use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
        use std::rc::Rc;

        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
        let rect = Rect::new(8.0, 8.0, 24.0, 24.0);
        let color = Rgb::new(9, 8, 7);
        let mut icon = Icon::new(rect, IconName::Bell, 20.0, color);
        icon.alpha = 0.5;

        let mut canvas = RecordingCanvas::new(1.0);
        icon.draw(&mut canvas, &fonts);
        assert_eq!(
            canvas.cmds,
            vec![DrawCmd::Text {
                text: "\u{e7f4}".to_string(),
                font: fonts.symbols_font(20.0),
                bounds: Bounds::from(rect),
                color: color.with_alpha(0.5),
                h_align: HAlign::Center,
                v_align: VAlign::Center,
                wrap: false,
                clip: false,
                color_glyphs: true,
            }]
        );
    }
}
