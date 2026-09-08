//! Row and Cursor value types used by [`Terminal`](crate::Terminal)'s
//! buffer + viewport model.
//!
//! The `Grid` struct that used to live here was removed when Terminal was
//! rewritten to hold a single unified buffer (see `terminal.rs`), because
//! the shape it represented — a fixed-size rectangle of cells with a
//! cursor — turned out to be the wrong abstraction for a terminal that
//! wants Windows-Terminal-style resize semantics (buffer unchanging,
//! viewport sliding over it). Only the value types survived.

use crate::cell::Cell;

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
#[derive(Debug, Clone)]
pub struct Row {
    pub cells: Vec<Cell>,
    pub wrapped: bool,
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
        }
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
