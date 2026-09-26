//! Direct2D / DirectWrite backend implementations of the OS-neutral traits
//! in `text_api.rs` / `canvas.rs` (spec §4.3, Task 6+). Windows-only.

mod fonts;
pub use fonts::DWriteFontLoader;
pub(crate) use fonts::system_font_families;
