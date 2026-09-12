//! Direct2D / DirectWrite / DirectComposition renderer for the terminal grid.
//! Windows-only.

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("init failed: {0}")]
    Init(String),
    #[error("HRESULT: {0}")]
    Hr(String),
}

#[cfg(target_os = "windows")]
mod device;
#[cfg(target_os = "windows")]
mod frame;
#[cfg(target_os = "windows")]
mod grid_painter;
#[cfg(target_os = "windows")]
mod renderer;
#[cfg(target_os = "windows")]
mod swapchain;
#[cfg(target_os = "windows")]
mod text;
#[cfg(target_os = "windows")]
pub use device::GraphicsDevice;
#[cfg(target_os = "windows")]
pub use frame::Frame;
#[cfg(target_os = "windows")]
pub use grid_painter::GridPainter;
#[cfg(target_os = "windows")]
pub use renderer::Renderer;
#[cfg(target_os = "windows")]
pub use swapchain::RenderSurface;
#[cfg(target_os = "windows")]
pub use text::TextEngine;
