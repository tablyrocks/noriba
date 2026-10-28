//! Text drawing primitive: one `Canvas::draw_text` run in the font
//! `UiFonts` resolves for a given TextStyle.

use crate::primitives::Rect;
use crate::text_layout::{TextMeasure, end_truncate, middle_truncate, start_truncate};
use crate::tokens::{Rgb, TextStyle};
use crate::ui_fonts::UiFonts;
use noriba_render::{Bounds, Canvas, HAlign, TextRun, VAlign};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Leading,
    Center,
    Trailing,
}

/// How `Text::draw` handles content wider than `rect`. `Middle` (the
/// long-standing default, spec's elision rule for terminal/project names)
/// elides with `…`; `None` draws the content as-is, relying on the
/// caller to clip and/or scroll — used by `TextField`, whose content is
/// live-edited text rather than a display label (Manual QA finding B8:
/// eliding a text field mid-edit as "…" is disorienting).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TruncateMode {
    #[default]
    Middle,
    /// Keep the tail (`…` + the last graphemes that fit); for paths.
    Start,
    /// Keep the head (`first graphemes…`); for titles and details (#144).
    End,
    None,
}

#[derive(Debug, Clone)]
pub struct Text {
    pub rect: Rect,
    pub content: String,
    pub style: TextStyle,
    pub color: Rgb,
    pub alpha: f32,
    pub align: TextAlign,
    pub truncate: TruncateMode,
}

impl Text {
    pub fn new(rect: Rect, content: impl Into<String>, style: TextStyle, color: Rgb) -> Self {
        Self {
            rect,
            content: content.into(),
            style,
            color,
            alpha: 1.0,
            align: TextAlign::default(),
            truncate: TruncateMode::default(),
        }
    }

    pub fn with_alpha(mut self, alpha: f32) -> Self {
        self.alpha = alpha;
        self
    }

    pub fn with_align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    pub fn centered(self) -> Self {
        self.with_align(TextAlign::Center)
    }

    pub fn with_truncate(mut self, truncate: TruncateMode) -> Self {
        self.truncate = truncate;
        self
    }
}

impl Text {
    /// Draw the (possibly middle-elided) text as a single unwrapped line
    /// clipped to `rect`.
    pub fn draw(&self, canvas: &mut dyn Canvas, fonts: &UiFonts) {
        // Elide from the middle if it does not fit and the caller
        // opted in (the default). `middle_truncate` takes the
        // measurement as a closure so its logic stays testable
        // on its own; this is the only place the two are joined.
        // `TruncateMode::None` callers (e.g. `TextField`) are
        // responsible for their own clipping/scrolling instead.
        let shown = match self.truncate {
            TruncateMode::Middle => middle_truncate(&self.content, self.rect.width, |candidate| {
                fonts.measure(self.style, candidate)
            }),
            TruncateMode::Start => start_truncate(&self.content, self.rect.width, |candidate| {
                fonts.measure(self.style, candidate)
            }),
            TruncateMode::End => end_truncate(&self.content, self.rect.width, |candidate| {
                fonts.measure(self.style, candidate)
            }),
            TruncateMode::None => self.content.clone(),
        };

        canvas.draw_text(&TextRun {
            text: &shown,
            font: fonts.text_font(self.style),
            bounds: Bounds::from(self.rect),
            color: self.color.with_alpha(self.alpha),
            h_align: match self.align {
                TextAlign::Leading => HAlign::Leading,
                TextAlign::Center => HAlign::Center,
                TextAlign::Trailing => HAlign::Trailing,
            },
            v_align: VAlign::Top,
            // Single-line UI text never wraps: a second line would be
            // drawn outside the one-line-tall layout rect this widget
            // reserved.
            wrap: false,
            // CLIP is the backstop: truncation should already fit, but
            // nothing may ever paint outside its own rect.
            clip: true,
            color_glyphs: true,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::Rgb;

    #[test]
    fn new_defaults_alpha_to_one() {
        let t = Text::new(
            Rect::new(0.0, 0.0, 100.0, 20.0),
            "hello",
            TextStyle::BodyMd,
            Rgb::new(0, 0, 0),
        );
        assert_eq!(t.alpha, 1.0);
        assert_eq!(t.content, "hello");
    }

    #[test]
    fn with_alpha_overrides() {
        let t = Text::new(
            Rect::new(0.0, 0.0, 100.0, 20.0),
            "x",
            TextStyle::BodyMd,
            Rgb::new(0, 0, 0),
        )
        .with_alpha(0.5);
        assert_eq!(t.alpha, 0.5);
    }

    #[test]
    fn draw_emits_one_clipped_unwrapped_color_run_with_the_truncated_string() {
        use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
        use std::rc::Rc;

        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
        let content = "a-rather-long-terminal-name-that-cannot-fit";
        let rect = Rect::new(4.0, 6.0, 60.0, 20.0);
        let color = Rgb::new(1, 2, 3);
        let t = Text::new(rect, content, TextStyle::BodyMd, color)
            .with_alpha(0.75)
            .centered();
        let expected =
            middle_truncate(content, rect.width, |c| fonts.measure(TextStyle::BodyMd, c));
        assert_ne!(expected, content, "rect must be narrow enough to elide");

        let mut canvas = RecordingCanvas::new(1.0);
        t.draw(&mut canvas, &fonts);
        assert_eq!(
            canvas.cmds,
            vec![DrawCmd::Text {
                text: expected,
                font: fonts.text_font(TextStyle::BodyMd),
                bounds: Bounds::from(rect),
                color: color.with_alpha(0.75),
                h_align: HAlign::Center,
                v_align: VAlign::Top,
                wrap: false,
                clip: true,
                color_glyphs: true,
            }]
        );
    }
}
