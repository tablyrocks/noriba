//! Canvas tooltip for the project rail tiles and the icon buttons (#238).
//!
//! The box is filled with `palette.terminal_header` and its text drawn in
//! `palette.terminal_fg`: that pair is contrast-checked in every theme
//! (`tokens/themes/mod.rs`), and every theme defines it as a dark header
//! with light text, so the tooltip needs no tooltip-specific colours.
//!
//! Wrapping is done here by `wrap_graphemes` and each line is drawn as its
//! own single-line `Text`. `TextRun { wrap: true }` is not used: it cannot
//! cap the text at `MAX_LINES` with a trailing `…`, and it does not report
//! how many lines it produced, so the box could not be sized to fit.
//!
//! Everything but `draw` is pure geometry and needs no OS or font backend.

use crate::primitives::{ElevationShadow, Rect, RoundedRect, StrokeSpec, Text, TruncateMode};
use crate::text_layout::{TextMeasure, wrap_graphemes};
use crate::tokens::{Palette, Radius, TextStyle};
use crate::ui_fonts::UiFonts;
use noriba_render::Canvas;

/// Which side of its anchor the tooltip opens on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TooltipSide {
    Right,
    Below,
}

/// A laid-out and placed tooltip: its box and the wrapped lines inside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Tooltip {
    pub rect: Rect,
    pub lines: Vec<String>,
}

impl Tooltip {
    pub const MAX_WIDTH_PX: f32 = 320.0;
    pub const MAX_LINES: usize = 3;
    pub const GAP_PX: f32 = 6.0;
    pub const EDGE_PX: f32 = 4.0;
    pub const PAD_X_PX: f32 = 8.0;
    pub const PAD_Y_PX: f32 = 4.0;
    pub const STYLE: TextStyle = TextStyle::BodySm;

    /// Lines and box size for `text`; `None` for an empty text.
    pub fn layout(text: &str, m: &dyn TextMeasure) -> Option<(Vec<String>, f32, f32)> {
        let budget = Self::MAX_WIDTH_PX - 2.0 * Self::PAD_X_PX;
        let lines = wrap_graphemes(text, budget, Self::MAX_LINES, |s| m.measure(Self::STYLE, s));
        if lines.is_empty() {
            return None;
        }
        let widest = lines
            .iter()
            .map(|l| m.measure(Self::STYLE, l))
            .fold(0.0_f32, f32::max);
        let w = widest + 2.0 * Self::PAD_X_PX;
        let h = lines.len() as f32 * Self::STYLE.line_height_px() + 2.0 * Self::PAD_Y_PX;
        Some((lines, w, h))
    }

    /// Place a `w` x `h` box next to `anchor` inside `window`, off every
    /// rect in `avoid`; `None` when it cannot be kept off them.
    pub fn place(
        anchor: Rect,
        w: f32,
        h: f32,
        side: TooltipSide,
        window: Rect,
        avoid: &[Rect],
    ) -> Option<Rect> {
        let (mut x, y) = match side {
            TooltipSide::Right => (
                anchor.right() + Self::GAP_PX,
                anchor.y + anchor.height / 2.0 - h / 2.0,
            ),
            TooltipSide::Below => (
                anchor.x + anchor.width / 2.0 - w / 2.0,
                anchor.bottom() + Self::GAP_PX,
            ),
        };
        // `f32::clamp` panics when min > max (a window narrower than the
        // box), so pin to the lower bound instead.
        let fit = |v: f32, lo: f32, hi: f32| v.min(hi).max(lo);
        let x_lo = window.x + Self::EDGE_PX;
        let x_hi = window.right() - Self::EDGE_PX - w;
        let y = fit(
            y,
            window.y + Self::EDGE_PX,
            window.bottom() - Self::EDGE_PX - h,
        );
        x = fit(x, x_lo, x_hi);
        let overlaps =
            |x: f32, a: &Rect| x < a.right() && x + w > a.x && y < a.bottom() && y + h > a.y;
        for a in avoid {
            if overlaps(x, a) {
                x = fit(a.x - Self::EDGE_PX - w, x_lo, x_hi);
            }
        }
        if avoid.iter().any(|a| overlaps(x, a)) {
            return None;
        }
        Some(Rect::new(x, y, w, h))
    }

