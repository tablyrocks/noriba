//! Per-screen state — the buffer, cursor, viewport, and scrollback that a
//! DEC "screen" (`?1049`'s primary/alternate distinction) owns. Kept as
//! its own struct so `Terminal` can hold both a `primary` and an
//! `alternate` and route grid mutations through
//! `Terminal::active_screen_mut()` without duplicating every buffer op.

use std::collections::VecDeque;

use crate::cell::{Attributes, Color};
use crate::grid::Row;
use crate::terminal::Charset;

pub struct Screen {
    /// Circular row buffer. Front rows are the oldest scrollback; the last
    /// `viewport_rows` are what the viewer sees when `follow_live` is on.
    pub(crate) buffer: VecDeque<Row>,
    /// Cursor row measured against `buffer`'s newest row (i.e. relative to
    /// the bottom of the live region), 0-based.
    pub(crate) cursor_row: usize,
    /// Cursor column, 0-based.
    pub(crate) cursor_col: u16,
    /// Offset from the top of `buffer` to the top of the currently rendered
    /// viewport. Adjusted by `scroll_by`; snapped back on live output when
    /// `follow_live` is on.
    pub(crate) viewport_top: usize,
    /// When true, new output snaps the viewport back to the live region;
    /// when false, the user is browsing scrollback.
    pub(crate) follow_live: bool,
    /// Maximum number of scrollback rows retained. `0` disables scrollback
    /// entirely — used for the alternate screen, whose contents are
    /// meant to be transient (xterm convention).
    pub(crate) scrollback_capacity: usize,
    /// Cursor + SGR snapshot captured on `?1049h`, consumed on `?1049l`.
    pub(crate) saved_cursor: Option<SavedCursor>,
    /// Set after a glyph lands in the last column: the cursor stays on that
    /// column and the *next* glyph wraps first (xterm's deferred wrap).
    /// Keeps `cursor_col < cols` true at all times. Cleared by any cursor
    /// motion, erase, edit, or scroll.
    pub(crate) pending_wrap: bool,
    /// DECSTBM scroll region, as *live-viewport* rows (0-based, inclusive).
    /// Defaults to the whole screen; reset on resize and on `clear()`.
    pub(crate) scroll_top: u16,
    pub(crate) scroll_bottom: u16,
    /// DECSC slot (`ESC 7` / `CSI s`), one per screen as in xterm.
    pub(crate) decsc: Option<SavedCursor>,
}

impl Screen {
    /// Create a blank screen `cols` wide × `viewport_rows` tall. The
    /// buffer is prefilled with exactly `viewport_rows` blank rows so the
    /// viewer sees an empty grid at start rather than empty deque.
    pub fn new(cols: u16, viewport_rows: u16, scrollback_capacity: usize) -> Self {
        let cols = cols.max(1);
        let viewport_rows = viewport_rows.max(1);
        let mut buffer = VecDeque::with_capacity(scrollback_capacity + viewport_rows as usize);
        for _ in 0..viewport_rows {
            buffer.push_back(Row::blank(cols));
        }
        Self {
            buffer,
            cursor_row: 0,
            cursor_col: 0,
            viewport_top: 0,
            follow_live: true,
            scrollback_capacity,
            saved_cursor: None,
            pending_wrap: false,
            scroll_top: 0,
            scroll_bottom: viewport_rows - 1,
            decsc: None,
        }
    }

    /// Make the scroll region the whole `viewport_rows`-row screen.
    pub(crate) fn reset_scroll_region(&mut self, viewport_rows: u16) {
        self.scroll_top = 0;
        self.scroll_bottom = viewport_rows.max(1) - 1;
    }

    /// The rows inside a partial scroll region were just rearranged, so the
    /// row just below the bottom margin (absolute `bottom`) no longer
    /// continues the row above it: clear its `wrapped` flag when it is
    /// part of the buffer.
    pub(crate) fn unlink_row_below(&mut self, bottom: usize) {
        if let Some(row) = self.buffer.get_mut(bottom + 1) {
            row.wrapped = false;
        }
    }

