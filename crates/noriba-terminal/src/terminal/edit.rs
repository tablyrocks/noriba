//! Line and character insert / delete: IL / DL (rows inside the scroll
//! region) and ICH / DCH (cells inside the cursor row).

use super::Terminal;
use crate::grid::Row;

impl Terminal {
    /// Cursor's absolute row when it sits inside the scroll region.
    fn cursor_row_in_region(&self) -> Option<usize> {
        let (top, bottom) = self.region_abs();
        let row = self.active_screen().cursor_row;
        (top..=bottom).contains(&row).then_some(row)
    }

    /// IL: insert `n` blank lines at the cursor row, pushing the rows below
    /// it down inside the scroll region (rows pushed past the bottom margin
    /// are lost). A no-op when the cursor is outside the region. Moves the
    /// cursor to column 0 (xterm). Never touches scrollback.
    pub(in crate::terminal) fn insert_lines(&mut self, n: usize) {
        let Some(row) = self.cursor_row_in_region() else {
            return;
        };
        let (_, bottom) = self.region_abs();
        let n = n.min(bottom - row + 1);
        let cols = self.cols;
        {
            let screen = self.active_screen_mut();
            screen.pending_wrap = false;
            screen.cursor_col = 0;
            for _ in 0..n {
                screen.buffer.remove(bottom);
                screen.buffer.insert(row, Row::blank(cols));
            }
            if row + n <= bottom {
                screen.buffer[row + n].wrapped = false;
            }
        }
        self.last_leader = None;
        self.rotate_selection(row..=bottom, n as isize);
    }

    /// DL: delete `n` lines starting at the cursor row, pulling the rows
    /// below it up and filling the bottom margin with blank lines. A no-op
    /// when the cursor is outside the region. Moves the cursor to column 0.
    pub(in crate::terminal) fn delete_lines(&mut self, n: usize) {
        let Some(row) = self.cursor_row_in_region() else {
            return;
        };
        let (_, bottom) = self.region_abs();
        let n = n.min(bottom - row + 1);
        let cols = self.cols;
        {
            let screen = self.active_screen_mut();
            screen.pending_wrap = false;
            screen.cursor_col = 0;
            for _ in 0..n {
                screen.buffer.remove(row);
                screen.buffer.insert(bottom, Row::blank(cols));
            }
            screen.buffer[row].wrapped = false;
        }
        self.last_leader = None;
        self.rotate_selection(row..=bottom, -(n as isize));
    }
}
