//! Direct2D / DirectWrite backend implementations of the OS-neutral traits
//! in `text_api.rs` / `canvas.rs` / `backend.rs` (spec §4–§5, Task 6+).
//! Windows-only.

mod backend;
mod bake;
mod bake_failures;
mod canvas;
mod fonts;
mod glyph_cache;
mod layer_cache;
mod offscreen;
mod recovery;
mod shadow;

pub use backend::{Composition, D2dBackend, D2dFrame};
pub use canvas::D2dCanvas;
pub use fonts::DWriteFontLoader;

pub use crate::device::DeviceKind;
pub(crate) use recovery::lost_or_hr;
