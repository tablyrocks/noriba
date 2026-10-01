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
use objc2_metal::{
    MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLDevice, MTLOrigin, MTLPixelFormat,
    MTLRegion, MTLSize, MTLTexture, MTLTextureDescriptor, MTLTextureUsage,
};
use objc2_quartz_core::CAMetalLayer;

use super::offscreen::read_bgra;
use super::{GlyphCache, MetalBackend, MetalCanvas};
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

/// An offscreen BGRA8 render target drawn through a real `MetalBackend`
/// (the same `MetalBackend::draw_into_texture` / `open_canvas` set-up as
/// `render_offscreen` and the product frame), used for pixel read-back
/// tests of `MetalCanvas`.
pub struct Offscreen {
    pub backend: MetalBackend,
    pub target: Retained<ProtocolObject<dyn MTLTexture>>,
    /// The backend's shadow store, font loader and glyph cache (shared
    /// handles, so tests can register shadows or inspect the cache).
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
        let backend = metal_backend(test)?;
        let target = backend
            .new_bgra_target(width, height)
            .expect("offscreen target texture");
        Some(Self {
            shadows: backend.shadows.clone(),
            font_loader: backend.font_loader.clone(),
            glyph_cache: backend.glyph_cache.clone(),
            backend,
            target,
            width,
            height,
        })
    }

    /// Clears the target to opaque black, runs `f` on a `MetalCanvas` at
    /// `dpi_scale`, and returns the BGRA read-back (row 0 = top). A
    /// deferred canvas error is ignored, as before (tests read pixels).
    pub fn render(&self, dpi_scale: f32, f: impl FnOnce(&mut MetalCanvas)) -> Vec<u8> {
        let _deferred = self
            .backend
            .draw_into_texture(&self.target, dpi_scale, f)
            .expect("offscreen draw");
        read_bgra(&self.target)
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
