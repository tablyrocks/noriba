//! `D2dBackend` / `D2dFrame`: the Direct2D implementation of
//! `RenderBackend` / `RenderFrame` / `ShadowFactory` (spec §5.1–§5.3).
//!
//! The backend owns the `GraphicsDevice`, either a swap-chain
//! `RenderSurface` or an `OffscreenTarget`, the font loader, the shadow
//! store and the brush cache. `begin_frame` split-borrows those fields
//! into a `D2dFrame<'_>` whose `D2dCanvas` holds the context / fonts /
//! shadows / brushes by reference, so a frame keeps the whole backend
//! mutably borrowed and `create_shadow` cannot run mid-frame (compile
//! time, no runtime check).

use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HWND};
use windows::Win32::Graphics::Direct2D::{D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE, ID2D1DeviceContext};
use windows::Win32::Graphics::DirectComposition::{IDCompositionDevice, IDCompositionVisual};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_PIXEL_GEOMETRY_RGB, DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC, IDWriteFactory,
};
use windows::Win32::Graphics::Dxgi::DXGI_ERROR_DEVICE_RESET;

use super::bake::BakeContext;
use super::canvas::{BrushCache, D2dCanvas};
use super::fonts::DWriteFontLoader;
use super::glyph_cache::D2dGlyphCache;
use super::layer_cache::{LayerAccess, LayerStore};
use super::offscreen::OffscreenTarget;
use super::recovery::{Recovery, lost_or_hr};
use super::shadow::ShadowStore;
use crate::device::{DeviceFactories, DeviceKind, GraphicsDevice};
use crate::swapchain::RenderSurface;
use crate::{
    Canvas, FontLoader, Rect, RenderBackend, RenderError, RenderFrame, ShadowFactory, ShadowId,
    ShadowSpec,
};

fn hr<E: std::fmt::Display>(msg: &str, e: E) -> RenderError {
    RenderError::Hr(format!("{msg}: {e}"))
}

/// Marks the device lost when `e` is a `DeviceLost` (the first reason is
/// kept), and hands `e` back so a caller can `map_err` or return it.
fn note_loss(recovery: &mut Recovery, e: RenderError) -> RenderError {
    if let RenderError::DeviceLost(reason) = &e
        && recovery.lost.is_none()
    {
        tracing::warn!(reason = %reason, "graphics device lost");
        recovery.lost = Some(reason.clone());
    }
    e
}

/// Pin the D2D context's text pipeline to ClearType + subpixel RGB +
/// `NATURAL_SYMMETRIC` rendering, keeping the per-user gamma / contrast /
/// cleartype-level values the system already carries. Called once per
/// context: the main one when `D2dBackend` is constructed and each
/// `BakeContext` when it is created; a DPI change does not rebuild a
/// context or its text pipeline, so it never needs reapplying.
///
/// The premultiplied DirectComposition swap chain makes Direct2D fall back
/// to grayscale text even though ClearType is requested (verified
/// 2026-10-17, spec §0); glyph bitmaps are baked with the same params.
///
/// SAFETY: `ctx` and `factory` must remain valid for the duration of this
/// call. All DirectWrite / Direct2D calls it wraps are FFI and are marked
/// unsafe individually.
pub(super) fn apply_text_rendering_params(
    ctx: &ID2D1DeviceContext,
    factory: &IDWriteFactory,
) -> Result<(), RenderError> {
    // SAFETY: plain COM calls on live `ctx` / `factory` handles (see the
    // doc comment); no pointers outlive the block.
    unsafe {
        ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
        let defaults = factory
            .CreateRenderingParams()
            .map_err(|e| hr("CreateRenderingParams", e))?;
        let custom = factory
            .CreateCustomRenderingParams(
                defaults.GetGamma(),
                defaults.GetEnhancedContrast(),
                defaults.GetClearTypeLevel(),
                DWRITE_PIXEL_GEOMETRY_RGB,
                DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
            )
            .map_err(|e| hr("CreateCustomRenderingParams", e))?;
        // ID2D1RenderTarget::SetTextRenderingParams returns void — nothing
        // to bubble up. The Result-returning variant lives on ID2D1CommandSink,
        // which we do not use.
        ctx.SetTextRenderingParams(&custom);
    }
    Ok(())
}

