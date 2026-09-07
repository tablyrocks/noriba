//! Keyboard input model and encoder.
//! Converts KeyEvent values into VT/xterm-compatible escape byte sequences.
//! OS-independent pure Rust.

mod char_decoder;
mod encoder;
mod event;
mod mouse;

pub use char_decoder::CharDecoder;
pub use encoder::encode;
pub use event::{KeyCode, KeyEvent, Modifiers};
pub use mouse::{encode_mouse_event, encode_wheel, MouseAction, MouseButton, MouseModifiers};