    /// Clear the wrap link from the row above: if `row` is in buffer, set
    /// `row.wrapped = false`.
    pub(crate) fn unlink_left(&mut self, row: usize) {
        if let Some(r) = self.buffer.get_mut(row) {
            r.wrapped = false;
        }
    }

    /// Clear the wrap link to the row below (delegates to `unlink_row_below`).
    pub(crate) fn unlink_right(&mut self, row: usize) {
        self.unlink_row_below(row);
    }

    /// Clear wrap links on both edges: unlinks `row` from the row above and
    /// the row below.
    pub(crate) fn unlink_row(&mut self, row: usize) {
        self.unlink_left(row);
        self.unlink_right(row);
    }

    /// Clear wrap links for an entire range of rows (`top..=bottom`) and
    /// unlink the row immediately below `bottom`.
    pub(crate) fn unlink_range(&mut self, top: usize, bottom: usize) {
        let max_idx = self.buffer.len();
        for r in top..=bottom.min(max_idx.saturating_sub(1)) {
            if let Some(row) = self.buffer.get_mut(r) {
                row.wrapped = false;
            }
        }
        self.unlink_row_below(bottom);
    }

    /// Discard all buffer content and reset cursor/viewport to a clean
    /// `viewport_rows`-row state. Called on `?1049h` for the alternate
    /// screen so successive entries always start from a blank slate. The
    /// buffer is rebuilt at exactly `viewport_rows` rows (the alternate
    /// screen keeps no scrollback), so an earlier viewport shrink that left
    /// it taller than the screen cannot leave the cursor off the live rows.
    pub fn clear(&mut self, viewport_rows: u16) {
        let cols = self
            .buffer
            .front()
            .map(|r| r.cells.len() as u16)
            .unwrap_or(1);
        let viewport_rows = viewport_rows.max(1);
        self.buffer.clear();
        for _ in 0..viewport_rows {
            self.buffer.push_back(Row::blank(cols));
        }
        self.cursor_row = 0;
        self.cursor_col = 0;
        self.viewport_top = 0;
        self.follow_live = true;
        self.pending_wrap = false;
        self.scroll_top = 0;
        self.scroll_bottom = viewport_rows - 1;
        self.decsc = None;
    }

    /// RIS (`ESC c`): `clear` plus the `?1049` slot, so nothing saved before
    /// the reset can be restored after it. The buffer is emptied in place
    /// and `scrollback_capacity` is kept, so scrollback grows again later.
    pub(crate) fn reset(&mut self, viewport_rows: u16) {
        self.clear(viewport_rows);
        self.saved_cursor = None;
    }
}

/// Snapshot of cursor + SGR state. Two users, with different `row` bases:
///
/// - `?1049h` / `?1049l` (`Screen::saved_cursor`): `row` is the primary
///   screen's *absolute* buffer row (the primary buffer does not change
///   while the alternate screen is active).
/// - DECSC / DECRC (`Screen::decsc`): `row` is *live-viewport relative*, so
///   scrollback eviction between save and restore cannot shift it.
///
/// `charsets`, `gl`, `origin_mode` and `pending_wrap` are restored only by
/// DECRC. The `?1049l` path restores just `row`, `col` and the SGR state
/// (`attrs` / `fg` / `bg`); it ignores the other captured fields and
/// clears the primary screen's pending wrap.
#[derive(Debug, Clone, Copy)]
pub struct SavedCursor {
    pub row: usize,
    pub col: u16,
    pub attrs: Attributes,
    pub fg: Color,
    pub bg: Color,
    pub(crate) charsets: [Charset; 2],
    pub(crate) gl: usize,
    pub(crate) origin_mode: bool,
    pub(crate) pending_wrap: bool,
}

