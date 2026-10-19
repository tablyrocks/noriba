//! v0.5.12: BCE (Back Color Erase), see
//! `docs/superpowers/specs/2026-10-19-noriba-v0.5.12-bce-design.md`.
//!
//! A cell blanked by an erase (EL / ED / ECH, and the blank cells of scroll /
//! insert / delete) takes only the current SGR background; foreground and
//! attributes stay default. Cells created by plain output, a resize or a
//! brand new line are not erased cells and keep `Cell::default()`.
use super::*;

impl Terminal {
    /// The blank cell an erase writes: default except for the current bg.
    pub(in crate::terminal) fn erase_cell(&self) -> Cell {
        Cell {
            bg: self.current_bg,
            ..Cell::default()
        }
    }

    // Task 2 (scroll / insert / delete) is the first caller; drop this expect then.
    #[expect(dead_code)]
    /// A full-width row of `erase_cell()` that is not a wrap continuation.
    pub(in crate::terminal) fn erase_row(&self) -> Row {
        Row {
            cells: vec![self.erase_cell(); self.cols as usize],
            wrapped: false,
        }
    }
}
