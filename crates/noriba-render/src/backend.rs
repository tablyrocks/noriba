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
    /// Whether this backend's `Canvas::draw_cached_layer` may show a kept
    /// image instead of drawing (so a held-back refresh needs a frame of
    /// its own later). The default draws every layer fresh.
    fn caches_layers(&self) -> bool {
        false
    }
    /// #397: how many times the backend rebuilt its device after a loss
    /// (0 for the device it started with). A caller that keeps device-bound
    /// state of its own compares it to the last value it saw. A backend
    /// that never loses its device keeps the default.
    fn device_generation(&self) -> u64 {
        0
    }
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

/// Dedupe key for a `ShadowSpec`: the bit pattern of every `f32`, in a
/// fixed order. Each layer contributes the same number of words, so specs
/// with different layer counts never collide. Shared by every backend's
/// `create_shadow` (D2D bakes, Metal registers).
pub(crate) fn shadow_spec_key(spec: &ShadowSpec) -> Vec<u32> {
    let mut key = Vec::with_capacity(1 + spec.layers.len() * 8);
    key.push(spec.corner_radius.to_bits());
    for l in &spec.layers {
        key.extend_from_slice(&[
            l.color.r.to_bits(),
            l.color.g.to_bits(),
            l.color.b.to_bits(),
            l.color.a.to_bits(),
            l.offset.x.to_bits(),
            l.offset.y.to_bits(),
            l.blur_radius.to_bits(),
            l.spread.to_bits(),
        ]);
    }
    key
}
