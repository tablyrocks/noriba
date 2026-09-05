use crate::{Attributes, Cell, Color, Grid};

pub struct Terminal {
    grid: Grid,
    current_attrs: Attributes,
    current_fg: Color,
    current_bg: Color,
}

impl Terminal {
    pub fn new(cols: u16, lines: u16) -> Self {
        Self {
            grid: Grid::new(cols, lines),
            current_attrs: Attributes::default(),
            current_fg: Color::Default,
            current_bg: Color::Default,
        }
    }

    pub fn grid(&self) -> &Grid {
        &self.grid
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes {
            if (0x20..=0x7e).contains(&b) {
                self.print(b as char);
            }
            // Task 4 will handle control chars; other bytes ignored here.
        }
    }

    fn print(&mut self, ch: char) {
        let (cols, lines) = self.grid.dims();
        let mut cur = self.grid.cursor();
        if cur.col >= cols {
            cur.col = 0;
            cur.row = (cur.row + 1).min(lines - 1);
        }
        self.grid.set_cell(
            cur.col,
            cur.row,
            Cell {
                ch,
                fg: self.current_fg,
                bg: self.current_bg,
                attrs: self.current_attrs,
            },
        );
        cur.col += 1;
        self.grid.set_cursor(cur);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cursor;

    #[test]
    fn feed_printable_ascii_writes_cells_left_to_right() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"hi");
        assert_eq!(t.grid().cell(0, 0).ch, 'h');
        assert_eq!(t.grid().cell(1, 0).ch, 'i');
        assert_eq!(t.grid().cell(2, 0).ch, ' ');
        assert_eq!(t.grid().cursor(), Cursor { col: 2, row: 0 });
    }

    #[test]
    fn feed_wraps_to_next_row_when_reaching_right_edge() {
        let mut t = Terminal::new(3, 3);
        t.feed(b"abcd");
        assert_eq!(t.grid().cell(0, 0).ch, 'a');
        assert_eq!(t.grid().cell(2, 0).ch, 'c');
        assert_eq!(t.grid().cell(0, 1).ch, 'd');
        assert_eq!(t.grid().cursor(), Cursor { col: 1, row: 1 });
    }

    #[test]
    fn feed_skips_non_printable_below_0x20_and_above_0x7e_in_this_task() {
        // This task treats \x00..\x1f and \x7f as no-op.
        // Control chars are handled in Task 4.
        let mut t = Terminal::new(5, 2);
        t.feed(b"\x00A\x01B");
        assert_eq!(t.grid().cell(0, 0).ch, 'A');
        assert_eq!(t.grid().cell(1, 0).ch, 'B');
    }
}
