//! Shared helpers for tests that need a real Metal device.
//!
//! Policy (spec §5.1): a test that needs a Metal device skips with a
//! message when none exists, unless `NORIBA_REQUIRE_METAL=1` is set, in
//! which case it fails. This keeps CI hosts with a GPU from silently
//! passing tests that never ran. Every Metal test (inline or integration,
//! in any crate) goes through [`metal_device`] / [`metal_backend`] so the
//! policy lives in exactly one place.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::NSString;
use objc2_metal::{
    MTLClearColor, MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLDevice, MTLLoadAction,
    MTLOrigin, MTLPixelFormat, MTLRegion, MTLRenderPassDescriptor, MTLRenderPipelineState, MTLSize,
    MTLStoreAction, MTLTexture, MTLTextureDescriptor, MTLTextureUsage,
};
use objc2_quartz_core::CAMetalLayer;

use super::{GlyphCache, MetalBackend, MetalCanvas, create_pipeline};
use crate::coretext::CoreTextFontLoader;

/// Environment variable that turns a missing Metal device into a failure.
pub const REQUIRE_METAL_ENV: &str = "NORIBA_REQUIRE_METAL";

/// Whether `value` (the raw `NORIBA_REQUIRE_METAL` value) demands a device.
pub fn metal_required(value: Option<&str>) -> bool {
    value == Some("1")
}

/// Reports a missing Metal device for `test`: panics when `required`,
/// otherwise prints a skip message. Callers return early afterwards.
pub fn on_missing_metal(required: bool, test: &str, reason: &str) {
    if required {
        panic!("{test}: Metal device required ({REQUIRE_METAL_ENV}=1) but unavailable: {reason}");
    }
    eprintln!("Skipping {test}: {reason}");
}

/// Applies the policy from the `NORIBA_REQUIRE_METAL` environment
/// variable to a missing Metal device (or failed backend creation).
pub fn report_missing_metal(test: &str, reason: &str) {
    let value = std::env::var(REQUIRE_METAL_ENV).ok();
    on_missing_metal(metal_required(value.as_deref()), test, reason);
}

/// The system default Metal device, or `None` (after applying the policy).
pub fn metal_device(test: &str) -> Option<Retained<ProtocolObject<dyn MTLDevice>>> {
    let device = objc2_metal::MTLCreateSystemDefaultDevice();
    if device.is_none() {
        report_missing_metal(test, "no Metal device available");
    }
    device
}

/// A `MetalBackend` on a fresh `CAMetalLayer`, or `None` (after applying
/// the policy) when the backend cannot be created.
pub fn metal_backend(test: &str) -> Option<MetalBackend> {
    match MetalBackend::new(CAMetalLayer::new()) {
        Ok(backend) => Some(backend),
        Err(e) => {
            report_missing_metal(test, &format!("MetalBackend::new failed: {e:?}"));
            None
        }
    }
}

/// An offscreen BGRA8 render target with the backend's pipelines, used for
/// pixel read-back tests of `MetalCanvas`.
pub struct Offscreen {
    pub device: Retained<ProtocolObject<dyn MTLDevice>>,
    pub queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    pub target: Retained<ProtocolObject<dyn MTLTexture>>,
    pub solid_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pub textured_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pub rounded_rect_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pub shadow_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pub shadows: super::shadow::ShadowStoreRef,
    pub font_loader: Rc<CoreTextFontLoader>,
    pub glyph_cache: GlyphCache,
    pub width: usize,
    pub height: usize,
}

impl Offscreen {
    /// `width × height` physical pixels, or `None` (after applying the
    /// policy) when there is no Metal device.
    pub fn new(test: &str, width: usize, height: usize) -> Option<Self> {
        let device = metal_device(test)?;
        let queue = device.newCommandQueue().expect("newCommandQueue");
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
        let target = device
            .newTextureWithDescriptor(&desc)
            .expect("offscreen target texture");

        let src = NSString::from_str(super::SHADER_SOURCE);
        let library = device
            .newLibraryWithSource_options_error(&src, None)
            .expect("compile MSL shader");
        let solid_pipeline =
            create_pipeline(&device, &library, "solid_vertex", "solid_fragment", false);
        let textured_pipeline = create_pipeline(
            &device,
            &library,
            "textured_vertex",
            "textured_fragment",
            true,
        );
        let rounded_rect_pipeline = create_pipeline(
            &device,
            &library,
            "rounded_rect_vertex",
            "rounded_rect_fragment",
            false,
        );
        let shadow_pipeline =
            create_pipeline(&device, &library, "shadow_vertex", "shadow_fragment", false);

        Some(Self {
            device,
            queue,
            target,
            solid_pipeline,
            textured_pipeline,
            rounded_rect_pipeline,
            shadow_pipeline,
            shadows: Default::default(),
            font_loader: Rc::new(CoreTextFontLoader::new()),
            glyph_cache: GlyphCache::default(),
            width,
            height,
        })
    }

