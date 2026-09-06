//! Terminal grid, scrollback, and VT/ANSI parser.
//! OS-independent pure Rust.

mod cell;
mod cursor;
mod grid;
mod parser;
mod scrollback;
mod terminal;

pub use cell::{Attributes, Cell, Color};
pub use cursor::CursorStyle;
pub use grid::{Cursor, Grid, Row};
pub use parser::{Parser, ParserEvent};
pub use scrollback::Scrollback;
pub use terminal::{Terminal, TerminalDefaults};
