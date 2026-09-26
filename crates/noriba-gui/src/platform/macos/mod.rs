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

#[cfg(test)]
mod tests;
