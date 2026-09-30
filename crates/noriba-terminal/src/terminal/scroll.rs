//! Scroll regions (DECSTBM) and every operation that moves whole rows of
//! the live screen: line feed / index / reverse index, SU / SD, and the
//! buffer growth that feeds scrollback.
//!
//! A whole-screen region keeps the classic buffer + viewport behaviour:
//! scrolling up grows the buffer so the top row slides into scrollback.
//! A partial region rotates rows *inside* the live screen and never
//! touches scrollback (alacritty / kitty semantics). Row moves must keep
//! the selection (absolute rows) consistent — see `rotate_selection`.

use super::Terminal;
use crate::grid::Row;
use std::ops::RangeInclusive;

impl Terminal {
    /// Absolute buffer rows `(top, bottom)` (inclusive) of the active
    /// screen's scroll region.
    pub(in crate::terminal) fn region_abs(&self) -> (usize, usize) {
        let live_top = self.live_top();
        let s = self.active_screen();
        (
            live_top + s.scroll_top as usize,
            live_top + s.scroll_bottom as usize,
        )
    }

    /// Whether the active screen's region spans the whole screen.
    pub(in crate::terminal) fn full_scroll_region(&self) -> bool {
        let s = self.active_screen();
        s.scroll_top == 0 && s.scroll_bottom == self.viewport_rows - 1
    }

    /// Move the cursor to the home position: the top-left of the screen,
    /// or of the scroll region while DECOM is on.
    pub(in crate::terminal) fn cursor_home(&mut self) {
        let row = if self.origin_mode {
            self.region_abs().0
        } else {
            self.live_top()
        };
        let screen = self.active_screen_mut();
        screen.cursor_row = row;
        screen.cursor_col = 0;
        screen.pending_wrap = false;
    }

    /// LF / VT / FF / IND.
    pub(in crate::terminal) fn index(&mut self) {
        self.advance_line(false);
    }

    /// RI: move up one row; at the region's top margin scroll the region
    /// down instead. On the top row of the screen above the region the
    /// cursor stays put.
    pub(in crate::terminal) fn reverse_index(&mut self) {
        self.active_screen_mut().pending_wrap = false;
        let (top, _) = self.region_abs();
        let live_top = self.live_top();
        let row = self.active_screen().cursor_row;
        if row == top {
            self.scroll_down(1);
        } else if row > live_top {
            self.active_screen_mut().cursor_row -= 1;
        }
    }

    /// Move the cursor to the next line (LF / IND / auto-wrap). At the
    /// region's bottom margin the region scrolls up one row instead; on the
    /// bottom row of the screen below the region the cursor stays put
    /// (xterm). The destination row's `wrapped` flag records whether this
    /// is an auto-wrap continuation.
    pub(in crate::terminal) fn advance_line(&mut self, wrapped: bool) {
        self.active_screen_mut().pending_wrap = false;
        let (_, region_bottom) = self.region_abs();
        let screen_bottom = self.live_top() + self.viewport_rows as usize - 1;
        let row = self.active_screen().cursor_row;
        if row == region_bottom {
            self.scroll_up(1);
        } else if row < screen_bottom {
            self.active_screen_mut().cursor_row += 1;
        } else {
            return;
        }
        let screen = self.active_screen_mut();
        let row = screen.cursor_row;
        screen.buffer[row].wrapped = wrapped;
    }

    /// Scroll the region up `n` rows: its top rows leave, blank rows enter
    /// at the bottom margin. A whole-screen region grows the buffer (the
    /// top rows slide into scrollback on the primary screen); a partial
    /// region rotates rows inside the live screen. The cursor keeps its
    /// on-screen position.
    pub(in crate::terminal) fn scroll_up(&mut self, n: usize) {
        let (top, bottom) = self.region_abs();
        let n = n.min(bottom - top + 1);
        self.active_screen_mut().pending_wrap = false;
        self.last_leader = None;
        if n == 0 {
            return;
        }
        if self.full_scroll_region() {
            let rel = self.active_screen().cursor_row - self.live_top();
            for _ in 0..n {
                self.extend_buffer_by_one();
            }
            let live_top = self.live_top();
            self.active_screen_mut().cursor_row = live_top + rel;
            return;
        }
        let cols = self.cols;
        {
            let screen = self.active_screen_mut();
            for _ in 0..n {
                screen.buffer.remove(top);
                screen.buffer.insert(bottom, Row::blank(cols));
            }
            // The row now at the top margin no longer follows the row
            // above it, and the row below the bottom margin no longer
            // follows the region's (new) bottom row.
            screen.buffer[top].wrapped = false;
            screen.unlink_row_below(bottom);
        }
        self.rotate_selection(top..=bottom, -(n as isize));
    }

