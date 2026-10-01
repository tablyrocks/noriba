//! `MetalBackend::render_offscreen` (v0.4.18 spec §3.6): the pixel-gate
//! twin of `D2dBackend::render_offscreen`. Draws into a temporary BGRA8
//! texture instead of a drawable, through the same `open_canvas` set-up the
//! product frame uses, so the layer, the retained frame, the present
//! counters and the DPI are never touched. The texture / draw / read-back
//! helpers here are shared with `test_support::Offscreen`.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{
    MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLDevice, MTLLoadAction, MTLOrigin,
    MTLPixelFormat, MTLRegion, MTLSize, MTLStorageMode, MTLTexture, MTLTextureDescriptor,
    MTLTextureUsage,
};

use super::{MetalBackend, MetalCanvas};
use crate::RenderError;
use crate::canvas::Canvas;

/// Timed runs per scene; the same methodology as the Direct2D backend.
const OFFSCREEN_RUNS: usize = 20;

impl MetalBackend {
    /// A CPU-readable (`Shared`) BGRA8 render target of `width × height`
    /// physical pixels, or `None` when Metal cannot create it.
    pub(crate) fn new_bgra_target(
        &self,
        width: usize,
        height: usize,
    ) -> Option<Retained<ProtocolObject<dyn MTLTexture>>> {
        // SAFETY: plain descriptor constructor; the pixel format and the
        // non-zero dimensions are valid for a 2D texture.
        let desc = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                MTLPixelFormat::BGRA8Unorm,
                width,
                height,
                false,
            )
        };
        desc.setUsage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
        // CPU-readable for the `getBytes` read-back in `read_bgra`.
        desc.setStorageMode(MTLStorageMode::Shared);
        self.device.newTextureWithDescriptor(&desc)
    }

    /// Clears `target` to opaque black, runs `f` on a canvas encoding into
    /// it at `scale` (set up by `open_canvas`), and waits for the GPU. The
    /// outer error is a Metal set-up failure; the inner value is the
    /// canvas's deferred op error, if `f` recorded one.
    pub(crate) fn draw_into_texture(
        &self,
        target: &ProtocolObject<dyn MTLTexture>,
        scale: f32,
        f: impl FnOnce(&mut MetalCanvas),
    ) -> Result<Option<RenderError>, RenderError> {
        let cmd_buf = self
            .queue
            .commandBuffer()
            .ok_or_else(|| RenderError::Init("failed to create command buffer".into()))?;
        let mut canvas = self.open_canvas(
            &cmd_buf,
            target,
            MTLLoadAction::Clear,
            target.width() as f32,
            target.height() as f32,
            scale,
        )?;
        // Metal aborts the process when an encoder is dropped without
        // `endEncoding`, which would hide a panic (a failing assertion in a
        // test) inside `f`.
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&mut canvas)));
        canvas.encoder.endEncoding();
        if let Err(panic) = outcome {
            std::panic::resume_unwind(panic);
        }
        cmd_buf.commit();
        cmd_buf.waitUntilCompleted();
        Ok(canvas.error.take())
    }

    /// Draws `f` into a temporary `width_px × height_px` texture at
    /// `scale` — 20 timed encode..complete runs, no present — and returns
    /// the last run's BGRA pixels (row 0 = top) plus the median time. A
    /// deferred canvas error from any run is returned after all runs.
    pub fn render_offscreen(
        &mut self,
        width_px: u32,
        height_px: u32,
        scale: f32,
        mut f: impl FnMut(&mut dyn Canvas),
    ) -> Result<(Vec<u8>, Duration), RenderError> {
        let target = self
            .new_bgra_target(width_px as usize, height_px as usize)
            .ok_or_else(|| RenderError::Init("failed to create offscreen texture".into()))?;
        let mut samples = Vec::with_capacity(OFFSCREEN_RUNS);
        let mut error: Option<RenderError> = None;
        for _ in 0..OFFSCREEN_RUNS {
            let started = Instant::now();
            if let Some(e) = self.draw_into_texture(&target, scale, |canvas| f(canvas))? {
                error.get_or_insert(e);
            }
            samples.push(started.elapsed());
        }
        let pixels = read_bgra(&target);
        if let Some(e) = error {
            return Err(e);
        }
        Ok((pixels, crate::snapshot::median(&mut samples)))
    }
}

