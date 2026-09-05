//! Cursor rendering style, driven by DECSCUSR (`ESC[<n> q`) or by the user's
//! configured default. The variants describe the shape only; whether the
//! cursor is currently blinking is tracked separately on `Terminal` because
//! DECSCUSR bundles the two into a single parameter.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorStyle {
    /// Full-cell block (default). The most conventional shape.
    Block,
    /// Thin horizontal line along the bottom of the cell.
    Underscore,
    /// Thin vertical line along the left of the cell.
    Bar,
}

impl Default for CursorStyle {
    fn default() -> Self {
        Self::Block
    }
}
