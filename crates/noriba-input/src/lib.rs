//! Keyboard input model and encoder.
//! Converts KeyEvent values into VT/xterm-compatible escape byte sequences.
//! OS-independent pure Rust.

mod event;
pub use event::{KeyCode, KeyEvent, Modifiers};
