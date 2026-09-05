//! Keyboard input model and encoder.
//! Converts KeyEvent values into VT/xterm-compatible escape byte sequences.
//! OS-independent pure Rust.

mod encoder;
mod event;
pub use encoder::encode;
pub use event::{KeyCode, KeyEvent, Modifiers};