/// Number of timed draws `render_offscreen` runs (median reported), the
/// same count the Task 1–3 snapshot harness uses.
const OFFSCREEN_RUNS: usize = 20;

enum Target {
    Surface(RenderSurface),
    Offscreen {
        target: OffscreenTarget,
        /// Scale applied to the context by the last `begin_frame` /
        /// `set_dpi` (the bitmap itself is always physical pixels).
        dpi_scale: f32,
    },
}

/// The window's DirectComposition device and root visual, for platform
/// code that adds its own child visuals (the viewer WebView).
#[derive(Clone)]
pub struct Composition {
    pub device: IDCompositionDevice,
    pub root: IDCompositionVisual,
}

/// Direct2D render backend (swap chain or offscreen bitmap).
pub struct D2dBackend {
    // Declared before `device` so the resources it created drop first.
    brushes: BrushCache,
    glyphs: D2dGlyphCache,
    /// Rasterizes glyphs for `glyphs` (never used for anything else, so a
    /// glyph bake never nests inside another bake on this context).
    glyph_bake: BakeContext,
    /// Layers cached by `Canvas::draw_cached_layer`.
    layers: LayerStore,
    /// Bakes `layers` only (Ruling R2), so the glyph bakes a layer's
    /// content triggers run on `glyph_bake`, never nested on this context.
    layer_bake: BakeContext,
    shadows: ShadowStore,
    target: Target,
    fonts: Rc<DWriteFontLoader>,
    present_count: AtomicU64,
    /// Device-loss state (spec §5.2 / §5.3).
    recovery: Recovery,
    device: GraphicsDevice,
    /// Device independent; declared after `device` so it drops last.
    factories: DeviceFactories,
}

impl D2dBackend {
    /// Swap-chain backend presenting to `hwnd` through DirectComposition.
    pub fn new(
        hwnd: HWND,
        width_px: u32,
        height_px: u32,
        dpi_scale: f32,
    ) -> Result<Self, RenderError> {
        let factories = DeviceFactories::new()?;
        let device = GraphicsDevice::new(&factories, DeviceKind::Hardware)?;
        let surface = RenderSurface::new(&device, hwnd, width_px, height_px, dpi_scale)?;
        Self::finish(factories, device, Target::Surface(surface))
    }

    /// Swap-chain backend presenting to `hwnd` through DirectComposition,
    /// sharing an existing DirectWrite font loader.
    pub fn new_with_fonts(
        hwnd: HWND,
        width_px: u32,
        height_px: u32,
        dpi_scale: f32,
        fonts: Rc<DWriteFontLoader>,
    ) -> Result<Self, RenderError> {
        let factories = DeviceFactories::new()?;
        let device = GraphicsDevice::new(&factories, DeviceKind::Hardware)?;
        let surface = RenderSurface::new(&device, hwnd, width_px, height_px, dpi_scale)?;
        Self::finish_with_fonts(factories, device, Target::Surface(surface), fonts)
    }

    /// Offscreen backend drawing into a CPU-readable bitmap (tests and
    /// pixel snapshots). Never presents; read pixels with `read_back`.
    pub fn new_offscreen(
        width_px: u32,
        height_px: u32,
        dpi_scale: f32,
    ) -> Result<Self, RenderError> {
        Self::new_offscreen_with_kind(width_px, height_px, dpi_scale, DeviceKind::Hardware)
    }

    /// `new_offscreen` on a chosen D3D driver (tests).
    #[doc(hidden)]
    pub fn new_offscreen_with_kind(
        width_px: u32,
        height_px: u32,
        dpi_scale: f32,
        kind: DeviceKind,
    ) -> Result<Self, RenderError> {
        let factories = DeviceFactories::new()?;
        let device = GraphicsDevice::new(&factories, kind)?;
        let target = OffscreenTarget::try_new(&device, width_px, height_px, dpi_scale)?;
        Self::finish(factories, device, Target::Offscreen { target, dpi_scale })
    }

