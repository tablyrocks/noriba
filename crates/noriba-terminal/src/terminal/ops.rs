use super::{Terminal, char_cell_width, cluster_cell_width};
use crate::Cell;
use crate::cell::{Attributes, Color};
use crate::grid::Row;
use crate::screen::{ActiveScreen, Screen};
use crate::selection::{Selection, SelectionMode, SelectionPoint};
use std::collections::VecDeque;

impl Terminal {
    // -------------------------------------------------------------------
    // Scroll / scrollback
    // -------------------------------------------------------------------

    /// Shift the user's viewport by `delta` rows. Positive `delta` walks
    /// into history (older rows come into view), negative `delta` walks
    /// back toward live. The result is clamped so the viewport never runs
    /// off either end. Once the viewport rejoins the live top, `follow_live`
    /// snaps back to `true` so new output continues to auto-scroll.
    pub fn scroll_by(&mut self, delta: i32) {
        if self.active == ActiveScreen::Alternate {
            tracing::debug!("scroll_by called while alternate screen is active — ignored");
            return;
        }
        let live_top = self.live_top() as i64;
        // history_top = 0: the very top of the buffer, oldest row on
        // screen.
        let new_top = (self.primary.viewport_top as i64 - delta as i64).clamp(0, live_top);
        self.primary.viewport_top = new_top as usize;
        self.primary.follow_live = self.primary.viewport_top as i64 == live_top;
    }

    /// Snap the viewport back to the live tail and re-enable auto-follow.
    /// Called from `App` after any key press that will be forwarded to
    /// the PTY — typing must always show the caller what the shell is
    /// actually doing.
    pub fn scroll_to_live(&mut self) {
        if self.active == ActiveScreen::Alternate {
            return;
        }
        self.primary.follow_live = true;
        self.primary.viewport_top = self.live_top();
    }

    /// Absolute buffer row shown at the top of the user's viewport. `0`
    /// while the alternate screen is active (it has no scrollback and
    /// ignores `scroll_by` / `scroll_to_live`).
    pub fn viewport_top(&self) -> usize {
        if self.active == ActiveScreen::Alternate {
            return 0;
        }
        self.primary.viewport_top
    }

    /// Whether the user's viewport is currently pinned to the live tail
    /// (`true`) or parked in scrollback (`false`). The alternate screen has
    /// no scrollback, so it is always considered live.
    pub fn is_live(&self) -> bool {
        if self.active == ActiveScreen::Alternate {
            return true;
        }
        self.primary.follow_live
    }

    /// Number of historical rows currently retained above the live
    /// viewport. `0` when the buffer is exactly viewport-sized, or when
    /// the alternate screen is active (it never has scrollback).
    pub fn scrollback_len(&self) -> usize {
        if self.active == ActiveScreen::Alternate {
            return 0;
        }
        self.live_top()
    }

    /// Historical row `index_from_bottom` steps above the live top.
    /// `0` = the newest historical row (just above the live viewport),
    /// `scrollback_len() - 1` = the oldest row still retained. Always
    /// `None` while the alternate screen is active.
    pub fn scrollback_row(&self, index_from_bottom: usize) -> Option<&Row> {
        if self.active == ActiveScreen::Alternate {
            return None;
        }
        let live_top = self.live_top();
        if index_from_bottom >= live_top {
            return None;
        }
        self.primary.buffer.get(live_top - 1 - index_from_bottom)
    }

    // -------------------------------------------------------------------
    // Selection
    // -------------------------------------------------------------------

    /// Start a selection at `(screen_row, col)` — coordinates are the
    /// *user's* viewport (row 0 = the top row currently rendered), so a
    /// click on what the user actually sees maps to the correct buffer
    /// row even while scrolled back into history. Both endpoints start on
    /// the click point; a caller-driven drag advances the active endpoint
    /// via [`update_selection`](Self::update_selection).
    pub fn begin_selection(&mut self, screen_row: u16, col: u16, mode: SelectionMode) {
        let point = self.point_from_screen(screen_row, col);
        self.selection = Some(Selection {
            anchor: point,
            active: point,
            mode,
        });
    }

    /// Advance the selection's active endpoint. No-op when no selection is
    /// in progress — callers should not need to track that state
    /// themselves.
    pub fn update_selection(&mut self, screen_row: u16, col: u16) {
        if self.selection.is_none() {
            return;
        }
        let point = self.point_from_screen(screen_row, col);
        if let Some(sel) = self.selection.as_mut() {
            sel.active = point;
        }
    }