    /// `layout` then `place`.
    pub fn build(
        text: &str,
        anchor: Rect,
        side: TooltipSide,
        window: Rect,
        avoid: &[Rect],
        m: &dyn TextMeasure,
    ) -> Option<Tooltip> {
        let (lines, w, h) = Self::layout(text, m)?;
        let rect = Self::place(anchor, w, h, side, window, avoid)?;
        Some(Tooltip { rect, lines })
    }

    /// Draw the shadow, the box, its border and the lines. `shadow` is the
    /// shared `Elevation::Level1` shadow (baked once at `Radius::Default`
    /// for the whole UI, `PhaseShadows.level1` in noriba-gui); its stretched
    /// blit is soft enough at 5 and 4 percent alpha that the corner radius
    /// differing from the box's `Radius::Xs` is not visible (#238).
    pub fn draw(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        shadow: &ElevationShadow,
    ) {
        shadow.draw(canvas, self.rect);
        RoundedRect {
            rect: self.rect,
            radius: Radius::Xs,
            fill: Some((palette.terminal_header, 1.0)),
            stroke: Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
        }
        .draw(canvas);
        let lh = Self::STYLE.line_height_px();
        let inner_w = self.rect.width - 2.0 * Self::PAD_X_PX;
        for (i, line) in self.lines.iter().enumerate() {
            let row = Rect::new(
                self.rect.x + Self::PAD_X_PX,
                self.rect.y + Self::PAD_Y_PX + i as f32 * lh,
                inner_w,
                lh,
            );
            // Lines are already fitted by `wrap_graphemes`; eliding again
            // here could cut the line again or add a second `…` marker.
            Text::new(row, line.as_str(), Self::STYLE, palette.terminal_fg)
                .with_truncate(TruncateMode::None)
                .draw(canvas, fonts);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_layout::FixedAdvance;

    fn window() -> Rect {
        Rect::new(0.0, 0.0, 800.0, 600.0)
    }

    // `lines` lines of BodySm plus the vertical padding.
    fn box_h(lines: usize) -> f32 {
        lines as f32 * Tooltip::STYLE.line_height_px() + 2.0 * Tooltip::PAD_Y_PX
    }

    #[test]
    fn layout_of_a_short_name_is_one_line_sized_to_the_text() {
        let m = FixedAdvance::new(10.0);
        let (lines, w, h) = Tooltip::layout("PM検討", &m).expect("layout");
        assert_eq!(lines, vec!["PM検討".to_string()]);
        assert_eq!(w, 4.0 * 10.0 + 16.0);
        assert_eq!(h, box_h(1));
    }

    #[test]
    fn layout_wraps_a_long_name_into_three_lines_with_the_marker() {
        let m = FixedAdvance::new(10.0);
        let text = "あ".repeat(100);
        let (lines, w, h) = Tooltip::layout(&text, &m).expect("layout");
        assert_eq!(lines.len(), 3);
        // Budget 304 / 10 per grapheme = 30 graphemes per line.
        assert_eq!(lines[0], "あ".repeat(30));
        assert!(lines[2].ends_with('…'));
        assert_eq!(w, 316.0);
        assert!(w <= Tooltip::MAX_WIDTH_PX);
        assert_eq!(h, box_h(3));
    }

    #[test]
    fn layout_of_an_empty_text_is_none() {
        let m = FixedAdvance::new(10.0);
        assert!(Tooltip::layout("", &m).is_none());
    }

    #[test]
    fn place_right_centres_on_the_anchor() {
        let anchor = Rect::new(0.0, 100.0, 40.0, 40.0);
        let r = Tooltip::place(anchor, 56.0, 26.0, TooltipSide::Right, window(), &[]).unwrap();
        assert_eq!(r, Rect::new(46.0, 107.0, 56.0, 26.0));
    }

    #[test]
    fn place_below_centres_on_the_anchor() {
        let anchor = Rect::new(100.0, 50.0, 40.0, 40.0);
        let r = Tooltip::place(anchor, 56.0, 26.0, TooltipSide::Below, window(), &[]).unwrap();
        assert_eq!(r, Rect::new(92.0, 96.0, 56.0, 26.0));
    }

    #[test]
    fn place_clamps_into_the_window_edges() {
        let right = Rect::new(760.0, 580.0, 40.0, 20.0);
        let r = Tooltip::place(right, 56.0, 26.0, TooltipSide::Right, window(), &[]).unwrap();
        assert_eq!(r, Rect::new(740.0, 570.0, 56.0, 26.0));

        let below = Rect::new(760.0, 570.0, 40.0, 30.0);
        let r = Tooltip::place(below, 56.0, 26.0, TooltipSide::Below, window(), &[]).unwrap();
        assert_eq!(r, Rect::new(740.0, 570.0, 56.0, 26.0));
    }

    #[test]
    fn place_moves_left_off_an_avoided_rect() {
        let anchor = Rect::new(0.0, 100.0, 40.0, 40.0);
        let avoid = [Rect::new(80.0, 0.0, 200.0, 600.0)];
        let r = Tooltip::place(anchor, 56.0, 26.0, TooltipSide::Right, window(), &avoid).unwrap();
        // right edge = avoid.x - EDGE_PX = 76.
        assert_eq!(r, Rect::new(20.0, 107.0, 56.0, 26.0));
    }

    #[test]
    fn draw_paints_shadow_box_border_then_each_line_in_header_colours() {
        use crate::tokens::Elevation;
        use noriba_render::{
            Bounds, DrawCmd, FakeFontLoader, Paint, RecordingCanvas, RenderError, ShadowFactory,
            ShadowId, ShadowSpec,
        };
        use std::rc::Rc;

        struct Factory;
        impl ShadowFactory for Factory {
            fn create_shadow(&mut self, _spec: &ShadowSpec) -> Result<ShadowId, RenderError> {
                Ok(ShadowId(7))
            }
        }

        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        let shadow =
            ElevationShadow::new_baked(&mut Factory, Elevation::Level1, 4.0, &palette).unwrap();
        let tip = Tooltip {
            rect: Rect::new(46.0, 107.0, 56.0, box_h(1)),
            lines: vec!["PM検討".to_string()],
        };
        let mut canvas = RecordingCanvas::new(1.0);
        tip.draw(&mut canvas, &fonts, &palette, &shadow);

        assert_eq!(
            canvas.cmds[0],
            DrawCmd::DrawShadow {
                shadow: ShadowId(7),
                bounds: Bounds::from(tip.rect),
            }
        );
        assert_eq!(
            canvas.cmds[1],
            DrawCmd::FillRoundedRect {
                bounds: Bounds::from(tip.rect),
                radius: 4.0,
                paint: Paint::Solid(palette.terminal_header.with_alpha(1.0)),
            }
        );
        assert_eq!(
            canvas.cmds[2],
            DrawCmd::StrokeRoundedRect {
                bounds: Bounds::from(tip.rect),
                radius: 4.0,
                color: palette.outline_variant.with_alpha(1.0),
                width: 1.0,
            }
        );
        let DrawCmd::Text {
            text,
            bounds,
            color,
            wrap,
            ..
        } = &canvas.cmds[3]
        else {
            panic!("expected a text command, got {:?}", canvas.cmds[3]);
        };
        assert_eq!(text, "PM検討");
        assert_eq!(*color, palette.terminal_fg.with_alpha(1.0));
        assert!(!*wrap);
        assert_eq!(
            *bounds,
            Bounds::from(Rect::new(
                54.0,
                111.0,
                40.0,
                Tooltip::STYLE.line_height_px()
            ))
        );
        assert_eq!(canvas.cmds.len(), 4);
    }

    #[test]
    fn place_pins_to_the_top_left_edge_when_the_window_is_smaller_than_the_box() {
        let small = Rect::new(0.0, 0.0, 100.0, 20.0);
        let anchor = Rect::new(10.0, 0.0, 40.0, 20.0);
        let r = Tooltip::place(anchor, 316.0, 26.0, TooltipSide::Right, small, &[]).unwrap();
        assert_eq!(
            r,
            Rect::new(Tooltip::EDGE_PX, Tooltip::EDGE_PX, 316.0, 26.0)
        );
    }

    #[test]
    fn place_gives_up_when_the_avoided_rect_cannot_be_cleared() {
        let anchor = Rect::new(0.0, 100.0, 40.0, 40.0);
        let avoid = [window()];
        assert!(Tooltip::place(anchor, 56.0, 26.0, TooltipSide::Right, window(), &avoid).is_none());
    }
}
