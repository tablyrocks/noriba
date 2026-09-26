//! noriba-gallery — Widget development sandbox and reusable widget
//! library for noriba.
//!
//! The `lib` half exposes tokens / fonts / primitives so `noriba-gui`
//! (P3) can compose them into the real app UI. The `bin` half
//! (`src/main.rs`) is a scrollable canvas that renders every primitive
//! and widget for visual QA against the mockup.
//!
//! Windows-only for the D2D-touching modules; pure-data modules
//! (`tokens`, `primitives::hit_test`, `primitives::interaction_state`)
//! compile on any target so unit tests can run in CI without a Windows
//! host.

pub mod fonts;
#[cfg(target_os = "windows")]
mod legacy;
pub mod primitives;
pub mod sample_terminal;
pub mod text_layout;
pub mod tokens;
pub mod ui_fonts;
pub mod widgets;

pub use widgets::toast;
pub use widgets::toast::*;

#[cfg(target_os = "windows")]
pub mod viewer;

/// Semver-ish version string for the crate. Kept for future use by
/// `noriba-gui` (P3) if it wants to display which primitive set is
/// bundled.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