    /// Discard any active selection. Called by the GUI, e.g. when the
    /// user types, pastes or clicks into the shell.
    pub fn clear_selection(&mut self) {
        self.selection = None;
    }

    /// Borrow the current selection, if any. Renderer / clipboard code
    /// consults this to decide whether to draw highlight and to extract
    /// text.
    pub fn selection(&self) -> Option<&Selection> {
        self.selection.as_ref()
    }

    /// Materialise the current selection into text suitable for the
    /// clipboard. Returns `None` when there is no selection or when the
    /// mode-specific rule for a bare click (see
    /// [`has_effective_selection`](Self::has_effective_selection)) says
    /// nothing should be copied.
    ///
    /// Trimming and row-separator rules vary by mode:
    ///
    /// | Mode      | Trim trailing spaces? | Join rows with `\n` |
    /// |-----------|-----------------------|----------------------|
    /// | Character | multi-row only        | except across wraps  |
    /// | Word      | multi-row only        | except across wraps  |
    /// | Line      | always                | except across wraps  |
    /// | Block     | never                 | always (per-row)     |
    pub fn selected_text(&self) -> Option<String> {
        if !self.has_effective_selection() {
            return None;
        }
        let sel = self.selection.as_ref()?;
        let (first_row, last_row) = self.effective_row_range()?;

        if first_row == last_row {
            let (from, to) = self.effective_span_for_row(first_row)?;
            let slice = extract_row_slice(&self.active_screen().buffer[first_row], from, to);
            return Some(match sel.mode {
                SelectionMode::Line => slice.trim_end_matches(' ').to_string(),
                _ => slice,
            });
        }

        let block = matches!(sel.mode, SelectionMode::Block);
        let trim_per_row = !block; // Character/Word/Line all trim across rows.
        let mut out = String::new();
        for r in first_row..=last_row {
            let Some((from, to)) = self.effective_span_for_row(r) else {
                continue;
            };
            let slice = extract_row_slice(&self.active_screen().buffer[r], from, to);
            if trim_per_row {
                out.push_str(slice.trim_end_matches(' '));
            } else {
                out.push_str(&slice);
            }
            if r < last_row {
                let next_wrapped = self
                    .active_screen()
                    .buffer
                    .get(r + 1)
                    .map(|nr| nr.wrapped)
                    .unwrap_or(false);
                if block || !next_wrapped {
                    out.push('\n');
                }
            }
        }
        Some(out)
    }

    /// Selection highlights the renderer should paint, one entry per
    /// selected buffer row, expressed as `(buffer_row, col_start,
    /// col_end_inclusive)`. Callers translate `buffer_row` to a screen
    /// row via their own `viewport_top` and skip anything off-screen.
    pub fn selection_spans(&self) -> Vec<(usize, u16, u16)> {
        if !self.has_effective_selection() {
            return Vec::new();
        }
        let Some((first, last)) = self.effective_row_range() else {
            return Vec::new();
        };
        let mut out = Vec::with_capacity(last - first + 1);
        for r in first..=last {
            if let Some((from, to)) = self.effective_span_for_row(r) {
                out.push((r, from, to));
            }
        }
        out
    }

    /// Convenience form of [`selection_spans`](Self::selection_spans)
    /// that pre-translates buffer rows to *user-viewport* rows and
    /// drops anything outside the current viewport. This is the shape
    /// the renderer wants.
    pub fn selection_screen_spans(&self) -> Vec<(u16, u16, u16)> {
        let vtop = self.active_screen().viewport_top;
        let vh = self.viewport_rows as usize;
        self.selection_spans()
            .into_iter()
            .filter_map(|(row, from, to)| {
                if row < vtop {
                    return None;
                }
                let screen = row - vtop;
                if screen >= vh {
                    return None;
                }
                Some((screen as u16, from, to))
            })
            .collect()
    }

    /// Whether the current selection would yield any content. Character
    /// and Block modes require a drag (anchor != active); a bare click
    /// silently yields nothing so an accidental click cannot clobber the
    /// clipboard with a lone space. Line mode selects the clicked line
    /// on a bare click, and Word mode selects the clicked word iff the
    /// click landed on a word character.
    fn has_effective_selection(&self) -> bool {
        let Some(sel) = self.selection.as_ref() else {
            return false;
        };
        if !sel.is_collapsed() {
            return true;
        }
        match sel.mode {
            SelectionMode::Character | SelectionMode::Block => false,
            SelectionMode::Line => self.active_screen().buffer.get(sel.anchor.row).is_some(),
            SelectionMode::Word => {
                let ch = self
                    .active_screen()
                    .buffer
                    .get(sel.anchor.row)
                    .and_then(|r| r.cells.get(sel.anchor.col as usize))
                    .map(|c| c.ch)
                    .unwrap_or(' ');
                is_word_char(ch)
            }
        }
    }