    /// `Ok` while the D3D device is healthy (tests).
    #[doc(hidden)]
    pub fn test_device_removed_reason(&self) -> Result<(), RenderError> {
        self.device
            .removed_reason()
            .map_err(|e| lost_or_hr("GetDeviceRemovedReason", e))
    }

    /// The driver the current device runs on (tests).
    #[doc(hidden)]
    pub fn test_device_kind(&self) -> DeviceKind {
        self.device.kind
    }

    /// The window's DirectComposition device and root visual (`None` for an
    /// offscreen backend).
    pub fn composition(&self) -> Option<Composition> {
        match &self.target {
            Target::Surface(s) => Some(s.composition()),
            Target::Offscreen { .. } => None,
        }
    }

    fn finish(
        factories: DeviceFactories,
        device: GraphicsDevice,
        target: Target,
    ) -> Result<Self, RenderError> {
        let fonts = DWriteFontLoader::new(factories.dwrite_factory())
            .map_err(|e| RenderError::Init(format!("DWriteFontLoader: {e}")))?;
        Self::finish_with_fonts(factories, device, target, Rc::new(fonts))
    }

    fn finish_with_fonts(
        factories: DeviceFactories,
        device: GraphicsDevice,
        target: Target,
        fonts: Rc<DWriteFontLoader>,
    ) -> Result<Self, RenderError> {
        apply_text_rendering_params(device.context(), factories.dwrite_factory())?;
        let glyph_bake = BakeContext::new(&device, &factories)?;
        let layer_bake = BakeContext::new(&device, &factories)?;
        Ok(Self {
            brushes: BrushCache::default(),
            glyphs: D2dGlyphCache::new(),
            glyph_bake,
            layers: LayerStore::default(),
            layer_bake,
            shadows: ShadowStore::default(),
            target,
            fonts,
            present_count: AtomicU64::new(0),
            recovery: Recovery::default(),
            device,
            factories,
        })
    }

    /// Return a clone of the DirectWrite font loader `Rc`.
    pub fn dwrite_font_loader(&self) -> Rc<DWriteFontLoader> {
        self.fonts.clone()
    }

    /// Target size in physical pixels.
    pub fn size(&self) -> (u32, u32) {
        match &self.target {
            Target::Surface(s) => s.size(),
            Target::Offscreen { target, .. } => (target.width, target.height),
        }
    }

    pub fn dpi_scale(&self) -> f32 {
        match &self.target {
            Target::Surface(s) => s.dpi_scale(),
            Target::Offscreen { dpi_scale, .. } => *dpi_scale,
        }
    }

    /// Adopt a new DPI scale outside a frame (no-op when unchanged).
    ///
    /// A device loss does not fail the call: the new scale is recorded, the
    /// device is rebuilt at once (target bitmap at the new scale), and
    /// `DeviceLost` is returned only when that rebuild fails (the next
    /// `begin_frame` retries it).
    pub fn set_dpi(&mut self, scale: f32) -> Result<(), RenderError> {
        match &mut self.target {
            Target::Surface(s) => {
                if self.recovery.lost.is_some() {
                    // The swap chain is dead: no bitmap call on it.
                    s.adopt_dpi(scale);
                } else {
                    match s.set_dpi(&self.device, scale) {
                        Ok(()) => return Ok(()),
                        Err(e @ RenderError::DeviceLost(_)) => {
                            note_loss(&mut self.recovery, e);
                            s.adopt_dpi(scale);
                        }
                        Err(e) => return Err(e),
                    }
                }
            }
            Target::Offscreen { dpi_scale, .. } => {
                *dpi_scale = scale;
                return Ok(());
            }
        }
        self.ensure_device(false)
    }

    /// Drops every cached glyph bitmap (call when the terminal font or
    /// font size changes; other changes are part of the cache key).
    pub fn clear_glyph_cache(&mut self) {
        self.glyphs.clear();
    }

    /// Re-bakes every shadow into its own id on the current device (tests).
    #[doc(hidden)]
    pub fn test_rebake_shadows(&mut self) -> Result<(), RenderError> {
        self.shadows.rebake_all(&self.device)
    }

