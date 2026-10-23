//! The underline of the hovered terminal link (#3).

use noriba_terminal::Row;

use super::{GridPainter, selection_text};
use crate::{Bounds, Canvas, Color};

impl GridPainter {
    /// One thin strip along the bottom of each `(screen_row, start_col,
    /// end_col_inclusive)` span, in the colour the span's first glyph is
    /// drawn in (its foreground, swapped like the glyph when selected). Same
    /// thickness as the IME preedit underline. Spans outside the grid are
    /// clamped or skipped. `grid` is `(rows, cols, lines)`.
    pub(super) fn paint_link_underline(
        &self,
        canvas: &mut dyn Canvas,
        origin: (f32, f32),
        grid: (&[&Row], u16, u16),
        spans: &[(u16, u16, u16)],
        selection_spans: &[(u16, u16, u16)],
    ) {
        let (rows, cols, lines) = grid;
        let (cw, ch) = self.cell;
        let thickness = (ch * 0.08).clamp(1.0, 2.0);
        for &(row, from, to) in spans {
            if row >= lines || cols == 0 {
                continue;
            }
            let start = from.min(cols - 1);
            let end = to.min(cols - 1);
            if start > end {
                continue;
            }
            let mut color = rows
                .get(row as usize)
                .and_then(|r| r.cells.get(start as usize))
                .map_or(self.default_fg, |cell| self.color_for_fg(&cell.fg));
            if selection_spans
                .iter()
                .any(|&(r, s, e)| r == row && (s..=e).contains(&start))
            {
                color = self.selected_text_color(color);
            }
            let bottom = origin.1 + (row as f32 + 1.0) * ch;
            canvas.fill_rect(
                Bounds {
                    left: origin.0 + start as f32 * cw,
                    top: bottom - thickness,
                    right: origin.0 + (end as f32 + 1.0) * cw,
                    bottom,
                },
                color,
            );
        }
    }

    /// What a glyph of colour `fg` is drawn in inside a selection fill (the
    /// swap `paint` applies to selected cells).
    pub(super) fn selected_text_color(&self, fg: Color) -> Color {
        selection_text(fg, self.selection_bg, self.selection_fallback_fg)
    }
}

#[cfg(test)]
mod tests {
    use noriba_config::{FontConfig, ThemeConfig};
    use noriba_terminal::{Color as TermColor, Row};

    use super::*;
    use crate::grid::selection_fallback_text;
    use crate::{DrawCmd, FakeFontLoader, RecordingCanvas};

    /// FakeFontLoader size 10 -> cell (6.0, 12.5), thickness 1.0.
    fn painter() -> GridPainter {
        let font = FontConfig {
            family: "Fake Mono".into(),
            size: 10.0,
        };
        GridPainter::new(&FakeFontLoader::new(), &font, &ThemeConfig::default(), 1.0)
            .expect("GridPainter::new")
    }

    fn fills(c: &RecordingCanvas) -> Vec<(Bounds, Color)> {
        c.cmds
            .iter()
            .filter_map(|cmd| match cmd {
                DrawCmd::FillRect { bounds, color } => Some((*bounds, *color)),
                _ => None,
            })
            .collect()
    }

    fn blank_rows() -> (Row, Row) {
        (Row::blank(8), Row::blank(8))
    }

    #[test]
    fn link_underline_fills_one_rect_per_span_at_the_cell_bottom() {
        let mut p = painter();
        let (mut r0, r1) = blank_rows();
        r0.cells[2].fg = TermColor::Rgb(1, 2, 3);
        let mut plain = RecordingCanvas::new(1.0);
        p.paint(
            &mut plain,
            (4.0, 3.0),
            &[&r0, &r1],
            8,
            2,
            None,
            true,
            &[],
            None,
            &[],
        );
        let mut c = RecordingCanvas::new(1.0);
        p.paint(
            &mut c,
            (4.0, 3.0),
            &[&r0, &r1],
            8,
            2,
            None,
            true,
            &[],
            None,
            &[(0, 2, 5), (1, 0, 3)],
        );
        let extra = &fills(&c)[fills(&plain).len()..];
        assert_eq!(
            extra,
            [
                (
                    Bounds::new(
                        4.0 + 2.0 * 6.0,
                        3.0 + 12.5 - 1.0,
                        4.0 + 6.0 * 6.0,
                        3.0 + 12.5
                    ),
                    Color::from_rgb8(1, 2, 3),
                ),
                (
                    Bounds::new(4.0, 3.0 + 25.0 - 1.0, 4.0 + 4.0 * 6.0, 3.0 + 25.0),
                    Color::from_rgb8(
                        ThemeConfig::default().default_fg.0,
                        ThemeConfig::default().default_fg.1,
                        ThemeConfig::default().default_fg.2,
                    ),
                ),
            ]
        );
    }

    #[test]
    fn no_link_underline_draws_nothing_extra() {
        let mut p = painter();
        let (r0, r1) = blank_rows();
        let mut a = RecordingCanvas::new(1.0);
        p.paint(
            &mut a,
            (0.0, 0.0),
            &[&r0, &r1],
            8,
            2,
            None,
            true,
            &[],
            None,
            &[],
        );
        let mut b = RecordingCanvas::new(1.0);
        p.paint(
            &mut b,
            (0.0, 0.0),
            &[&r0, &r1],
            8,
            2,
            None,
            true,
            &[],
            None,
            &[(5, 0, 3), (1, 4, 2)],
        );
        // Out-of-grid and inverted spans are skipped.
        assert_eq!(fills(&a), fills(&b));
    }

    #[test]
    fn a_selected_link_is_underlined_in_the_swapped_glyph_colour() {
        let mut p = painter();
        let (mut r0, r1) = blank_rows();
        r0.cells[1].fg = TermColor::Rgb(1, 2, 3);
        let theme = ThemeConfig::default();
        let swapped = selection_text(
            Color::from_rgb8(1, 2, 3),
            Color::from_rgb8(
                theme.selection_bg.0,
                theme.selection_bg.1,
                theme.selection_bg.2,
            ),
            selection_fallback_text(&theme),
        );
        let mut c = RecordingCanvas::new(1.0);
        p.paint(
            &mut c,
            (0.0, 0.0),
            &[&r0, &r1],
            8,
            2,
            None,
            true,
            &[(0, 0, 3)],
            None,
            &[(0, 1, 4)],
        );
        let (strip, color) = *fills(&c).last().expect("underline");
        assert_eq!(strip.top, 12.5 - 1.0);
        assert_eq!(color, swapped);
    }
}
