//! Widget #9 — a real terminal grid, drawn small.
//!
//! This is the only widget that reaches into `noriba-render`. Everything
//! else in the gallery composes P1 primitives; this one nests an actual
//! `GridPainter` inside the gallery's frame, which is exactly what
//! P2.5's frame-ownership split made possible and what `TerminalBackdrop`
//! was standing in for until now.
//!
//! It is also the only place in the gallery that calls `SetTransform`.
//! P2's rule was "no SetTransform anywhere", and this breaks it on
//! purpose: how glyphs degrade under a scale transform IS the question
//! ("is a 0.45x preview readable"), so avoiding the transform would
//! remove the thing being measured. P3's preview cards shrink the same
//! way, so what is judged here is what ships.

use crate::primitives::Rect;
use noriba_render::{Affine, Bounds, Canvas, ClipShape, GridPainter};
use noriba_terminal::{CursorStyle, Row};

#[derive(Debug, Clone, Copy)]
pub struct ScaledTerminalRenderer {
    pub rect: Rect,
    /// 0.4 .. 0.6 in practice. Applied as a D2D scale transform.
    pub scale: f32,
    /// Spans `(screen_row, start_col, end_col_inclusive)` drawn as the
    /// hovered-link underline; empty for every preview card.
    pub link_underline: &'static [(u16, u16, u16)],
}

impl ScaledTerminalRenderer {
    pub fn new(rect: Rect, scale: f32) -> Self {
        Self {
            rect,
            scale,
            link_underline: &[],
        }
    }

    /// The same renderer with a hovered-link underline (showcase only).
    pub fn with_link_underline(mut self, spans: &'static [(u16, u16, u16)]) -> Self {
        self.link_underline = spans;
        self
    }

    /// How many (cols, rows) of a `cell_w` x `cell_h` DIP grid fit in
    /// `rect` once scaled by `scale`. Pure arithmetic so it is testable
    /// on any target.
    ///
    /// An estimate offered to callers sizing a rect — **not** something
    /// `draw` consults. The draw path always paints every row it is
    /// handed and lets the clip trim the overflow, because a preview is
    /// judged on what it shows, not on a count agreeing with it.
    pub fn visible_cells(rect: Rect, scale: f32, cell_w: f32, cell_h: f32) -> (u16, u16) {
        let s = scale.max(0.01);
        let cols = (rect.width / (cell_w.max(0.01) * s)).floor().max(0.0);
        let rows = (rect.height / (cell_h.max(0.01) * s)).floor().max(0.0);
        (
            cols.min(u16::MAX as f32) as u16,
            rows.min(u16::MAX as f32) as u16,
        )
    }
}

impl ScaledTerminalRenderer {
    /// Paint `rows` through the real `GridPainter`, shrunk by
    /// `self.scale` and placed at `self.rect`'s top-left. Preview cards
    /// never draw a cursor.
    pub fn draw(
        &self,
        canvas: &mut dyn Canvas,
        painter: &mut GridPainter,
        rows: &[&Row],
        cols: u16,
        lines: u16,
    ) {
        self.draw_with_cursor(canvas, painter, rows, cols, lines, None, false);
    }

    /// `draw` with an optional cursor (col, row, style); `focused == false`
    /// makes a block cursor hollow (the read-only mark of a remote screen).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_with_cursor(
        &self,
        canvas: &mut dyn Canvas,
        painter: &mut GridPainter,
        rows: &[&Row],
        cols: u16,
        lines: u16,
        cursor: Option<(u16, u16, CursorStyle)>,
        focused: bool,
    ) {
        // Clip first so an oversized grid cannot bleed into the
        // neighbouring showcase section. The clip rect is evaluated
        // against the transform in force at push time, which is why
        // the push comes before `set_transform`: it is a page-space
        // rectangle, not a grid-space one.
        canvas.push_clip(ClipShape::Rect {
            bounds: Bounds::from(self.rect),
            antialiased: true,
        });
        // Scale by `self.scale`, then translate (unscaled) to the
        // rect's corner.
        canvas.set_transform(Affine::scale_translate(
            self.scale,
            self.rect.x,
            self.rect.y,
        ));
        // Origin stays at (0, 0): the matrix already does the
        // placement. Passing `self.rect`'s corner here as well would
        // put the offset inside the scaled space and land every card
        // in the wrong place.
        painter.paint(
            canvas,
            (0.0, 0.0),
            rows,
            cols,
            lines,
            cursor,
            focused,
            &[],
            None,
            self.link_underline,
        );
        // Resets to this exact matrix (not a saved one), as before.
        canvas.set_transform(Affine::scale_translate(1.0, 0.0, 0.0));
        canvas.pop_clip();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_smaller_scale_fits_more_cells_in_the_same_rect() {
        let rect = Rect::new(0.0, 0.0, 200.0, 100.0);
        let coarse = ScaledTerminalRenderer::visible_cells(rect, 1.0, 10.0, 20.0);
        let fine = ScaledTerminalRenderer::visible_cells(rect, 0.45, 10.0, 20.0);
        assert!(fine.0 > coarse.0 && fine.1 > coarse.1);
    }

    #[test]
    fn a_degenerate_rect_shows_nothing() {
        let rect = Rect::new(0.0, 0.0, 0.0, 0.0);
        assert_eq!(
            ScaledTerminalRenderer::visible_cells(rect, 0.45, 10.0, 20.0),
            (0, 0)
        );
    }
}
