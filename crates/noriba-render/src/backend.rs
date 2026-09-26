//! `RenderBackend` / `RenderFrame` / `ShadowFactory`: the OS-neutral frame
//! lifecycle around a `Canvas` (spec §5.1). OS-specific construction
//! (`D2dBackend::new`, `MetalBackend::new`, …) lives outside these traits.

use std::rc::Rc;

use crate::canvas::Canvas;
use crate::text_api::FontLoader;
use crate::{Color, Point, Rect, RenderError};

/// Owns the swapchain/device and produces frames. `Frame<'a>` borrows
/// `&mut self` for its lifetime, so `ShadowFactory::create_shadow` (which
/// also needs `&mut self`) cannot be called while a frame is open —
/// enforced at compile time; no runtime check is added.
pub trait RenderBackend: ShadowFactory {
    type Frame<'a>: RenderFrame
    where
        Self: 'a;
    /// Begins a full-surface frame. Retargets the context/surface DPI
    /// only if `scale` differs from the previous call.
    fn begin_frame(&mut self, scale: f32) -> Result<Self::Frame<'_>, RenderError>;
    /// Begins a frame that only needs to repaint `dirty`. The Direct2D
    /// backend ignores `dirty` and behaves exactly like `begin_frame`
    /// (spec §5.2, D11); a partial-redraw-capable backend (Metal) can
    /// blit the previous drawable and load instead of clearing.
    fn begin_partial_frame(
        &mut self,
        scale: f32,
        dirty: Rect,
    ) -> Result<Self::Frame<'_>, RenderError>;
    fn resize(&mut self, width_px: u32, height_px: u32) -> Result<(), RenderError>;
    fn font_loader(&self) -> Rc<dyn FontLoader>;
}

/// One frame's `Canvas` plus its RAII lifecycle. Dropping without calling
/// `end_frame` ends the draw session without presenting (mirrors today's
/// `Frame` drop behavior).
pub trait RenderFrame {
    fn canvas(&mut self) -> &mut dyn Canvas;
    /// Ends the draw session and presents. Returns the first deferred
    /// `Canvas` op error, if any — ops are infallible (D5), so backend
    /// errors surface here instead, and a non-empty error means the
    /// backend did not present (D18).
    fn end_frame(self) -> Result<(), RenderError>;
}

/// Bakes shadow bitmaps outside of any open frame (spec §5.3).
pub trait ShadowFactory {
    fn create_shadow(&mut self, spec: &ShadowSpec) -> Result<ShadowId, RenderError>;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowLayerSpec {
    pub color: Color,
    pub offset: Point,
    pub blur_radius: f32,
    pub spread: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShadowSpec {
    pub layers: Vec<ShadowLayerSpec>,
    pub corner_radius: f32,
}

/// Opaque handle to a baked shadow bitmap set. `create_shadow` dedupes by
/// `ShadowSpec` (comparing `f32` fields via `to_bits`), so re-baking the
/// same spec (e.g. on every DPI change) returns the existing id (spec §5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShadowId(pub u32);