    /// Drops every device-bound cache resource, as a device rebuild does
    /// (tests). Glyphs, layers and brushes are re-baked lazily on next use;
    /// shadows keep their specs and ids but draw nothing until
    /// `test_rebake_shadows` / `ShadowStore::rebake_all`.
    #[doc(hidden)]
    pub fn test_drop_device_resources(&mut self) {
        self.drop_device_resources();
    }

    /// Makes the next `begin_frame` see `DXGI_ERROR_DEVICE_RESET`, so it
    /// rebuilds the device (tests).
    #[doc(hidden)]
    pub fn test_simulate_device_loss(&mut self) {
        self.recovery.simulate_loss = true;
    }

    /// Makes the next `n` device creations (of any kind) fail with
    /// `RenderError::DeviceLost` (tests).
    #[doc(hidden)]
    pub fn test_fail_next_device_creations(&mut self, n: u32) {
        self.recovery.fail_creations = n;
    }

    /// Makes the next rebuild fail after its new device was created (at the
    /// shadow re-bake step), so the caches are dropped but nothing is
    /// installed (tests).
    #[doc(hidden)]
    pub fn test_fail_next_rebuild_step(&mut self) {
        self.recovery.fail_rebuild_step = true;
    }

    /// Moves the clock the WARP / hardware retry policy reads forward by
    /// `by` (tests).
    #[doc(hidden)]
    pub fn test_advance_clock(&mut self, by: Duration) {
        self.recovery.clock_offset += by;
    }

    /// Makes the next `end_frame` act as if `EndDraw` returned
    /// `D2DERR_RECREATE_TARGET` (tests).
    #[doc(hidden)]
    pub fn test_fail_next_end_draw(&mut self) {
        self.recovery.fail_end_draw = true;
    }

    /// How many times the device has been rebuilt; 0 for the device the
    /// backend started with. Callers that hold device-bound resources of
    /// their own compare it to know when to recreate them.
    pub fn device_generation(&self) -> u64 {
        self.recovery.generation
    }

    /// Drops every device-bound cache resource: glyph / layer bitmaps and
    /// brushes (re-baked lazily) and shadow bitmaps (re-baked by
    /// `ShadowStore::rebake_all`; ids and specs are kept).
    fn drop_device_resources(&mut self) {
        self.brushes.drop_device_resources();
        self.glyphs.drop_device_resources();
        self.layers.drop_device_resources();
        self.shadows.drop_device_resources();
    }

    /// Notices a lost device and rebuilds it. Does nothing while the device
    /// is healthy (one cheap `GetDeviceRemovedReason` per call) except that,
    /// on WARP, it tries the hardware driver again once 60 s have passed
    /// since the last hardware attempt. On failure the backend stays lost
    /// and the next call tries again; the driver is hardware for the first
    /// five attempts and WARP from the sixth. The WARP-to-hardware retry
    /// runs only when `allow_hardware_retry` (from `begin_frame`, never from
    /// `resize` / `set_dpi` / `render_offscreen`); if it fails after creating
    /// the hardware device, the backend is lost and this same call rebuilds
    /// it on WARP, so no frame runs on dropped resources.
    fn ensure_device(&mut self, allow_hardware_retry: bool) -> Result<(), RenderError> {
        if self.recovery.lost.is_none() {
            let code = if std::mem::take(&mut self.recovery.simulate_loss) {
                Some(DXGI_ERROR_DEVICE_RESET)
            } else {
                self.device.removed_reason().err().map(|e| e.code())
            };
            if let Some(code) = code {
                let reason = format!("GetDeviceRemovedReason: 0x{:08X}", code.0 as u32);
                tracing::warn!(hresult = %format_args!("0x{:08X}", code.0 as u32), at = "begin_frame", "graphics device lost");
                self.recovery.lost = Some(reason);
            }
        }
        if self.recovery.lost.is_none() && allow_hardware_retry {
            self.retry_hardware_from_warp();
        }
        let Some(reason) = self.recovery.lost.clone() else {
            return Ok(());
        };
        let now = self.recovery.now();
        let kind = self.recovery.next_kind(now);
        // Logged once per switch, not on every failed WARP attempt.
        if kind == DeviceKind::Warp
            && self.device.kind != DeviceKind::Warp
            && self.recovery.warp_failures == 0
        {
            tracing::warn!(
                failures = self.recovery.hardware_failures,
                "switching the graphics device to WARP"
            );
        }
        self.rebuild_device(kind, None)
            .map_err(|e| RenderError::DeviceLost(format!("{reason}; rebuild failed: {e}")))
    }

