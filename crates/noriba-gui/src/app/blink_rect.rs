//! The dirty rect of a cursor-blink frame (v0.5.0-mac.5b spec §3-3).
//! Blink only changes the MainTerminal cursor, so on a backend with
//! partial frames the blink tick repaints just the cursor cell(s).

use noriba_gallery::primitives::Rect;

use super::App;

/// Extra DIPs around the cursor cell: covers the 1-DIP hollow-cursor
/// stroke and anti-aliasing bleed.
pub(crate) const BLINK_DIRTY_MARGIN_DIP: f32 = 2.0;

/// DIP rect of `span` cells starting at `(row, col)` of a grid whose cell
/// (0, 0) sits at `origin`, grown by `margin` on every side.
pub(crate) fn cursor_cell_rect(
    origin: (f32, f32),
    cell: (f32, f32),
    row: u16,
    col: u16,
    span: u16,
    margin: f32,
) -> Rect {
    let (cw, ch) = cell;
    Rect::new(
        origin.0 + col as f32 * cw - margin,
        origin.1 + row as f32 * ch - margin,
        span.max(1) as f32 * cw + margin * 2.0,
        ch + margin * 2.0,
    )
}

impl App {
    /// The cursor cell(s) a blink frame must repaint, or `None` when the
    /// cursor rect cannot be trusted — before the first frame, without an
    /// active session, while scrolled back, composing with the IME, or
    /// with a modal open — in which case the caller widens the repaint.
    pub(crate) fn blink_dirty_rect(&self) -> Option<Rect> {
        if self.last_tree.is_none()
            || self.composition.is_some()
            || !self.state.modal_stack.is_empty()
        {
            return None;
        }
        let session = self.active_session()?;
        if session.is_scrolled() {
            return None;
        }
        let (col, row) = session.terminal().viewport_cursor()?;
        let rows = session.visible_rows();
        let (start, span) = rows
            .get(row as usize)
            .map(|r| r.cursor_span_at(col))
            .unwrap_or((col, 1));
        let origin = self.main_terminal_grid_origin_dip()?;
        Some(cursor_cell_rect(
            origin,
            self.painter.cell_size(),
            row,
            start,
            span,
            BLINK_DIRTY_MARGIN_DIP,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_cell_with_margin() {
        let r = cursor_cell_rect((100.0, 50.0), (8.0, 16.0), 2, 3, 1, 2.0);
        assert_eq!(r, Rect::new(122.0, 80.0, 12.0, 20.0));
    }

    #[test]
    fn wide_span_covers_two_cells() {
        let r = cursor_cell_rect((0.0, 0.0), (8.0, 16.0), 0, 4, 2, 0.0);
        assert_eq!(r, Rect::new(32.0, 0.0, 16.0, 16.0));
    }

    #[test]
    fn zero_span_is_treated_as_one() {
        let r = cursor_cell_rect((0.0, 0.0), (8.0, 16.0), 0, 0, 0, 0.0);
        assert_eq!(r.width, 8.0);
    }
}
