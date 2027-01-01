//! Input handling: keyboard/IME, mouse, external drag-and-drop, and the
//! shared OS-neutral `InputRouter` both platform adapters drive `App` with.

mod char_input;
pub(in crate::app) mod dnd;
mod ime_gate;
mod keyboard;
pub use keyboard::{KeySent, MAX_KEY_REPEAT};
pub(in crate::app) mod links;
pub(in crate::app) mod mouse;
pub(in crate::app) mod mouse_clipboard;
pub(in crate::app) mod preview_drag;
mod project_cycle;
pub(in crate::app) mod rail_drag;
mod remote_input_ime;
mod remote_input_keys;
pub(in crate::app) mod remote_scroll;
pub(in crate::app) mod router;
mod router_wheel;
mod tooltip;