    /// Convert an on-screen `(screen_row, col)` to an absolute buffer
    /// point, clamping so callers can pass "one past the edge" without
    /// panicking. Used both by [`begin_selection`](Self::begin_selection)
    /// and [`update_selection`](Self::update_selection).
    fn point_from_screen(&self, screen_row: u16, col: u16) -> SelectionPoint {
        let screen = self.active_screen();
        point_in_buffer(
            screen.viewport_top,
            screen_row,
            col,
            screen.buffer.len(),
            self.cols,
        )
    }

    /// Clamp a stored selection point to the current buffer + cols
    /// dimensions. Points always originate from `point_from_screen`, but
    /// a follow-up resize could in principle shrink the world under a
    /// selection that predates it (Task 3 also clears the selection on
    /// resize, but the clamp keeps us safe if anyone ever changes that).
    fn clamp_point(&self, p: SelectionPoint) -> SelectionPoint {
        SelectionPoint {
            row: p
                .row
                .min(self.active_screen().buffer.len().saturating_sub(1)),
            col: p.col.min(self.cols.saturating_sub(1)),
        }
    }

    /// First-and-last buffer row spanned by the effective (mode-widened)
    /// selection. `None` when there is no selection at all. Whether a
    /// collapsed (anchor == active) selection actually renders anything
    /// is judged separately by
    /// [`has_effective_selection`](Self::has_effective_selection); this
    /// method just computes the geometry.
    fn effective_row_range(&self) -> Option<(usize, usize)> {
        let sel = self.selection.as_ref()?;
        let (start, end) = sel.ordered();
        let start = self.clamp_point(start);
        let end = self.clamp_point(end);
        let range = match sel.mode {
            SelectionMode::Character => (start.row, end.row),
            SelectionMode::Word => {
                let (ws_r, _) = self.widen_to_word_start(start);
                let (we_r, _) = self.widen_to_word_end(end);
                (ws_r, we_r)
            }
            SelectionMode::Line => (self.line_top(start.row), self.line_bottom(end.row)),
            SelectionMode::Block => {
                // Block treats anchor/active as opposing corners, so the
                // row range is the raw min/max of the *unordered* points.
                let a = sel.anchor.row.min(sel.active.row);
                let b = sel.anchor.row.max(sel.active.row);
                let buf_last = self.active_screen().buffer.len().saturating_sub(1);
                (a.min(buf_last), b.min(buf_last))
            }
        };
        Some(range)
    }

    /// Effective `(col_start, col_end_inclusive)` for one buffer row of
    /// the current selection. Returns `None` when the row is outside the
    /// effective range, or when there is no selection at all.
    fn effective_span_for_row(&self, row: usize) -> Option<(u16, u16)> {
        let sel = self.selection.as_ref()?;
        let (start, end) = sel.ordered();
        let start = self.clamp_point(start);
        let end = self.clamp_point(end);
        let (first, last) = self.effective_row_range()?;
        if row < first || row > last {
            return None;
        }
        let row_ref = self.active_screen().buffer.get(row)?;
        let row_last = row_ref.len().saturating_sub(1);
        match sel.mode {
            SelectionMode::Character => {
                let from = if row == start.row { start.col } else { 0 };
                let to = if row == end.row { end.col } else { row_last };
                Some((from, to))
            }
            SelectionMode::Word => {
                let (ws_r, ws_c) = self.widen_to_word_start(start);
                let (we_r, we_c) = self.widen_to_word_end(end);
                let from = if row == ws_r { ws_c } else { 0 };
                let to = if row == we_r { we_c } else { row_last };
                Some((from, to))
            }
            SelectionMode::Line => Some((0, row_last)),
            SelectionMode::Block => {
                let a_col = sel.anchor.col.min(self.cols.saturating_sub(1));
                let b_col = sel.active.col.min(self.cols.saturating_sub(1));
                Some((a_col.min(b_col), a_col.max(b_col)))
            }
        }
    }

