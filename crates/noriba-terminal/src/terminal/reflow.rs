//! Reflow on resize: rebuilding a screen's rows at a new column count (moved out of `ops.rs`, #9).

use super::{Terminal, char_cell_width};
use crate::Cell;
use crate::cell::{Attributes, Color};
use crate::grid::Row;
use crate::screen::Screen;
use std::collections::VecDeque;

impl Terminal {
    /// Rebuild both screens' buffers at a new column count. Per spec
    /// §8.1, a resize while the alternate screen is active must rebuild
    /// *both* `primary` and `alternate` — otherwise the inactive screen is
    /// left at the old column count, and a later `?1049`/`?1049l` switch
    /// back to it indexes its (still narrow) rows with the new (wider)
    /// cursor column, panicking. `cols`/`viewport_rows` are Terminal-level
    /// (shared physical dimensions), so both screens always reflow to the
    /// same target width.
    pub(super) fn reflow_to_cols(&mut self, new_cols: u16) {
        let viewport_rows = self.viewport_rows;
        reflow_screen_to_cols(&mut self.primary, new_cols, viewport_rows);
        reflow_screen_to_cols(&mut self.alternate, new_cols, viewport_rows);
        self.cols = new_cols;
        // viewport_top is reconciled by the outer resize() based on
        // follow_live.
    }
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

/// Where the cursor is inside the logical lines, so reflow can put it back
/// on the same character at a new width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CursorInLine {
    /// Index of the logical line.
    line: usize,
    /// Characters before the cursor on that line (a wide character counts as one).
    chars: u16,
    /// 1 when the cursor sits on the continuation cell of the wide character
    /// at `chars`, otherwise 0.
    cell_in_char: u16,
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
/// cursor in `(logical_line, char_offset, cell_in_char)` space so it lands
/// on the same character, and the same cell of a wide character, after
/// reflow. Takes `viewport_rows` explicitly (rather than reading it off
/// `Terminal`) so callers can apply the same target dimensions to
/// `primary` and `alternate` alike.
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
    //    A cursor at or past the end of the line is no longer inside a
    //    wide character, so its cell offset is dropped.
    let cursor_pos = cursor_pos.map(|pos| {
        let line_len = logical_lines[pos.line].cells.len() as u16;
        if line_len > 0 {
            let at_end = pos.chars >= line_len;
            CursorInLine {
                chars: pos.chars.min(line_len),
                cell_in_char: if at_end { 0 } else { pos.cell_in_char },
                ..pos
            }
        } else {
            pos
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
type CollectedLines = (Vec<Vec<Cell>>, Vec<Color>, Option<CursorInLine>);

/// Walk the buffer top-down, joining consecutive `wrapped` rows back into
/// the logical lines they came from. Returns the flat cell vectors along
/// with the cursor's `CursorInLine` — its `chars` counts characters, not
/// cells, so wide characters count as one unit, plus the cell inside a wide
/// character when the cursor is on its continuation cell. The second
/// vector holds, per logical line, the `fill_bg` of its last row.
fn collect_logical_lines(
    buffer: &VecDeque<Row>,
    end_exclusive: usize,
    cursor_row: usize,
    cursor_col: u16,
) -> CollectedLines {
    let mut lines: Vec<Vec<Cell>> = Vec::new();
    let mut row_fills: Vec<Color> = Vec::new();
    let mut cursor_pos: Option<CursorInLine> = None;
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
/// character-offset position (and its cell inside a wide character) if it
/// lives on this row.
fn append_row(
    lines: &mut Vec<Vec<Cell>>,
    row_fills: &mut Vec<Color>,
    row: &Row,
    cursor_col: Option<u16>,
    cursor_pos: &mut Option<CursorInLine>,
) {
    if row.wrapped && !lines.is_empty() {
        let idx = lines.len() - 1;
        let base_len = char_count(&lines[idx]);
        if let Some(col) = cursor_col {
            let (n, cell_in_char) = char_count_up_to(&row.cells, col);
            *cursor_pos = Some(CursorInLine {
                line: idx,
                chars: base_len + n,
                cell_in_char,
            });
        }
        append_char_cells(&mut lines[idx], &row.cells);
        row_fills[idx] = row.fill_bg;
    } else {
        let idx = lines.len();
        if let Some(col) = cursor_col {
            let (n, cell_in_char) = char_count_up_to(&row.cells, col);
            *cursor_pos = Some(CursorInLine {
                line: idx,
                chars: n,
                cell_in_char,
            });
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
/// character (and its blank continuation) as one unit, and the cell inside
/// the character at that count: 1 when `end` is the continuation cell of a
/// wide character (which is then not counted), otherwise 0. A position at
/// the row's width is the pending-wrap position past the last cell, never a
/// continuation cell.
fn char_count_up_to(cells: &[Cell], end: u16) -> (u16, u16) {
    let end = (end as usize).min(cells.len());
    let mut count = 0u16;
    let mut i = 0usize;
    while i < end {
        let wide = char_cell_width(cells[i].ch) == 2;
        if wide && i + 1 == end && end < cells.len() {
            return (count, 1);
        }
        count += 1;
        i += if wide { 2 } else { 1 };
    }
    (count, 0)
}

/// Chunk each logical line into `Row`s of `cols` width, honouring the
/// wide-char boundary rule: a width-2 character never splits between
/// rows — if it would spill past the right edge it starts a fresh
/// (`wrapped = true`) row instead.
///
/// Returns the flat list of visual rows plus the cursor's `(row_index,
/// col)` if `cursor_pos` was supplied. A cursor on a wide character's
/// continuation cell lands on the column after the character's leader cell
/// (that continuation cell), capped at `cols - 1` so a one-column screen
/// keeps it on screen. Empty logical lines become one blank
/// `wrapped = false` row each, painted with the line's `fill_bg`,
/// so LF-created blank lines survive the reflow. The last chunk of a
/// non-empty line is padded with the line's `fill_bg`; earlier chunks
/// (including a wide-char spill gap) pad with `Cell::default()`. The last
/// chunk's `Row::fill_bg` records the colour so it survives an exact fit.
fn reflow_lines(
    lines: &[LogicalLine],
    cols: u16,
    cursor_pos: Option<CursorInLine>,
) -> (Vec<Row>, Option<(usize, u16)>) {
    let mut out: Vec<Row> = Vec::new();
    let mut cursor_visual: Option<(usize, u16)> = None;

    for (line_idx, logical) in lines.iter().enumerate() {
        let line = &logical.cells;
        if line.is_empty() {
            if let Some(pos) = cursor_pos
                && pos.line == line_idx
            {
                cursor_visual = Some((out.len(), pos.chars.min(cols - 1)));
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
                && let Some(pos) = cursor_pos
            {
                let (cl, off) = (pos.line, pos.chars as usize);
                // An offset equal to `chunk_end` belongs to the next chunk
                // (it is that chunk's first character) unless this is the
                // line's last chunk, where it means "after the last char".
                if cl == line_idx
                    && off >= chunk_start
                    && (off < chunk_end || chunk_end == line.len())
                {
                    let mut vcol: u16 = line[chunk_start..off]
                        .iter()
                        .map(|c| char_cell_width(c.ch))
                        .sum();
                    vcol += pos.cell_in_char;
                    if pos.cell_in_char > 0 {
                        vcol = vcol.min(cols - 1);
                    }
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
