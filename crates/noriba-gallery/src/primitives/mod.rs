//! Primitive drawing operations for gallery / noriba-gui widgets.
//!
//! Each primitive is a small data struct (Rect, Radius, colors) plus a
//! `draw` method. Every primitive draws through `noriba_render::Canvas`
//! and compiles on every target (v0.5.0-mac.1b).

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
pub use text_field::{
    BodyMdCaretMetrics, CaretMetrics, CompositionSnapshot, CursorDir, KeyMods, TextField,
};