    /// Walk left along `p`'s row while the neighbouring cell is a word
    /// character, returning the leftmost cell of the word `p` sits on.
    /// If `p` sits on whitespace we don't widen — the caller-picked
    /// position wins. Word-boundary widening stays within a single row
    /// for v0.1.0; extending across `wrapped` continuations is a
    /// nice-to-have that has never once been the difference between a
    /// good and bad UX in practice.
    fn widen_to_word_start(&self, p: SelectionPoint) -> (usize, u16) {
        let Some(row) = self.active_screen().buffer.get(p.row) else {
            return (p.row, p.col);
        };
        let col = (p.col as usize).min(row.cells.len().saturating_sub(1));
        if !is_word_char(row.cells[col].ch) {
            return (p.row, col as u16);
        }
        let mut c = col;
        while c > 0 && is_word_char(row.cells[c - 1].ch) {
            c -= 1;
        }
        (p.row, c as u16)
    }

    /// Mirror of [`widen_to_word_start`](Self::widen_to_word_start) for
    /// the right edge.
    fn widen_to_word_end(&self, p: SelectionPoint) -> (usize, u16) {
        let Some(row) = self.active_screen().buffer.get(p.row) else {
            return (p.row, p.col);
        };
        let last = row.cells.len().saturating_sub(1);
        let col = (p.col as usize).min(last);
        if !is_word_char(row.cells[col].ch) {
            return (p.row, col as u16);
        }
        let mut c = col;
        while c < last && is_word_char(row.cells[c + 1].ch) {
            c += 1;
        }
        (p.row, c as u16)
    }

    /// Walk up the `wrapped` chain that `row` participates in so callers
    /// can find the top of the logical line for Line-mode selection.
    pub(super) fn line_top(&self, row: usize) -> usize {
        let screen = self.active_screen();
        let mut r = row.min(screen.buffer.len().saturating_sub(1));
        while r > 0 && screen.buffer[r].wrapped {
            r -= 1;
        }
        r
    }

    /// Mirror of [`line_top`](Self::line_top) for the bottom edge — walk
    /// down while the *next* row is a wrapped continuation of the
    /// current one.
    pub(super) fn line_bottom(&self, row: usize) -> usize {
        let screen = self.active_screen();
        let last = screen.buffer.len().saturating_sub(1);
        let mut r = row.min(last);
        while r < last && screen.buffer[r + 1].wrapped {
            r += 1;
        }
        r
    }

    // -------------------------------------------------------------------
    // Resize / reflow
    // -------------------------------------------------------------------

    /// Change the terminal's on-screen dimensions.
    ///
    /// The two axes are treated independently:
    /// - **cols** change triggers a full-buffer reflow — every logical
    ///   line is reassembled from its `wrapped` chain, trimmed of trailing
    ///   blanks, and re-chunked at the new width. Cursor position rides
    ///   along in `(logical_line, char_offset)` space.
    /// - **viewport_rows** change never touches the buffer. Windows
    ///   Terminal parity: the shell's cursor stays glued to its absolute
    ///   buffer row, so shrinking first drops blank rows below the cursor,
    ///   then hides top rows, and widening reveals scrollback above
    ///   without pushing the cursor around.
    /// - Any size change resets both screens' scroll regions to the whole
    ///   screen (xterm).
    pub fn resize(&mut self, cols: u16, viewport_rows: u16) {
        let cols = cols.max(1);
        let viewport_rows = viewport_rows.max(1);
        if cols == self.cols && viewport_rows == self.viewport_rows {
            self.utf8_buf.clear();
            self.last_leader = None;
            return;
        }

        // A cols change reflows the entire buffer — every stored buffer
        // row index we might hold on a selection would land on the wrong
        // content. Even a viewport-only resize can shift where "screen
        // row 0" ends up, so drop the selection either way rather than
        // playing whack-a-mole with edge cases.
        self.selection = None;

        if cols != self.cols {
            self.reflow_to_cols(cols);
        }

        if viewport_rows != self.viewport_rows {
            if viewport_rows < self.viewport_rows {
                // Shrinking first drops blank rows below the cursor (the
                // padding a grow added), so a prompt near the top stays
                // put like conhost keeps it; only then do top rows hide.
                for screen in [&mut self.primary, &mut self.alternate] {
                    while screen.buffer.len() > viewport_rows as usize
                        && screen.buffer.len() - 1 > screen.cursor_row
                        && screen.buffer.back().is_some_and(is_blank_row)
                    {
                        screen.buffer.pop_back();
                    }
                }
            }
            self.viewport_rows = viewport_rows;
            // Buffer must always contain at least viewport_rows entries so
            // the shell has room to write and visible_row() always returns
            // Some for in-range screen_row. Applied to BOTH screens: the
            // inactive one must stay dimensionally consistent so a later
            // `?1049`/`?1049l` switch back to it never operates against a
            // stale, undersized buffer.
            let cols = self.cols;
            for screen in [&mut self.primary, &mut self.alternate] {
                while screen.buffer.len() < viewport_rows as usize {
                    screen.buffer.push_back(Row::blank(cols));
                }
            }
        }

        // Reconcile viewport_top and clamp the cursor into the live
        // viewport for BOTH screens — not just the active one, for the
        // same reason as above.
        for screen in [&mut self.primary, &mut self.alternate] {
            let live_top = screen.buffer.len().saturating_sub(viewport_rows as usize);
            if screen.follow_live {
                screen.viewport_top = live_top;
            } else {
                screen.viewport_top = screen.viewport_top.min(live_top);
            }
            let live_bottom = live_top + viewport_rows as usize - 1;
            if screen.cursor_row < live_top {
                screen.cursor_row = live_top;
            } else if screen.cursor_row > live_bottom {
                screen.cursor_row = live_bottom;
            }
            // A cols change already re-derived `pending_wrap` in the
            // reflow; a rows-only resize keeps it (the cursor column is
            // unchanged, so the deferred wrap is still meaningful).
            if screen.cursor_col >= cols {
                screen.cursor_col = cols - 1;
            }
            screen.reset_scroll_region(viewport_rows);
        }

        self.utf8_buf.clear();
        self.last_leader = None;
    }