    /// Scroll the region down `n` rows: blank rows enter at the top margin,
    /// rows leave at the bottom margin. Never touches scrollback. The
    /// cursor keeps its on-screen position.
    pub(in crate::terminal) fn scroll_down(&mut self, n: usize) {
        let (top, bottom) = self.region_abs();
        let n = n.min(bottom - top + 1);
        self.active_screen_mut().pending_wrap = false;
        self.last_leader = None;
        if n == 0 {
            return;
        }
        let cols = self.cols;
        {
            let screen = self.active_screen_mut();
            for _ in 0..n {
                screen.buffer.remove(bottom);
                screen.buffer.insert(top, Row::blank(cols));
            }
            if top + n <= bottom {
                screen.buffer[top + n].wrapped = false;
            }
            screen.unlink_row_below(bottom);
        }
        self.rotate_selection(top..=bottom, n as isize);
    }

    /// Keep the selection consistent with the absolute rows in `range`
    /// moving by `delta` rows (negative = up). A selection wholly outside
    /// the range is untouched; one wholly inside moves with its rows and
    /// is dropped once an endpoint leaves the range; one that straddles
    /// the range boundary is dropped, since only part of the text the user
    /// picked moved.
    pub(in crate::terminal) fn rotate_selection(
        &mut self,
        range: RangeInclusive<usize>,
        delta: isize,
    ) {
        let Some(sel) = self.selection.as_mut() else {
            return;
        };
        let (lo, hi) = (*range.start(), *range.end());
        let anchor_in = range.contains(&sel.anchor.row);
        let active_in = range.contains(&sel.active.row);
        if !anchor_in && !active_in {
            let top = sel.anchor.row.min(sel.active.row);
            let bottom = sel.anchor.row.max(sel.active.row);
            if bottom < lo || top > hi {
                return;
            }
            // Both endpoints outside but the range sits between them.
            self.selection = None;
            return;
        }
        if !(anchor_in && active_in) {
            self.selection = None;
            return;
        }
        let shift = |row: usize| -> Option<usize> {
            let moved = row as isize + delta;
            (lo as isize..=hi as isize)
                .contains(&moved)
                .then_some(moved as usize)
        };
        match (shift(sel.anchor.row), shift(sel.active.row)) {
            (Some(anchor), Some(active)) => {
                sel.anchor.row = anchor;
                sel.active.row = active;
            }
            _ => self.selection = None,
        }
    }

    /// Grow the buffer by one blank row at the bottom, evicting from the
    /// front if we've exceeded scrollback_capacity + viewport_rows. When we
    /// evict, `cursor_row`, `viewport_top` and the selection rows are
    /// decremented by the eviction count so their semantic positions stay
    /// the same; when
    /// we're in follow-live mode, `viewport_top` is finally pinned to the
    /// new live top so it always shows the fresh row.
    pub(in crate::terminal) fn extend_buffer_by_one(&mut self) {
        let cols = self.cols;
        let viewport_rows = self.viewport_rows as usize;
        let mut evicted = 0usize;
        {
            let screen = self.active_screen_mut();
            screen.buffer.push_back(Row::blank(cols));
            let max_total = screen.scrollback_capacity + viewport_rows;
            while screen.buffer.len() > max_total {
                screen.buffer.pop_front();
                screen.cursor_row = screen.cursor_row.saturating_sub(1);
                screen.viewport_top = screen.viewport_top.saturating_sub(1);
                evicted += 1;
            }
        }
        if evicted > 0 {
            self.shift_selection_up(evicted);
        }
        if self.active_screen().follow_live {
            let live_top = self.live_top();
            self.active_screen_mut().viewport_top = live_top;
        }
    }

    /// Slide the selection's absolute rows up by `evicted` rows removed
    /// from the buffer front. Drops the selection when either endpoint
    /// sat on an evicted row: part of the text the user picked is gone,
    /// so the range no longer describes it.
    pub(in crate::terminal) fn shift_selection_up(&mut self, evicted: usize) {
        let Some(sel) = self.selection.as_mut() else {
            return;
        };
        match (
            sel.anchor.row.checked_sub(evicted),
            sel.active.row.checked_sub(evicted),
        ) {
            (Some(anchor_row), Some(active_row)) => {
                sel.anchor.row = anchor_row;
                sel.active.row = active_row;
            }
            _ => self.selection = None,
        }
    }
}
