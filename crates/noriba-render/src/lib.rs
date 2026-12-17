//! OS-neutral drawing types and traits, plus the Direct2D backend (Windows) and macOS stubs.

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("init failed: {0}")]
    Init(String),
    #[error("HRESULT: {0}")]
    Hr(String),
    /// The graphics device was lost (TDR, removal, reset); the backend must
    /// rebuild it. Never returned by the Metal backend.
    #[error("device lost: {0}")]
    DeviceLost(String),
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
pub use canvas::{Canvas, LayerRequest};
pub use recording::{DrawCmd, FakeFontLoader, RecordingCanvas};
pub use text_api::{
    FontDescriptor, FontError, FontHandle, FontLoader, FontMetrics, FontSource, HAlign, TextRun,
    VAlign,
};

pub mod grid;
pub use grid::GridPainter;

pub mod snapshot;

// Used by the Direct2D caches only; its tests run on every target.
#[cfg(any(target_os = "windows", test))]
mod two_gen_cache;

#[cfg(target_os = "windows")]
pub mod d2d;
#[cfg(target_os = "windows")]
mod device;
#[cfg(target_os = "windows")]
mod swapchain;

#[cfg(target_os = "macos")]
pub mod coretext;
#[cfg(target_os = "macos")]
pub mod metal;