    /// While running on WARP with a healthy device: once 60 s have passed
    /// since the last hardware attempt, create a hardware device first and
    /// only if that works move everything onto it. A failure leaves the
    /// working WARP device (and its resources) untouched.
    fn retry_hardware_from_warp(&mut self) {
        if self.device.kind != DeviceKind::Warp {
            return;
        }
        let now = self.recovery.now();
        if !self.recovery.hardware_retry_due(now) {
            return;
        }
        self.recovery.last_hardware_try = Some(now);
        match self.create_device(DeviceKind::Hardware) {
            Ok(device) => {
                // On a failed rebuild `rebuild_device` marks the backend lost,
                // so the next frame recovers (on WARP again, if need be).
                let _ = self.rebuild_device(DeviceKind::Hardware, Some(device));
            }
            Err(e) => {
                self.recovery.note_result(DeviceKind::Hardware, false);
                tracing::warn!(error = %e, "hardware device retry from WARP failed; staying on WARP");
            }
        }
    }

    /// Creates a device of `kind` (the test injection of a failed creation
    /// applies here).
    fn create_device(&mut self, kind: DeviceKind) -> Result<GraphicsDevice, RenderError> {
        if self.recovery.fail_creations > 0 {
            self.recovery.fail_creations -= 1;
            return Err(RenderError::DeviceLost(
                "injected device creation failure".into(),
            ));
        }
        GraphicsDevice::new(&self.factories, kind)
    }

    /// Replaces the lost device with a new one of `kind` (created here, or
    /// the `ready` one the caller already made) and re-creates everything
    /// bound to it: text params, both bake contexts, the target bitmap and
    /// the shadow bitmaps. The new device is installed only after every step
    /// succeeded. A failed attempt leaves the device-bound cache resources
    /// dropped (including shadow bitmaps partly baked on the discarded new
    /// device), the old device, bake contexts and target in place, and
    /// `lost` set, for the next `ensure_device` to retry.
    fn rebuild_device(
        &mut self,
        kind: DeviceKind,
        ready: Option<GraphicsDevice>,
    ) -> Result<(), RenderError> {
        let started = Instant::now();
        let was_warp = self.device.kind == DeviceKind::Warp;
        let result = self.try_rebuild_device(kind, ready);
        self.recovery.note_result(kind, result.is_ok());
        match &result {
            Ok(()) => {
                if was_warp && kind == DeviceKind::Hardware {
                    tracing::info!("graphics device is back on hardware");
                }
                tracing::info!(
                    elapsed_ms = started.elapsed().as_millis() as u64,
                    ?kind,
                    "graphics device rebuilt"
                );
            }
            Err(e) => {
                // `rebake_all` may have left bitmaps of the discarded new
                // device in the shadow store; drop them so the failed state
                // is uniform and that device is released.
                self.drop_device_resources();
                // A rebuild that began on a healthy device (the hardware
                // retry from WARP) has just dropped its caches: mark it lost
                // so the next frame rebuilds them.
                self.recovery
                    .lost
                    .get_or_insert_with(|| format!("rebuild failed: {e}"));
                tracing::warn!(
                    error = %e,
                    hardware_failures = self.recovery.hardware_failures,
                    warp_failures = self.recovery.warp_failures,
                    ?kind,
                    "graphics device rebuild failed"
                );
            }
        }
        result
    }

