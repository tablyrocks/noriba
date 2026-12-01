//! Terminal buffer + viewport, VT/ANSI parser, and the value types they
//! traffic in. OS-independent pure Rust.

mod cell;
mod cursor;
mod grid;
pub mod osc;
mod parser;
mod screen;
mod selection;
mod terminal;

pub use cell::{Attributes, Cell, Color};
pub use cursor::CursorStyle;
pub use grid::{Cursor, Row};
pub use osc::{ProgramBlockedKind, ProgramState, ProgramStatusEvent};
pub use parser::{Parser, ParserEvent};
pub use screen::{ActiveScreen, SavedCursor, Screen};
pub use selection::{Selection, SelectionMode, SelectionPoint};
pub use terminal::{
    FedChange, LinkHit, LinkTarget, MouseEncoding, MouseTrackingMode, NotificationKind,
    SYNC_OUTPUT_TIMEOUT_MS, ShellIntegrationEvent, SyncOutput, Terminal, TerminalDefaults,
    TerminalNotification, char_cell_width, cluster_cell_width, find_links, is_ambiguous_wide_char,
};
