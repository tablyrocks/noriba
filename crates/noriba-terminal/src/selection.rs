//! Selection state stored on [`Terminal`](crate::Terminal).
//!
//! Selection coordinates are held in *absolute buffer* space — a `usize`
//! row index into `Terminal`'s internal `VecDeque<Row>`. This has two
//! consequences worth spelling out:
//!
//! - Scrolling the user's viewport up or down does not disturb an existing
//!   selection. The renderer translates the buffer coords back to visible
//!   rows on the fly.
//! - Shell output that grows the buffer past its scrollback cap evicts
//!   rows from the front, which would shift every stored index. `Terminal`
//!   slides the selection up by the eviction count so it keeps covering
//!   the same text, and drops it once an endpoint's row is evicted (see
//!   `extend_buffer_by_one`). Beyond that, only a screen switch or a
//!   full-screen erase (ED 2/3) touching the selected rows drops it;
//!   ordinary output leaves it alone.

/// How the anchor and active endpoints are interpreted when the selection
/// is materialised into text and drawn as a highlight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionMode {
    /// Free-form character range — pick up wherever the mouse went down
    /// and end wherever the last drag put it, row-major.
    Character,
    /// Widen the range to whole words on both ends when the endpoints move.
    Word,
    /// Widen the range to whole logical lines (a wrapped chain counts as
    /// one) on both ends.
    Line,
    /// Rectangular selection: the range spans every cell in the row range
    /// and the column range simultaneously.
    Block,
}

/// A point inside the terminal buffer.
///
/// `row` is the absolute index into `Terminal`'s internal buffer — not a
/// screen row and not a live-viewport row. This lets a stored selection
/// survive the user scrolling the viewport up or down without any
/// coordinate juggling on the render path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionPoint {
    pub row: usize,
    pub col: u16,
}

/// The selection currently held by the terminal, if any.
///
/// The pair `(anchor, active)` is unordered — the anchor sits where the
/// user started, the active endpoint follows the drag. Callers that need a
/// row-major ordered pair should go through [`Selection::ordered`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub anchor: SelectionPoint,
    pub active: SelectionPoint,
    pub mode: SelectionMode,
}

impl Selection {
    /// Return the endpoints ordered `(start, end)` such that `start` comes
    /// before `end` in row-major order (compare `row` first, then `col`).
    /// Used by character / line-mode extraction; block mode instead
    /// compares each axis independently.
    pub fn ordered(&self) -> (SelectionPoint, SelectionPoint) {
        let a = (self.anchor.row, self.anchor.col);
        let b = (self.active.row, self.active.col);
        if a <= b {
            (self.anchor, self.active)
        } else {
            (self.active, self.anchor)
        }
    }

    /// True when the selection collapses to a single cell — the user
    /// clicked without dragging. Callers copying to the clipboard treat
    /// this as "nothing selected" so a stray click does not overwrite the
    /// clipboard with a lone space.
    pub fn is_collapsed(&self) -> bool {
        self.anchor == self.active
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_returns_anchor_first_when_already_ordered() {
        let sel = Selection {
            anchor: SelectionPoint { row: 1, col: 2 },
            active: SelectionPoint { row: 3, col: 4 },
            mode: SelectionMode::Character,
        };
        let (s, e) = sel.ordered();
        assert_eq!(s, sel.anchor);
        assert_eq!(e, sel.active);
    }

    #[test]
    fn ordered_swaps_when_active_precedes_anchor() {
        let sel = Selection {
            anchor: SelectionPoint { row: 3, col: 0 },
            active: SelectionPoint { row: 1, col: 5 },
            mode: SelectionMode::Character,
        };
        let (s, e) = sel.ordered();
        assert_eq!(s, sel.active);
        assert_eq!(e, sel.anchor);
    }

    #[test]
    fn ordered_uses_col_as_tie_breaker_within_a_row() {
        let sel = Selection {
            anchor: SelectionPoint { row: 2, col: 7 },
            active: SelectionPoint { row: 2, col: 3 },
            mode: SelectionMode::Character,
        };
        let (s, e) = sel.ordered();
        assert_eq!(s.col, 3);
        assert_eq!(e.col, 7);
    }

    #[test]
    fn is_collapsed_true_when_anchor_equals_active() {
        let p = SelectionPoint { row: 4, col: 5 };
        let sel = Selection {
            anchor: p,
            active: p,
            mode: SelectionMode::Character,
        };
        assert!(sel.is_collapsed());
    }
}