/// BGRA8 read-back (row 0 = top, tightly packed) of a CPU-readable
/// texture whose GPU work has completed.
pub(crate) fn read_bgra(target: &ProtocolObject<dyn MTLTexture>) -> Vec<u8> {
    let (width, height) = (target.width(), target.height());
    let mut out = vec![0u8; width * height * 4];
    let region = MTLRegion {
        origin: MTLOrigin { x: 0, y: 0, z: 0 },
        size: MTLSize {
            width,
            height,
            depth: 1,
        },
    };
    // SAFETY: `out` holds exactly `width * height` BGRA8 pixels with a row
    // stride of `width * 4`, matching `region`; the caller's command
    // buffers have completed, so the texture contents are final.
    unsafe {
        target.getBytes_bytesPerRow_fromRegion_mipmapLevel(
            NonNull::new(out.as_mut_ptr() as *mut c_void).expect("non-null buffer"),
            width * 4,
            region,
            0,
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::backend::ShadowId;
    use crate::metal::test_support::metal_backend;
    use crate::{Bounds, Color};

    #[test]
    fn render_offscreen_returns_the_drawn_pixels_and_leaves_the_backend_alone() {
        let Some(mut backend) = metal_backend("render_offscreen_returns_the_drawn_pixels") else {
            return;
        };
        let before = (
            backend.dpi_scale(),
            backend.present_count(),
            backend.has_retained_frame(),
        );
        let (px, median) = backend
            .render_offscreen(40, 30, 2.0, |canvas| {
                canvas.clear(Color {
                    r: 1.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                });
            })
            .expect("render");
        assert_eq!(px.len(), 40 * 30 * 4);
        assert_eq!(&px[0..4], &[0, 0, 255, 255], "BGRA red");
        assert!(median.as_nanos() > 0);
        assert_eq!(
            (
                backend.dpi_scale(),
                backend.present_count(),
                backend.has_retained_frame()
            ),
            before,
            "no DPI / present / retained-frame side effects"
        );
    }

    #[test]
    fn render_offscreen_draws_at_the_requested_scale() {
        let Some(mut backend) = metal_backend("render_offscreen_draws_at_the_requested_scale")
        else {
            return;
        };
        let white = Color {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        // A 5 × 5 DIP square at scale 2.0 covers 10 × 10 physical pixels.
        let (px, _) = backend
            .render_offscreen(20, 20, 2.0, |canvas| {
                canvas.fill_rect(
                    Bounds {
                        left: 0.0,
                        top: 0.0,
                        right: 5.0,
                        bottom: 5.0,
                    },
                    white,
                );
            })
            .expect("render");
        let lit = |x: usize, y: usize| px[(y * 20 + x) * 4 + 2] > 128;
        assert!(lit(9, 9), "inside the scaled square");
        assert!(!lit(10, 10) && !lit(10, 0) && !lit(0, 10), "outside it");
    }

    #[test]
    fn render_offscreen_returns_a_deferred_canvas_error_after_all_runs() {
        let Some(mut backend) = metal_backend("render_offscreen_returns_a_deferred_canvas_error")
        else {
            return;
        };
        let mut runs = 0;
        let result = backend.render_offscreen(8, 8, 1.0, |canvas| {
            runs += 1;
            canvas.draw_shadow(
                ShadowId(9_999),
                Bounds {
                    left: 0.0,
                    top: 0.0,
                    right: 4.0,
                    bottom: 4.0,
                },
            );
        });
        assert!(result.is_err(), "an unknown shadow id is a deferred error");
        assert_eq!(runs, 20, "every run still happens");
        assert!(!backend.has_retained_frame());
    }
}
