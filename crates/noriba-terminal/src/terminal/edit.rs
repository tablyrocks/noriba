//! Line and character insert / delete: IL / DL (rows inside the scroll
//! region) and ICH / DCH (cells inside the cursor row).

use super::{Terminal, char_cell_width, cluster_cell_width};
use crate::Cell;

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
        let blank = self.erase_row();
        {
            let screen = self.active_screen_mut();
            screen.pending_wrap = false;
            screen.cursor_col = 0;
            for _ in 0..n {
                screen.buffer.remove(bottom);
                screen.buffer.insert(row, blank.clone());
            }
            if row + n <= bottom {
                screen.buffer[row + n].wrapped = false;
            }
            screen.unlink_row_below(bottom);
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
        let blank = self.erase_row();
        {
            let screen = self.active_screen_mut();
            screen.pending_wrap = false;
            screen.cursor_col = 0;
            for _ in 0..n {
                screen.buffer.remove(row);
                screen.buffer.insert(bottom, blank.clone());
            }
            screen.buffer[row].wrapped = false;
            screen.unlink_row_below(bottom);
        }
        self.last_leader = None;
        self.rotate_selection(row..=bottom, -(n as isize));
    }

    /// ICH: insert `n` blank cells at the cursor, shifting the rest of the
    /// row right; cells pushed past the right edge are lost. The cursor
    /// does not move.
    pub(in crate::terminal) fn insert_chars(&mut self, n: usize) {
        let cols = self.cols as usize;
        let blank = self.erase_cell();
        let screen = self.active_screen_mut();
        screen.pending_wrap = false;
        let col = screen.cursor_col as usize;
        let n = n.min(cols - col);
        let row_idx = screen.cursor_row;
        screen.buffer[row_idx].clear_fill_hint();
        let cells = &mut screen.buffer[row_idx].cells;
        cells.truncate(cols - n);
        let tail = cells.split_off(col);
        cells.extend(std::iter::repeat_n(blank, n));
        cells.extend(tail);
        repair_split_before(cells, col);
        // A wide leader shifted into the last column lost its continuation.
        if cell_width(&cells[cols - 1]) == 2 {
            cells[cols - 1] = Cell::default();
        }
        self.last_leader = None;
    }

    /// DCH: delete `n` cells at the cursor, shifting the rest of the row
    /// left and filling the right edge with blanks. The cursor does not
    /// move.
    pub(in crate::terminal) fn delete_chars(&mut self, n: usize) {
        let cols = self.cols as usize;
        let blank = self.erase_cell();
        let screen = self.active_screen_mut();
        screen.pending_wrap = false;
        let col = screen.cursor_col as usize;
        let n = n.min(cols - col);
        let row_idx = screen.cursor_row;
        screen.buffer[row_idx].clear_fill_hint();
        // The right edge is refilled with blanks, so the link to the row
        // below no longer joins real text.
        if n > 0 {
            screen.unlink_right(row_idx);
        }
        let cells = &mut screen.buffer[row_idx].cells;
        cells.drain(col..col + n);
        cells.extend(std::iter::repeat_n(blank, n));
        repair_split_before(cells, col);
        self.last_leader = None;
    }
}

/// Cells a glyph occupies, from its leader cell.
fn cell_width(cell: &Cell) -> u16 {
    cell.text
        .as_deref()
        .map(cluster_cell_width)
        .unwrap_or_else(|| char_cell_width(cell.ch))
}

/// After cells were inserted or deleted at `at`, a wide leader at `at - 1`
/// no longer has its continuation beside it: blank it so the renderer does
/// not paint half a glyph over the neighbouring cell. (A continuation cell
/// that lost its leader is a plain blank already.)
fn repair_split_before(cells: &mut [Cell], at: usize) {
    if at > 0 && cell_width(&cells[at - 1]) == 2 {
        cells[at - 1] = Cell::default();
    }
}
