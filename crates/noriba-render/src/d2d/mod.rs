//! Direct2D / DirectWrite backend implementations of the OS-neutral traits
//! in `text_api.rs` / `canvas.rs` / `backend.rs` (spec §4–§5, Task 6+).
//! Windows-only.

mod backend;
mod canvas;
mod fonts;
#[doc(hidden)]
pub mod offscreen;
mod shadow;

pub(crate) use backend::apply_text_rendering_params;
pub use backend::{D2dBackend, D2dFrame};
pub use canvas::D2dCanvas;
pub(crate) use canvas::encode_cluster_utf16;
pub use fonts::DWriteFontLoader;
pub(crate) use fonts::system_font_families;
