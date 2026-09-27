//! macOS platform layer (AppKit + CAMetalLayer). v0.5.0-mac.1a skeleton:
//! every public function is `todo!()` and is filled in by mac.2–mac.4.
//!
//! Conventions carried over from the mac.0 PoC:
//! - objc2 0.6.4 family only; check crate-bundled examples in
//!   `~/.cargo/registry` rather than the (stale) GitHub examples.
//! - Every `unsafe` block carries a `// SAFETY:` comment.
//! - Avoid class-method overrides in `define_class!` (e.g. `+layerClass`
//!   does not take effect in objc2 0.6.4).

pub mod dnd;
pub mod event_loop;
pub mod geometry;
pub mod ime;
pub mod input;
pub mod menu;
pub mod timer;
pub mod window;

pub use geometry::dip_to_px;
pub use input::{MB_LEFT, MB_MIDDLE, MB_RIGHT, MOD_ALT, MOD_CTRL, MOD_SHIFT, MouseButton};
pub use timer::{set_anim_tick_awake, set_blink_tick_awake};
pub use window::Window;

#[cfg(test)]
mod tests;
