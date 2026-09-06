use crate::cell::Cell;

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
            cells: vec![Cell::default(); cols as usize],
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

#[derive(Debug, Clone)]
pub struct Grid {
    rows: Vec<Row>,
    cursor: Cursor,
    cols: u16,
    lines: u16,
}

impl Grid {
    pub fn new(cols: u16, lines: u16) -> Self {
        let rows = (0..lines).map(|_| Row::blank(cols)).collect();
        Self {
            rows,
            cursor: Cursor::default(),
            cols,
            lines,
        }
    }

    pub fn dims(&self) -> (u16, u16) {
        (self.cols, self.lines)
    }

    pub fn cell(&self, col: u16, row: u16) -> Cell {
        assert!(col < self.cols, "column out of bounds");
        assert!(row < self.lines, "row out of bounds");
        self.rows[row as usize].cells[col as usize]
    }

    pub fn set_cell(&mut self, col: u16, row: u16, cell: Cell) {
        assert!(col < self.cols, "column out of bounds");
        assert!(row < self.lines, "row out of bounds");
        self.rows[row as usize].cells[col as usize] = cell;
    }

    pub fn cursor(&self) -> Cursor {
        self.cursor
    }

    pub fn set_cursor(&mut self, cur: Cursor) {
        self.cursor = cur;
    }

    /// Borrow the entire row (including its `wrapped` flag), for callers
    /// that need to reason about line continuity — the reflow algorithm in
    /// `Terminal::resize` is the primary consumer.
    pub fn row(&self, row: u16) -> &Row {
        assert!(row < self.lines, "row out of bounds");
        &self.rows[row as usize]
    }

    /// Mutable escape hatch used by `Terminal::line_feed` when it needs to
    /// rotate rows in place (for scroll-up). Marked `pub(crate)` so external
    /// callers keep going through `cell` / `set_cell` / `row`.
    pub(crate) fn rows_mut(&mut self) -> &mut Vec<Row> {
        &mut self.rows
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
    fn grid_new_fills_with_default_cells() {
        let g = Grid::new(80, 24);
        assert_eq!(g.dims(), (80, 24));
        assert_eq!(g.cell(0, 0), Cell::default());
        assert_eq!(g.cell(79, 23), Cell::default());
    }

    #[test]
    fn grid_new_creates_all_rows_with_wrapped_false() {
        let g = Grid::new(10, 5);
        for r in 0..5 {
            assert!(!g.row(r).wrapped, "row {} should not be wrapped", r);
        }
    }

    #[test]
    fn set_cell_updates_specific_position() {
        let mut g = Grid::new(10, 5);
        g.set_cell(3, 2, Cell::new('X'));
        assert_eq!(g.cell(3, 2).ch, 'X');
        assert_eq!(g.cell(0, 0).ch, ' ');
    }

    #[test]
    fn cursor_defaults_to_origin() {
        let g = Grid::new(10, 5);
        assert_eq!(g.cursor(), Cursor { col: 0, row: 0 });
    }

    #[test]
    fn set_cursor_stores_position() {
        let mut g = Grid::new(10, 5);
        g.set_cursor(Cursor { col: 4, row: 2 });
        assert_eq!(g.cursor(), Cursor { col: 4, row: 2 });
    }

    #[test]
    fn row_accessor_returns_the_underlying_row() {
        let mut g = Grid::new(5, 3);
        g.set_cell(0, 1, Cell::new('Z'));
        let r = g.row(1);
        assert_eq!(r.cells[0].ch, 'Z');
        assert!(!r.wrapped);
    }

    #[test]
    #[should_panic]
    fn cell_out_of_bounds_panics() {
        let g = Grid::new(10, 5);
        let _ = g.cell(10, 0);
    }
}
