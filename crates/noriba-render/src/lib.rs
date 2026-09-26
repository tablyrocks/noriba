//! OS-neutral drawing types and traits, plus the Direct2D backend (Windows) and macOS stubs.

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("init failed: {0}")]
    Init(String),
    #[error("HRESULT: {0}")]
    Hr(String),
}

mod types;
pub use types::{Affine, Bounds, ClipShape, Color, GradientStop, Paint, Point, Rect};

pub mod snapshot;

#[cfg(target_os = "windows")]
mod device;
#[cfg(target_os = "windows")]
mod frame;
#[cfg(target_os = "windows")]
mod grid_painter;
#[cfg(target_os = "windows")]
#[doc(hidden)]
pub mod offscreen;
#[cfg(target_os = "windows")]
mod swapchain;
#[cfg(target_os = "windows")]
mod dwrite_text;
#[cfg(target_os = "windows")]
pub use device::GraphicsDevice;
#[cfg(target_os = "windows")]
pub use dwrite_text::{TextEngine, enumerate_system_font_families};
#[cfg(target_os = "windows")]
pub use frame::Frame;
#[cfg(target_os = "windows")]
pub use grid_painter::GridPainter;
#[cfg(target_os = "windows")]
pub use swapchain::RenderSurface;