    /// Clears the target to opaque black, runs `f` on a `MetalCanvas` at
    /// `dpi_scale`, and returns the BGRA read-back (row 0 = top).
    pub fn render(&self, dpi_scale: f32, f: impl FnOnce(&mut MetalCanvas)) -> Vec<u8> {
        let pass = MTLRenderPassDescriptor::renderPassDescriptor();
        // SAFETY: color attachment index 0 always exists on a render pass
        // descriptor.
        let att = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        att.setTexture(Some(&self.target));
        att.setLoadAction(MTLLoadAction::Clear);
        att.setStoreAction(MTLStoreAction::Store);
        att.setClearColor(MTLClearColor {
            red: 0.0,
            green: 0.0,
            blue: 0.0,
            alpha: 1.0,
        });

        let cmd_buf = self.queue.commandBuffer().expect("commandBuffer");
        let encoder = cmd_buf
            .renderCommandEncoderWithDescriptor(&pass)
            .expect("render encoder");
        let mut canvas = MetalCanvas::new(
            encoder,
            self.solid_pipeline.clone(),
            self.textured_pipeline.clone(),
            self.rounded_rect_pipeline.clone(),
            self.device.clone(),
            self.glyph_cache.clone(),
            self.font_loader.clone(),
            self.width as f32,
            self.height as f32,
            dpi_scale,
            self.shadow_pipeline.clone(),
            self.shadows.clone(),
        );
        // Metal aborts the process when an encoder is dropped without
        // `endEncoding`, which would hide a failing assertion inside `f`.
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&mut canvas)));
        canvas.encoder.endEncoding();
        if let Err(panic) = outcome {
            std::panic::resume_unwind(panic);
        }
        cmd_buf.commit();
        cmd_buf.waitUntilCompleted();

        let mut out = vec![0u8; self.width * self.height * 4];
        let region = MTLRegion {
            origin: MTLOrigin { x: 0, y: 0, z: 0 },
            size: MTLSize {
                width: self.width,
                height: self.height,
                depth: 1,
            },
        };
        // SAFETY: `out` holds exactly `width * height` BGRA8 pixels with a
        // row stride of `width * 4`, matching `region`; the command buffer
        // has completed, so the texture contents are final.
        unsafe {
            self.target.getBytes_bytesPerRow_fromRegion_mipmapLevel(
                NonNull::new(out.as_mut_ptr() as *mut c_void).expect("non-null buffer"),
                self.width * 4,
                region,
                0,
            );
        }
        out
    }

    /// `(r, g, b)` of the read-back pixel at `(x, y)`.
    pub fn rgb(&self, buf: &[u8], x: usize, y: usize) -> (u8, u8, u8) {
        let i = (y * self.width + x) * 4;
        (buf[i + 2], buf[i + 1], buf[i])
    }

    /// Number of pixels in `buf` whose red channel exceeds `threshold`,
    /// restricted to rows `rows` and columns `cols`.
    pub fn count_lit(
        &self,
        buf: &[u8],
        rows: std::ops::Range<usize>,
        cols: std::ops::Range<usize>,
        threshold: u8,
    ) -> usize {
        rows.flat_map(|y| cols.clone().map(move |x| (x, y)))
            .filter(|&(x, y)| self.rgb(buf, x, y).0 > threshold)
            .count()
    }
}

/// BGRA8 read-back (row 0 = top) of `backend`'s retained texture — the
/// last presented drawable — via a blit into a CPU-readable texture, since
/// a drawable texture may be GPU-private. `None` when nothing is retained.
pub fn read_texture_bgra(backend: &MetalBackend) -> Option<Vec<u8>> {
    use objc2_metal::MTLBlitCommandEncoder;
    let src = backend.retained_texture()?;
    let (width, height) = (src.width(), src.height());
    // SAFETY: plain descriptor constructor with the drawable's format and
    // non-zero dimensions.
    let desc = unsafe {
        MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
            MTLPixelFormat::BGRA8Unorm,
            width,
            height,
            false,
        )
    };
    desc.setUsage(MTLTextureUsage::ShaderRead);
    let staging = backend.device.newTextureWithDescriptor(&desc)?;
    let cmd_buf = backend.queue.commandBuffer()?;
    let blit = cmd_buf.blitCommandEncoder()?;
    // SAFETY: same size and pixel format; both textures outlive the
    // command buffer, which is waited on below.
    unsafe { blit.copyFromTexture_toTexture(&src, &staging) };
    blit.endEncoding();
    cmd_buf.commit();
    cmd_buf.waitUntilCompleted();

    let mut out = vec![0u8; width * height * 4];
    let region = MTLRegion {
        origin: MTLOrigin { x: 0, y: 0, z: 0 },
        size: MTLSize {
            width,
            height,
            depth: 1,
        },
    };
    // SAFETY: `out` holds exactly `width * height` BGRA8 pixels with a
    // `width * 4` stride matching `region`; the blit has completed.
    unsafe {
        staging.getBytes_bytesPerRow_fromRegion_mipmapLevel(
            NonNull::new(out.as_mut_ptr() as *mut c_void).expect("non-null buffer"),
            width * 4,
            region,
            0,
        );
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metal_required_only_for_exact_one() {
        assert!(metal_required(Some("1")));
        assert!(!metal_required(Some("0")));
        assert!(!metal_required(Some("")));
        assert!(!metal_required(None));
    }

    #[test]
    #[should_panic(expected = "Metal device required")]
    fn missing_device_fails_when_required() {
        on_missing_metal(true, "probe", "no Metal device available");
    }

    #[test]
    fn missing_device_skips_when_not_required() {
        on_missing_metal(false, "probe", "no Metal device available");
    }
}
