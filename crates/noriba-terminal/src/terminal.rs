use crate::{Attributes, Cell, Color, Grid, Parser, ParserEvent};

pub struct Terminal {
    grid: Grid,
    current_attrs: Attributes,
    current_fg: Color,
    current_bg: Color,
    parser: Parser,
}

impl Terminal {
    pub fn new(cols: u16, lines: u16) -> Self {
        Self {
            grid: Grid::new(cols, lines),
            current_attrs: Attributes::default(),
            current_fg: Color::Default,
            current_bg: Color::Default,
            parser: Parser::new(),
        }
    }

    pub fn grid(&self) -> &Grid {
        &self.grid
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes {
            if let Some(ev) = self.parser.advance(b) {
                self.handle_event(ev);
            }
        }
    }

    fn handle_event(&mut self, ev: ParserEvent) {
        match ev {
            ParserEvent::Print(b) => self.print(b as char),
            ParserEvent::Execute(b) => match b {
                0x08 => self.backspace(),
                0x09 => self.tab(),
                0x0a => self.line_feed(),
                0x0d => self.carriage_return(),
                0x07 => {}
                _ => {}
            },
            ParserEvent::Csi { .. } => {
                // Handled in Task 6+.
            }
        }
    }

    fn backspace(&mut self) {
        let mut cur = self.grid.cursor();
        if cur.col > 0 {
            cur.col -= 1;
        }
        self.grid.set_cursor(cur);
    }

    fn tab(&mut self) {
        let (cols, _) = self.grid.dims();
        let mut cur = self.grid.cursor();
        let next = (cur.col / 8 + 1) * 8;
        cur.col = next.min(cols - 1);
        self.grid.set_cursor(cur);
    }

    fn line_feed(&mut self) {
        let (_, lines) = self.grid.dims();
        let mut cur = self.grid.cursor();
        cur.row = (cur.row + 1).min(lines - 1);
        self.grid.set_cursor(cur);
    }

    fn carriage_return(&mut self) {
        let mut cur = self.grid.cursor();
        cur.col = 0;
        self.grid.set_cursor(cur);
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

    #[test]
    fn cr_returns_cursor_to_column_zero() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"abc\r");
        assert_eq!(t.grid().cursor(), Cursor { col: 0, row: 0 });
    }

    #[test]
    fn lf_moves_cursor_down_one_row_keeping_column() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"abc\n");
        assert_eq!(t.grid().cursor(), Cursor { col: 3, row: 1 });
    }

    #[test]
    fn crlf_moves_to_start_of_next_row() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"abc\r\n");
        assert_eq!(t.grid().cursor(), Cursor { col: 0, row: 1 });
    }

    #[test]
    fn backspace_moves_cursor_left_but_stops_at_column_zero() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"ab\x08");
        assert_eq!(t.grid().cursor(), Cursor { col: 1, row: 0 });
        t.feed(b"\x08\x08\x08");
        assert_eq!(t.grid().cursor(), Cursor { col: 0, row: 0 });
    }

    #[test]
    fn horizontal_tab_advances_to_next_multiple_of_eight() {
        let mut t = Terminal::new(40, 3);
        t.feed(b"\t");
        assert_eq!(t.grid().cursor(), Cursor { col: 8, row: 0 });
        t.feed(b"X\t");
        assert_eq!(t.grid().cursor(), Cursor { col: 16, row: 0 });
    }

    #[test]
    fn bell_is_consumed_without_moving_cursor_or_writing() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"\x07");
        assert_eq!(t.grid().cursor(), Cursor { col: 0, row: 0 });
        assert_eq!(t.grid().cell(0, 0).ch, ' ');
    }
}