    /// Rebuild both screens' buffers at a new column count. Per spec
    /// §8.1, a resize while the alternate screen is active must rebuild
    /// *both* `primary` and `alternate` — otherwise the inactive screen is
    /// left at the old column count, and a later `?1049`/`?1049l` switch
    /// back to it indexes its (still narrow) rows with the new (wider)
    /// cursor column, panicking. `cols`/`viewport_rows` are Terminal-level
    /// (shared physical dimensions), so both screens always reflow to the
    /// same target width.
    fn reflow_to_cols(&mut self, new_cols: u16) {
        let viewport_rows = self.viewport_rows;
        reflow_screen_to_cols(&mut self.primary, new_cols, viewport_rows);
        reflow_screen_to_cols(&mut self.alternate, new_cols, viewport_rows);
        self.cols = new_cols;
        // viewport_top is reconciled by the outer resize() based on
        // follow_live.
    }
}

// -------------------------------------------------------------------
// Selection helpers (free functions to avoid &self borrow gymnastics
// inside the selection API).
// -------------------------------------------------------------------

/// Absolute buffer point for `(viewport_top + screen_row, col)`, clamped
/// so callers can pass past-the-edge values without panicking.
fn point_in_buffer(
    viewport_top: usize,
    screen_row: u16,
    col: u16,
    buffer_len: usize,
    cols: u16,
) -> SelectionPoint {
    let row = (viewport_top + screen_row as usize).min(buffer_len.saturating_sub(1));
    let col = col.min(cols.saturating_sub(1));
    SelectionPoint { row, col }
}

/// A row a viewport grow could have padded: not a continuation, all default cells.
fn is_blank_row(row: &Row) -> bool {
    !row.wrapped && row.cells.iter().all(|c| *c == Cell::default())
}

/// Whether `ch` is considered part of a word for double-click widening.
/// v0.1.0 keeps the definition dead simple: any non-whitespace scalar
/// is a word char, whitespace (space, tab, non-breaking space, …) is a
/// boundary. Terminals with configurable word rules layer their
/// preferences on top of that same shape.
fn is_word_char(ch: char) -> bool {
    !ch.is_whitespace()
}

/// Collect the characters in `row.cells[start_col..=end_col_inclusive]`
/// into a `String`, honouring cluster leaders (which carry the full
/// grapheme cluster text in `Cell.text`) and skipping over wide-cell
/// continuation cells so we don't emit spurious extra spaces.
pub(super) fn extract_row_slice(row: &Row, start_col: u16, end_col_inclusive: u16) -> String {
    let cells = &row.cells;
    if cells.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    let last_idx = cells.len() - 1;
    let end = (end_col_inclusive as usize).min(last_idx);
    let mut i = start_col as usize;
    while i <= end {
        let cell = &cells[i];
        if let Some(text) = cell.text.as_deref() {
            out.push_str(text);
        } else {
            out.push(cell.ch);
        }
        let advance = cell
            .text
            .as_deref()
            .map(cluster_cell_width)
            .unwrap_or_else(|| char_cell_width(cell.ch));
        i += advance.max(1) as usize;
    }
    out
}

// -------------------------------------------------------------------
// Reflow helpers (free functions so `resize` can call them without
// worrying about &mut self borrow gymnastics).
// -------------------------------------------------------------------