    fn try_rebuild_device(
        &mut self,
        kind: DeviceKind,
        ready: Option<GraphicsDevice>,
    ) -> Result<(), RenderError> {
        self.drop_device_resources();
        let device = match ready {
            Some(device) => device,
            None => self.create_device(kind)?,
        };
        apply_text_rendering_params(device.context(), self.factories.dwrite_factory())?;
        let glyph_bake = BakeContext::new(&device, &self.factories)?;
        let layer_bake = BakeContext::new(&device, &self.factories)?;
        if std::mem::take(&mut self.recovery.fail_rebuild_step) {
            return Err(RenderError::DeviceLost(
                "injected rebuild step failure".into(),
            ));
        }
        self.shadows.rebake_all(&device)?;
        // The target swap is the last fallible step and the only one that
        // mutates live state, so it runs after `rebake_all`: a failure above
        // leaves the target untouched. An offscreen target is assigned only on
        // success. If the surface rebuild fails, its own fields still hold the
        // old swap chain (the visual may already show the new one), and `lost`
        // stays set, so no frame is drawn or presented until the next attempt
        // rebuilds the surface again.
        match &mut self.target {
            Target::Surface(s) => s.rebuild(&device)?,
            Target::Offscreen { target, dpi_scale } => {
                *target =
                    OffscreenTarget::try_new(&device, target.width, target.height, *dpi_scale)?;
            }
        }
        self.device = device;
        self.glyph_bake = glyph_bake;
        self.layer_bake = layer_bake;
        self.recovery.generation += 1;
        self.recovery.lost = None;
        Ok(())
    }

    /// Number of glyph bitmaps baked so far (tests).
    #[doc(hidden)]
    pub fn glyph_bake_count(&self) -> u64 {
        self.glyphs.bake_count()
    }

    /// Number of cached layers baked so far (tests).
    #[doc(hidden)]
    pub fn layer_bake_count(&self) -> u64 {
        self.layers.bake_count()
    }

    /// Number of successful swap-chain `Present`s (always 0 offscreen).
    pub fn present_count(&self) -> u64 {
        self.present_count.load(Ordering::Relaxed)
    }

    /// BGRA pixels of the offscreen target, row-major, `width * 4` stride.
    /// Errors on a swap-chain backend.
    pub fn read_back(&self) -> Result<Vec<u8>, RenderError> {
        match &self.target {
            Target::Offscreen { target, .. } => target.try_read_back(),
            Target::Surface(_) => Err(RenderError::Init(
                "read_back is only available on an offscreen backend".into(),
            )),
        }
    }

    /// Draws `f` into a temporary `width_px × height_px` offscreen bitmap
    /// at `scale` — 20 timed BeginDraw..EndDraw runs through the same
    /// `D2dCanvas` machinery, no Present — and returns the last run's
    /// pixels plus the median draw time. The context's target and DPI are
    /// restored afterwards (swap chain via `RenderSurface::rebind`,
    /// offscreen via its own bitmap), including when a run records a
    /// deferred canvas error, which is then returned.
    pub fn render_offscreen(
        &mut self,
        width_px: u32,
        height_px: u32,
        scale: f32,
        mut f: impl FnMut(&mut dyn Canvas),
    ) -> Result<(Vec<u8>, Duration), RenderError> {
        self.ensure_device(false)?;
        let Self {
            brushes,
            glyphs,
            glyph_bake,
            layers,
            layer_bake,
            shadows,
            target,
            fonts,
            device,
            recovery,
            ..
        } = self;
        let temp = OffscreenTarget::try_new(device, width_px, height_px, scale)
            .map_err(|e| note_loss(recovery, e))?;
        let mut samples = Vec::with_capacity(OFFSCREEN_RUNS);
        let mut error: Option<String> = None;
        let mut lost_in_draw = None;
        for _ in 0..OFFSCREEN_RUNS {
            let timed = temp.draw_timed(device, |ctx| {
                let mut canvas = D2dCanvas::new(
                    ctx,
                    fonts,
                    shadows,
                    &mut *brushes,
                    &mut *glyphs,
                    glyph_bake,
                    scale,
                )
                .with_layers(LayerAccess {
                    store: &mut *layers,
                    bake: layer_bake,
                });
                f(&mut canvas);
                let leftover = canvas.unwind_clips();
                if leftover > 0 {
                    tracing::warn!(leftover, "render_offscreen: unwound unbalanced clips");
                }
                if let Some(e) = canvas.take_error() {
                    error.get_or_insert(e);
                }
                // Each run is one frame for the layer store.
                canvas.end_layer_frame();
            });
            match timed {
                Ok(d) => samples.push(d),
                Err(e) => {
                    lost_in_draw = Some(e);
                    break;
                }
            }
        }
        let pixels = if lost_in_draw.is_none() {
            temp.try_read_back()
        } else {
            Ok(Vec::new())
        };

        match target {
            Target::Surface(s) => s.rebind(device),
            Target::Offscreen { target, dpi_scale } => {
                let dpi = 96.0 * *dpi_scale;
                // SAFETY: the bitmap belongs to this device's context.
                unsafe {
                    device.context().SetTarget(&target.target);
                    device.context().SetDpi(dpi, dpi);
                }
            }
        }

        if let Some(e) = lost_in_draw {
            return Err(note_loss(recovery, e));
        }
        if let Some(e) = error {
            return Err(RenderError::Hr(e));
        }
        let pixels = pixels.map_err(|e| note_loss(recovery, e))?;
        Ok((pixels, crate::snapshot::median(&mut samples)))
    }
}

