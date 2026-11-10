//! Row and Cursor value types used by [`Terminal`](crate::Terminal)'s
//! buffer + viewport model.
//!
//! The `Grid` struct that used to live here was removed when Terminal was
//! rewritten to hold a single unified buffer (see `terminal.rs`), because
//! the shape it represented — a fixed-size rectangle of cells with a
//! cursor — turned out to be the wrong abstraction for a terminal that
//! wants Windows-Terminal-style resize semantics (buffer unchanging,
//! viewport sliding over it). Only the value types survived.

use crate::cell::{Cell, Color};
use crate::terminal::{char_cell_width, cluster_cell_width};

/// Shell-visible cursor position. The row axis is *live-viewport
/// relative*, i.e. `row = 0` is the top row of what the shell believes to
/// be "the screen" right now, regardless of where the user has scrolled
/// their view. Terminal converts between this and the absolute buffer
/// coordinates it stores internally.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cursor {
    pub col: u16,
    pub row: u16,
}

/// A single row of the terminal, carrying not just its cells but a
/// `wrapped` flag that says whether this row is a *continuation* of the
/// previous one — i.e. the last character of that previous row spilled off
/// the right edge and the line kept going here.
///
/// The distinction between LF-created rows (`wrapped = false`) and
/// wrap-created rows (`wrapped = true`) is what lets `Terminal::resize`
/// reflow logical lines on window resize instead of chopping content off.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub cells: Vec<Cell>,
    pub wrapped: bool,
    /// Line-fill colour carried only by reflow: set on the last row of a
    /// reflowed logical line so the fill survives an exact-fit width where no
    /// trailing fill cells remain. `Color::Default` everywhere else.
    pub fill_bg: Color,
}

impl Row {
    /// Create a fresh row full of default cells, not marked as a
    /// continuation. Used for every "brand new line" case — a fresh grid,
    /// an LF-created line, the blank replacement when a row scrolls off.
    pub fn blank(cols: u16) -> Self {
        Self {
            cells: std::iter::repeat_with(Cell::default)
                .take(cols as usize)
                .collect(),
            wrapped: false,
            fill_bg: Color::Default,
        }
    }

    /// Drop the reflow-only line-fill hint. Called wherever a row's cells
    /// are mutated in place, so a stale hint can never paint a phantom band.
    pub fn clear_fill_hint(&mut self) {
        self.fill_bg = Color::Default;
    }

    /// Length in cells. Matches `cells.len()` cast to `u16` for parity with
    /// the rest of the terminal's coordinate types.
    pub fn len(&self) -> u16 {
        self.cells.len() as u16
    }

    /// True when the row holds no cells at all. Provided so clippy's
    /// `len_without_is_empty` doesn't fire, and so callers reading a
    /// possibly-empty row can be explicit.
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Calculate the cursor display range `(start_col, span)` for column `col`.
    ///
    /// - Normal 1-cell character / space: `(col, 1)`
    /// - Leader cell of a 2-cell character: `(col, span)` (normally 2)
    /// - Continuation cell of a preceding 2-cell character: `(col - 1, span)`
    /// - Out of bounds: `(col, 1)`
    pub fn cursor_span_at(&self, col: u16) -> (u16, u16) {
        let cols = self.cells.len() as u16;
        if col >= cols {
            return (col, 1);
        }
        let cell = &self.cells[col as usize];

        // 1. If this cell is a continuation blank following a 2-cell wide leader,
        //    snap to the leader cell so the cursor covers the whole glyph.
        if col > 0 && cell.ch == ' ' && cell.text.is_none() {
            let prev = &self.cells[(col - 1) as usize];
            let prev_span = prev
                .text
                .as_deref()
                .map(cluster_cell_width)
                .unwrap_or_else(|| char_cell_width(prev.ch));
            if prev_span == 2 {
                return (col - 1, 2);
            }
        }

        // 2. Compute width of current cell.
        let span = cell
            .text
            .as_deref()
            .map(cluster_cell_width)
            .unwrap_or_else(|| char_cell_width(cell.ch));

        let span = span.max(1);
        // Guard against overflowing the right edge of the grid.
        let span = span.min(cols.saturating_sub(col));
        (col, span)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cell::Cell;

    #[test]
    fn row_blank_fills_default_cells_and_is_not_wrapped() {
        let r = Row::blank(4);
        assert_eq!(r.cells.len(), 4);
        for c in &r.cells {
            assert_eq!(*c, Cell::default());
        }
        assert!(!r.wrapped);
    }

    #[test]
    fn row_len_matches_cells_length_as_u16() {
        let r = Row::blank(7);
        assert_eq!(r.len(), 7);
        assert!(!r.is_empty());
    }

    #[test]
    fn cursor_default_is_origin() {
        let c = Cursor::default();
        assert_eq!(c, Cursor { col: 0, row: 0 });
    }
}
