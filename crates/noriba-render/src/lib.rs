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

mod backend;
mod canvas;
mod recording;
mod text_api;
pub use backend::{
    RenderBackend, RenderFrame, ShadowFactory, ShadowId, ShadowLayerSpec, ShadowSpec,
};
pub use canvas::Canvas;
pub use recording::{DrawCmd, FakeFontLoader, RecordingCanvas};
pub use text_api::{
    FontDescriptor, FontError, FontHandle, FontLoader, FontMetrics, FontSource, HAlign, TextRun,
    VAlign,
};

pub mod snapshot;

#[cfg(target_os = "windows")]
pub mod d2d;
#[cfg(target_os = "windows")]
mod device;
#[cfg(target_os = "windows")]
mod dwrite_text;
#[cfg(target_os = "windows")]
mod frame;
#[cfg(target_os = "windows")]
mod grid_painter;
/// Legacy path kept until Task 15 so pre-Task-7 callers
/// (`noriba_render::offscreen::OffscreenTarget`) keep compiling.
#[cfg(target_os = "windows")]
#[doc(hidden)]
pub use d2d::offscreen;
#[cfg(target_os = "windows")]
mod swapchain;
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
