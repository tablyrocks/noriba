use crate::cell::Cell;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cursor {
    pub col: u16,
    pub row: u16,
}

#[derive(Debug, Clone)]
pub struct Grid {
    rows: Vec<Vec<Cell>>,
    cursor: Cursor,
    cols: u16,
    lines: u16,
}

impl Grid {
    pub fn new(cols: u16, lines: u16) -> Self {
        let rows = (0..lines)
            .map(|_| vec![Cell::default(); cols as usize])
            .collect();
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
        self.rows[row as usize][col as usize]
    }

    pub fn set_cell(&mut self, col: u16, row: u16, cell: Cell) {
        assert!(col < self.cols, "column out of bounds");
        assert!(row < self.lines, "row out of bounds");
        self.rows[row as usize][col as usize] = cell;
    }

    pub fn cursor(&self) -> Cursor {
        self.cursor
    }

    pub fn set_cursor(&mut self, cur: Cursor) {
        self.cursor = cur;
    }

    #[allow(dead_code)] // used by scrollback integration in Task 9
    pub(crate) fn rows_mut(&mut self) -> &mut Vec<Vec<Cell>> {
        &mut self.rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cell::Cell;

    #[test]
    fn grid_new_fills_with_default_cells() {
        let g = Grid::new(80, 24);
        assert_eq!(g.dims(), (80, 24));
        assert_eq!(g.cell(0, 0), Cell::default());
        assert_eq!(g.cell(79, 23), Cell::default());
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
    #[should_panic]
    fn cell_out_of_bounds_panics() {
        let g = Grid::new(10, 5);
        let _ = g.cell(10, 0);
    }
}