impl ShadowFactory for D2dBackend {
    fn create_shadow(&mut self, spec: &ShadowSpec) -> Result<ShadowId, RenderError> {
        if self.recovery.lost.is_some() {
            // The device is gone: record the spec only; the next successful
            // rebuild bakes it (`rebake_all`).
            return Ok(self.shadows.record(spec));
        }
        match self.shadows.create(&self.device, spec) {
            Err(e @ RenderError::DeviceLost(_)) => {
                note_loss(&mut self.recovery, e);
                Ok(self.shadows.record(spec))
            }
            other => other,
        }
    }
}

impl RenderBackend for D2dBackend {
    type Frame<'a> = D2dFrame<'a>;

    fn device_generation(&self) -> u64 {
        D2dBackend::device_generation(self)
    }

    fn begin_frame(&mut self, scale: f32) -> Result<D2dFrame<'_>, RenderError> {
        self.ensure_device(true)?;
        let Self {
            brushes,
            glyphs,
            glyph_bake,
            layers,
            layer_bake,
            shadows,
            target,
            fonts,
            present_count,
            device,
            factories: _,
            recovery,
        } = self;
        let surface: Option<&RenderSurface> = match target {
            Target::Surface(s) => {
                // No-ops when the scale is unchanged, so a repeated scale
                // never rebuilds the target bitmap.
                s.set_dpi(device, scale)
                    .map_err(|e| note_loss(recovery, e))?;
                Some(s)
            }
            Target::Offscreen { target, dpi_scale } => {
                let dpi = 96.0 * scale;
                // SAFETY: the bitmap belongs to this device's context,
                // which is not inside BeginDraw here.
                unsafe {
                    device.context().SetTarget(&target.target);
                    device.context().SetDpi(dpi, dpi);
                }
                *dpi_scale = scale;
                None
            }
        };
        let ctx = device.context();
        // SAFETY: paired with EndDraw by `D2dFrame::end_frame` or its Drop.
        unsafe { ctx.BeginDraw() };
        Ok(D2dFrame {
            canvas: D2dCanvas::new(ctx, fonts, shadows, brushes, glyphs, glyph_bake, scale)
                .with_layers(LayerAccess {
                    store: layers,
                    bake: layer_bake,
                }),
            surface,
            present_count,
            recovery,
            ended: false,
        })
    }

    /// Direct2D ignores `dirty` and draws the full frame (spec §5.2, D11):
    /// flip-sequential back buffers hold N-frames-old content, so a
    /// partial redraw would expose stale pixels.
    fn begin_partial_frame(
        &mut self,
        scale: f32,
        _dirty: Rect,
    ) -> Result<D2dFrame<'_>, RenderError> {
        self.begin_frame(scale)
    }

    /// A device loss does not fail the call: the new size is recorded, the
    /// device is rebuilt at once (swap chain at the new size), and
    /// `DeviceLost` is returned only when that rebuild fails (the next
    /// `begin_frame` retries it).
    fn resize(&mut self, width_px: u32, height_px: u32) -> Result<(), RenderError> {
        match &mut self.target {
            Target::Surface(s) => {
                if self.recovery.lost.is_some() {
                    // The swap chain is dead: no ResizeBuffers on it.
                    s.adopt_size(width_px, height_px);
                } else {
                    match s.resize(&self.device, width_px, height_px) {
                        Ok(()) => return Ok(()),
                        Err(e @ RenderError::DeviceLost(_)) => {
                            note_loss(&mut self.recovery, e);
                            s.adopt_size(width_px, height_px);
                        }
                        Err(e) => return Err(e),
                    }
                }
                self.ensure_device(false)
            }
            Target::Offscreen { target, dpi_scale } => {
                if self.recovery.lost.is_none() {
                    match OffscreenTarget::try_new(&self.device, width_px, height_px, *dpi_scale) {
                        Ok(t) => {
                            *target = t;
                            return Ok(());
                        }
                        Err(e @ RenderError::DeviceLost(_)) => {
                            note_loss(&mut self.recovery, e);
                        }
                        Err(e) => return Err(e),
                    }
                }
                // Rebuild on a new device (at the old size), then create the
                // target at the requested size on it.
                self.ensure_device(false)?;
                if let Target::Offscreen { target, dpi_scale } = &mut self.target {
                    *target =
                        OffscreenTarget::try_new(&self.device, width_px, height_px, *dpi_scale)
                            .map_err(|e| note_loss(&mut self.recovery, e))?;
                }
                Ok(())
            }
        }
    }

    fn font_loader(&self) -> Rc<dyn FontLoader> {
        self.fonts.clone()
    }

    fn caches_layers(&self) -> bool {
        self.layers.caches()
    }
}