/// Which of a `Terminal`'s two screens is currently receiving parser
/// output and being rendered. Flipped by `?1049h` / `?1049l`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveScreen {
    Primary,
    Alternate,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_prefills_viewport_rows_of_blank_rows() {
        let s = Screen::new(80, 24, 1000);
        assert_eq!(s.buffer.len(), 24);
        assert!(s.follow_live);
        assert_eq!(s.cursor_row, 0);
        assert_eq!(s.cursor_col, 0);
        assert_eq!(s.viewport_top, 0);
        assert_eq!(s.scrollback_capacity, 1000);
    }

    #[test]
    fn zero_scrollback_still_holds_viewport_rows() {
        let s = Screen::new(80, 24, 0);
        assert_eq!(s.buffer.len(), 24);
        assert_eq!(s.scrollback_capacity, 0);
    }

    #[test]
    fn reset_also_drops_both_saved_cursor_slots_and_keeps_the_capacity() {
        let mut s = Screen::new(80, 24, 1000);
        let saved = SavedCursor {
            row: 3,
            col: 4,
            attrs: Attributes::default(),
            fg: Color::Default,
            bg: Color::Default,
            charsets: [Charset::Ascii; 2],
            gl: 0,
            origin_mode: false,
            pending_wrap: false,
        };
        s.saved_cursor = Some(saved);
        s.decsc = Some(saved);
        s.buffer.push_back(Row::blank(80));
        s.cursor_row = 5;
        s.reset(24);
        assert!(s.saved_cursor.is_none());
        assert!(s.decsc.is_none());
        assert_eq!(s.buffer.len(), 24);
        assert_eq!(s.cursor_row, 0);
        assert_eq!(s.scrollback_capacity, 1000);
    }

    #[test]
    fn clear_resets_content_cursor_and_viewport() {
        let mut s = Screen::new(80, 24, 1000);
        s.buffer[0].cells[0] = crate::cell::Cell {
            ch: 'X',
            ..Default::default()
        };
        s.cursor_row = 5;
        s.cursor_col = 10;
        s.viewport_top = 3;
        s.follow_live = false;
        s.scroll_top = 2;
        s.scroll_bottom = 5;
        s.pending_wrap = true;
        s.clear(24);
        assert_eq!(s.buffer[0].cells[0].ch, ' ');
        assert_eq!(s.cursor_row, 0);
        assert_eq!(s.cursor_col, 0);
        assert_eq!(s.viewport_top, 0);
        assert!(s.follow_live);
        assert_eq!((s.scroll_top, s.scroll_bottom), (0, 23));
        assert!(!s.pending_wrap);
    }

    fn wrapped_screen() -> Screen {
        let mut s = Screen::new(10, 6, 0);
        for r in 1..=4 {
            s.buffer[r].wrapped = true;
        }
        s
    }

    #[test]
    fn unlink_left_clears_only_the_row_itself() {
        let mut s = wrapped_screen();
        s.unlink_left(1);
        assert!(!s.buffer[1].wrapped);
        assert!(s.buffer[2].wrapped);
    }

    #[test]
    fn unlink_right_clears_only_the_row_below() {
        let mut s = wrapped_screen();
        s.unlink_right(1);
        assert!(s.buffer[1].wrapped);
        assert!(!s.buffer[2].wrapped);
    }

    #[test]
    fn unlink_row_clears_both_edges() {
        let mut s = wrapped_screen();
        s.unlink_row(1);
        assert!(!s.buffer[1].wrapped);
        assert!(!s.buffer[2].wrapped);
        assert!(s.buffer[3].wrapped);
    }

    #[test]
    fn unlink_range_clears_range_and_row_below() {
        let mut s = wrapped_screen();
        s.buffer[5].wrapped = true;
        s.unlink_range(1, 3);
        for r in 1..=4 {
            assert!(!s.buffer[r].wrapped, "row {r}");
        }
        assert!(s.buffer[5].wrapped);
    }
}