/// One logical line after wrapped rows are joined: its real content plus
/// the background of a trailing uniform-blank "line fill", if any.
#[derive(Debug, Clone)]
pub(crate) struct LogicalLine {
    pub(crate) cells: Vec<Cell>,
    pub(crate) fill_bg: Color,
}

/// True for an unstyled space whose background equals `expected_bg`.
fn is_fill_blank(cell: &Cell, expected_bg: Color) -> bool {
    cell.ch == ' '
        && cell.text.is_none()
        && cell.link.is_none()
        && cell.attrs == Attributes::default()
        && cell.bg == expected_bg
}

/// Rebuild one screen's buffer at a new column count. Preserves
/// logical-line structure via each row's `wrapped` flag, tracks the
/// cursor in `(logical_line, char_offset)` space so it lands on the same
/// character after reflow. Takes `viewport_rows` explicitly (rather than
/// reading it off `Terminal`) so callers can apply the same target
/// dimensions to `primary` and `alternate` alike.
fn reflow_screen_to_cols(screen: &mut Screen, new_cols: u16, viewport_rows: u16) {
    // Snapshot everything we need before mutating. A pending wrap means
    // the logical cursor sits *after* the last-column glyph, one column
    // past where it is stored; reflow that logical position so the glyph
    // stays before the cursor.
    let old_cursor_row = screen.cursor_row;
    let old_cursor_col = screen.cursor_col + screen.pending_wrap as u16;

    // Trailing rows below `content_end` are unused space in the live
    // viewport — the shell just hasn't written there yet. Reflowing
    // them would materialise empty logical lines that then get placed
    // at the bottom of the new buffer, shoving real content up out of
    // the viewport. Skip them and let the padding step at the end
    // supply fresh blank rows below the cursor instead.
    let mut content_end = old_cursor_row;
    for (r, row) in screen.buffer.iter().enumerate() {
        if row.cells.iter().any(|c| *c != Cell::default()) {
            content_end = content_end.max(r);
        }
    }
    let end_exclusive = content_end + 1;

    // 1. Collect logical lines from the "written" portion of the
    //    buffer and locate the cursor within them.
    let (raw_lines, row_fills, cursor_pos) = collect_logical_lines(
        &screen.buffer,
        end_exclusive,
        old_cursor_row,
        old_cursor_col,
    );

    // 2. Trim trailing default cells so a widened resize doesn't drag
    //    invisible padding along, then peel off a uniform-background
    //    blank run (a "line fill" painted by BCE / EL) and remember its
    //    colour separately from the line's real content.
    let logical_lines: Vec<LogicalLine> = raw_lines
        .into_iter()
        .zip(row_fills)
        .map(|(mut line, row_fill)| {
            // A coloured trailing run is a line fill only if it reached the
            // right edge (no default padding after it); a short badge or a
            // mid-line ECH must not leak its colour across the new width.
            let reached_right_edge = line.last().map(|c| *c != Cell::default()).unwrap_or(false);
            while line.last().map(|c| *c == Cell::default()).unwrap_or(false) {
                line.pop();
            }
            let fill_bg = if reached_right_edge {
                line.last()
                    .filter(|c| c.bg != Color::Default && is_fill_blank(c, c.bg))
                    .map(|c| c.bg)
                    // No trailing fill cells (exact-fit last chunk): fall back
                    // to the colour a previous reflow recorded on the row.
                    .unwrap_or(row_fill)
            } else {
                Color::Default
            };
            while line
                .last()
                .map(|c| is_fill_blank(c, fill_bg))
                .unwrap_or(false)
            {
                line.pop();
            }
            LogicalLine {
                cells: line,
                fill_bg,
            }
        })
        .collect();

    // 3. Clamp cursor offset to the trimmed line length. Empty lines
    //    keep the caller's original column so an "at column 5 on an
    //    empty line" cursor doesn't slam to column 0.
    let cursor_pos = cursor_pos.map(|(idx, off)| {
        let line_len = logical_lines[idx].cells.len() as u16;
        if line_len > 0 {
            (idx, off.min(line_len))
        } else {
            (idx, off)
        }
    });

    // 4. Re-chunk each logical line at the new width.
    let (new_rows, cursor_visual) = reflow_lines(&logical_lines, new_cols, cursor_pos);

    // 5. Guarantee buffer >= viewport_rows so downstream invariants
    //    hold. If reflow produced fewer visual rows than the viewport
    //    needs (very short shell output), pad blanks at the bottom
    //    below the cursor so the cursor stays where it was semantically.
    let mut new_buffer: VecDeque<Row> = new_rows.into();
    while new_buffer.len() < viewport_rows as usize {
        new_buffer.push_back(Row::blank(new_cols));
    }

    // 6. Trim from the front if the reflow inflated us past capacity.
    let max_total = screen.scrollback_capacity + viewport_rows as usize;
    let mut evicted = 0usize;
    while new_buffer.len() > max_total {
        new_buffer.pop_front();
        evicted += 1;
    }

    // 7. Translate the cursor's visual position back into absolute
    //    buffer coords, applying the eviction offset.
    let (mut new_cursor_row, mut new_cursor_col) = match cursor_visual {
        Some((row, col)) => (row, col),
        None => {
            // Should not happen in practice — we always locate the
            // cursor on some logical line — but fall back to the top
            // of the live viewport rather than corrupting state.
            let ltop = new_buffer.len().saturating_sub(viewport_rows as usize);
            (ltop, 0u16)
        }
    };
    new_cursor_row = new_cursor_row.saturating_sub(evicted);
    // If eviction pushed the cursor above buffer bottom, clamp it back
    // into the live viewport.
    let new_live_top = new_buffer.len().saturating_sub(viewport_rows as usize);
    if new_cursor_row < new_live_top {
        new_cursor_row = new_live_top;
    }
    if new_cursor_row >= new_buffer.len() {
        new_cursor_row = new_buffer.len() - 1;
    }
    // A cursor that lands just past the new right edge (its line ends
    // exactly there) parks on the last column with the wrap pending, as
    // if the glyph had just been printed at this width.
    let pending_wrap = new_cursor_col >= new_cols;
    if pending_wrap {
        new_cursor_col = new_cols - 1;
    }

    screen.buffer = new_buffer;
    screen.cursor_row = new_cursor_row;
    screen.cursor_col = new_cursor_col;
    screen.pending_wrap = pending_wrap;
}

