//! Primitive drawing operations for gallery / noriba-gui widgets.
//!
//! Each primitive is a small data struct (Rect, Radius, colors) plus a
//! `draw` method. Migrated primitives draw through `noriba_render::Canvas`
//! on every target; the rest still issue D2D calls on Windows until
//! their migration (v0.5.0-mac.1b).

pub mod button;
pub mod elevation_shadow;
pub mod focus_ring;
pub mod hit_test;
pub mod icon;
pub mod interaction_state;
pub mod rounded_rect;
pub mod spinner; // v0.4.6
pub mod text;
pub mod text_field;

pub use button::{ModalButton, ModalButtonKind};
pub use elevation_shadow::ElevationShadow;
pub use focus_ring::FocusRing;
pub use hit_test::{HitTest, hit_test_rounded_rect};
pub use icon::{Icon, IconName};
pub use interaction_state::{FadeDir, HoverFade, InteractionEvent, InteractionState};
pub use rounded_rect::{Rect, RoundedRect, StrokeSpec};
pub use spinner::Spinner;
pub use text::{Text, TextAlign, TruncateMode};
#[cfg(target_os = "windows")]
pub use text_field::BodyMdFontMetrics;
pub use text_field::{CompositionSnapshot, CursorDir, FontMetrics, KeyMods, TextField};

/// Errors that primitives can surface during draw. Mirrors
/// `noriba_render::RenderError` shape so P3 can bubble both up
/// uniformly.
#[derive(Debug, thiserror::Error)]
pub enum DrawError {
    #[error("D2D: {0}")]
    D2d(String),
}