/// One Direct2D frame. `end_frame` unwinds leftover clips, ends the draw
/// session and presents (swap chain only); dropping without `end_frame`
/// unwinds and ends the draw session without presenting, so an early
/// return can never leave the context stuck in its drawing state.
pub struct D2dFrame<'a> {
    canvas: D2dCanvas<'a>,
    /// `None` for an offscreen backend (nothing to present).
    surface: Option<&'a RenderSurface>,
    present_count: &'a AtomicU64,
    /// Marked lost when `EndDraw` or `Present` reports a device loss.
    recovery: &'a mut Recovery,
    /// Set by `end_frame` so the following `Drop` does not end the draw
    /// session a second time.
    ended: bool,
}

impl D2dFrame<'_> {
    /// Unwinds leftover clips and issues `EndDraw`.
    fn end_draw(&mut self, inject_loss: bool) -> Result<(), RenderError> {
        let leftover = self.canvas.unwind_clips();
        if leftover > 0 {
            tracing::warn!(leftover, "frame ended with unbalanced push_clip; unwound");
        }
        // SAFETY: paired with the BeginDraw issued by `begin_frame`.
        let end = unsafe { self.canvas.context().EndDraw(None, None) };
        // The injected loss still ends the draw session above, so the context
        // is never left inside BeginDraw.
        let end = match end {
            Ok(()) if inject_loss => Err(windows::core::Error::from(D2DERR_RECREATE_TARGET)),
            other => other,
        };
        end.map_err(|e| lost_or_hr("EndDraw", e))
    }

    /// `end_frame` body; a loss it reports is recorded by the caller.
    fn finish(&mut self) -> Result<(), RenderError> {
        let inject = std::mem::take(&mut self.recovery.fail_end_draw);
        let end = self.end_draw(inject);
        self.canvas.end_layer_frame();
        end?;
        // D18: a deferred canvas error means this frame is not presented.
        if let Some(e) = self.canvas.take_error() {
            return Err(RenderError::Hr(e));
        }
        if let Some(surface) = self.surface {
            surface.present()?;
            self.present_count.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    }
}

impl RenderFrame for D2dFrame<'_> {
    fn canvas(&mut self) -> &mut dyn Canvas {
        &mut self.canvas
    }

    fn end_frame(mut self) -> Result<(), RenderError> {
        self.ended = true;
        self.finish().map_err(|e| note_loss(self.recovery, e))
    }
}

impl Drop for D2dFrame<'_> {
    fn drop(&mut self) {
        if self.ended {
            return;
        }
        // Best effort: the caller is bailing out, so a second error has
        // nowhere useful to go. What matters is leaving the drawing state.
        if let Err(e) = self.end_draw(false) {
            tracing::warn!(error = %e, "EndDraw failed while dropping an unended frame");
        }
    }
}
