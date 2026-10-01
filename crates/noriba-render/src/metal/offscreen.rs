//! Offscreen drawing on a `MetalBackend`: a CPU-readable BGRA8 target, a
//! draw into it through the same `open_canvas` set-up the product frame
//! uses, and the read-back. Shared with `test_support::Offscreen`.

use std::ffi::c_void;
use std::ptr::NonNull;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{
    MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLDevice, MTLLoadAction, MTLOrigin,
    MTLPixelFormat, MTLRegion, MTLSize, MTLStorageMode, MTLTexture, MTLTextureDescriptor,
    MTLTextureUsage,
};

use super::{MetalBackend, MetalCanvas};
use crate::RenderError;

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