/// Logical-line cells, per-line row fill colours, and the cursor position.
type CollectedLines = (Vec<Vec<Cell>>, Vec<Color>, Option<(usize, u16)>);

/// Walk the buffer top-down, joining consecutive `wrapped` rows back into
/// the logical lines they came from. Returns the flat cell vectors along
/// with the cursor's `(line_index, character_offset)` — the offset counts
/// characters, not cells, so wide characters count as one unit. The second
/// vector holds, per logical line, the `fill_bg` of its last row.
fn collect_logical_lines(
    buffer: &VecDeque<Row>,
    end_exclusive: usize,
    cursor_row: usize,
    cursor_col: u16,
) -> CollectedLines {
    let mut lines: Vec<Vec<Cell>> = Vec::new();
    let mut row_fills: Vec<Color> = Vec::new();
    let mut cursor_pos: Option<(usize, u16)> = None;
    let end = end_exclusive.min(buffer.len());
    for (r, row) in buffer.iter().enumerate().take(end) {
        let cursor_here = if r == cursor_row {
            Some(cursor_col)
        } else {
            None
        };
        append_row(
            &mut lines,
            &mut row_fills,
            row,
            cursor_here,
            &mut cursor_pos,
        );
    }
    (lines, row_fills, cursor_pos)
}

/// Append a single row's cells to `lines`, joining onto the previous
/// logical line when `row.wrapped` is set. Record the cursor's
/// character-offset position if it lives on this row.
fn append_row(
    lines: &mut Vec<Vec<Cell>>,
    row_fills: &mut Vec<Color>,
    row: &Row,
    cursor_col: Option<u16>,
    cursor_pos: &mut Option<(usize, u16)>,
) {
    if row.wrapped && !lines.is_empty() {
        let idx = lines.len() - 1;
        let base_len = char_count(&lines[idx]);
        if let Some(col) = cursor_col {
            *cursor_pos = Some((idx, base_len + char_count_up_to(&row.cells, col)));
        }
        append_char_cells(&mut lines[idx], &row.cells);
        row_fills[idx] = row.fill_bg;
    } else {
        let idx = lines.len();
        if let Some(col) = cursor_col {
            *cursor_pos = Some((idx, char_count_up_to(&row.cells, col)));
        }
        let mut new_line = Vec::new();
        append_char_cells(&mut new_line, &row.cells);
        lines.push(new_line);
        row_fills.push(row.fill_bg);
    }
}

/// Copy `cells` into `dest`, dropping the second cell of every width-2
/// character. Reflow rebuilds continuation cells from the width, so the
/// logical line only needs the primary cell.
fn append_char_cells(dest: &mut Vec<Cell>, cells: &[Cell]) {
    let mut i = 0;
    while i < cells.len() {
        let cell = &cells[i];
        let width = char_cell_width(cell.ch);
        dest.push(cell.clone());
        i += if width == 2 { 2 } else { 1 };
    }
}

