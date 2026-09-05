//! Terminal grid, scrollback, and VT/ANSI parser.
//! OS-independent pure Rust.

mod cell;
mod grid;
mod terminal;

pub use cell::{Attributes, Cell, Color};
pub use grid::{Cursor, Grid};
pub use terminal::Terminal;