/// Character count of a logical-line cell vector (which never holds
/// wide-char continuations, so this is just `cells.len()`).
fn char_count(cells: &[Cell]) -> u16 {
    cells.len() as u16
}

/// Number of logical characters in `cells[0..end]`, treating a width-2
/// character (and its blank continuation) as one unit.
fn char_count_up_to(cells: &[Cell], end: u16) -> u16 {
    let end = (end as usize).min(cells.len());
    let mut count = 0u16;
    let mut i = 0usize;
    while i < end {
        count += 1;
        i += if char_cell_width(cells[i].ch) == 2 {
            2
        } else {
            1
        };
    }
    count
}

/// Chunk each logical line into `Row`s of `cols` width, honouring the
/// wide-char boundary rule: a width-2 character never splits between
/// rows — if it would spill past the right edge it starts a fresh
/// (`wrapped = true`) row instead.
///
/// Returns the flat list of visual rows plus the cursor's `(row_index,
/// col)` if `cursor_pos` was supplied. Empty logical lines become one
/// blank `wrapped = false` row each, painted with the line's `fill_bg`,
/// so LF-created blank lines survive the reflow. The last chunk of a
/// non-empty line is padded with the line's `fill_bg`; earlier chunks
/// (including a wide-char spill gap) pad with `Cell::default()`. The last
/// chunk's `Row::fill_bg` records the colour so it survives an exact fit.
fn reflow_lines(
    lines: &[LogicalLine],
    cols: u16,
    cursor_pos: Option<(usize, u16)>,
) -> (Vec<Row>, Option<(usize, u16)>) {
    let mut out: Vec<Row> = Vec::new();
    let mut cursor_visual: Option<(usize, u16)> = None;

    for (line_idx, logical) in lines.iter().enumerate() {
        let line = &logical.cells;
        if line.is_empty() {
            if let Some((cl, off)) = cursor_pos
                && cl == line_idx
            {
                cursor_visual = Some((out.len(), off.min(cols - 1)));
            }
            // A fully filled blank row keeps its fill colour at the new width.
            out.push(Row {
                cells: vec![
                    Cell {
                        bg: logical.fill_bg,
                        ..Cell::default()
                    };
                    cols as usize
                ],
                wrapped: false,
                fill_bg: logical.fill_bg,
            });
            continue;
        }

        let mut cell_idx: usize = 0;
        let mut first_chunk = true;
        while cell_idx < line.len() {
            let chunk_start = cell_idx;
            let mut col_used: u16 = 0;
            while cell_idx < line.len() {
                let w = char_cell_width(line[cell_idx].ch);
                if col_used + w > cols && cell_idx != chunk_start {
                    break;
                }
                col_used += w;
                cell_idx += 1;
                if col_used >= cols {
                    break;
                }
            }
            let chunk_end = cell_idx;

            if cursor_visual.is_none()
                && let Some((cl, off)) = cursor_pos
            {
                let off = off as usize;
                // An offset equal to `chunk_end` belongs to the next chunk
                // (it is that chunk's first character) unless this is the
                // line's last chunk, where it means "after the last char".
                if cl == line_idx
                    && off >= chunk_start
                    && (off < chunk_end || chunk_end == line.len())
                {
                    let vcol: u16 = line[chunk_start..off]
                        .iter()
                        .map(|c| char_cell_width(c.ch))
                        .sum();
                    cursor_visual = Some((out.len(), vcol));
                }
            }

            // Only the last chunk is padded with the line fill colour; a
            // non-last chunk may hold a wide-char spill gap, which must stay
            // `Cell::default()`.
            let pad_bg = if chunk_end == line.len() {
                logical.fill_bg
            } else {
                Color::Default
            };
            let mut cells = vec![
                Cell {
                    bg: pad_bg,
                    ..Cell::default()
                };
                cols as usize
            ];
            let mut col: u16 = 0;
            for cell in line[chunk_start..chunk_end].iter().cloned() {
                let w = char_cell_width(cell.ch);
                if (col + w) as usize > cells.len() {
                    break;
                }
                cells[col as usize] = cell;
                if w == 2 && col + 1 < cols {
                    cells[(col + 1) as usize] = Cell::default();
                }
                col += w;
            }
            out.push(Row {
                cells,
                wrapped: !first_chunk,
                fill_bg: pad_bg,
            });
            first_chunk = false;
        }
    }

    (out, cursor_visual)
}
