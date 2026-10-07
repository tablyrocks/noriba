use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    ID2D1Bitmap1,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_DEBUG, DXGI_CREATE_FACTORY_FLAGS, DXGI_PRESENT,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2,
    IDXGISurface, IDXGISwapChain1,
};
use windows::core::Interface;

use crate::RenderError;
use crate::device::GraphicsDevice;

fn hr<E: std::fmt::Display>(msg: &str, e: E) -> RenderError {
    RenderError::Hr(format!("{msg}: {e}"))
}

/// Target-bitmap properties at a given DPI scale.
///
/// One helper rather than a literal at each call site: the create path
/// and the resize path both build these, and the resize path runs
/// synchronously from inside `on_dpi_changed` (via `set_client_size` →
/// WM_SIZE). Fixing only the create path would therefore revert the
/// bitmap to 96 DPI on the very first DPI change, silently.
fn bitmap_props(dpi_scale: f32) -> D2D1_BITMAP_PROPERTIES1 {
    let dpi = 96.0 * dpi_scale.max(0.1);
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: dpi,
        dpiY: dpi,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        colorContext: std::mem::ManuallyDrop::new(None),
    }
}

pub(crate) struct RenderSurface {
    swapchain: IDXGISwapChain1,
    target_bitmap: ID2D1Bitmap1,
    dcomp_device: IDCompositionDevice,
    /// `Some` for a window's own surface; an overlay child has none (the
    /// window's single target belongs to its parent).
    _dcomp_target: Option<IDCompositionTarget>,
    dcomp_visual: IDCompositionVisual,
    /// The visual this child was added to (removed again on drop).
    parent_visual: Option<IDCompositionVisual>,
    size: (u32, u32),
    /// DPI scale the target bitmap was built at (1.0 == 96 DPI). Held as
    /// a field so `resize` cannot lose it — the bitmap is recreated on
    /// every WM_SIZE and would otherwise fall back to whatever literal
    /// the resize path happened to carry.
    dpi_scale: f32,
}

impl RenderSurface {
    pub(crate) fn new(
        device: &GraphicsDevice,
        hwnd: HWND,
        width: u32,
        height: u32,
        dpi_scale: f32,
    ) -> Result<Self, RenderError> {
        unsafe {
            let swapchain = Self::create_composition_swapchain(device, width, height)?;
            let dxgi_device: IDXGIDevice = device
                .d3d_device
                .cast()
                .map_err(|e| hr("cast IDXGIDevice", e))?;

            let dcomp_device: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device)
                .map_err(|e| hr("DCompositionCreateDevice", e))?;
            let dcomp_target = dcomp_device
                .CreateTargetForHwnd(hwnd, true)
                .map_err(|e| hr("CreateTargetForHwnd", e))?;
            let dcomp_visual = dcomp_device
                .CreateVisual()
                .map_err(|e| hr("CreateVisual", e))?;
            dcomp_visual
                .SetContent(&swapchain)
                .map_err(|e| hr("SetContent", e))?;
            dcomp_target
                .SetRoot(&dcomp_visual)
                .map_err(|e| hr("SetRoot", e))?;
            dcomp_device.Commit().map_err(|e| hr("Commit", e))?;

            let dpi_scale = dpi_scale.max(0.1);
            let target_bitmap = Self::create_target_bitmap(device, &swapchain, dpi_scale)?;

            Ok(Self {
                swapchain,
                target_bitmap,
                dcomp_device,
                _dcomp_target: Some(dcomp_target),
                dcomp_visual,
                parent_visual: None,
                size: (width, height),
                dpi_scale,
            })
        }
    }

    fn create_composition_swapchain(
        device: &GraphicsDevice,
        width: u32,
        height: u32,
    ) -> Result<IDXGISwapChain1, RenderError> {
        unsafe {
            let dxgi_device: IDXGIDevice = device
                .d3d_device
                .cast()
                .map_err(|e| hr("cast IDXGIDevice", e))?;
            let factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))
                .map_err(|e| hr("CreateDXGIFactory2", e))?;
            let _ = DXGI_CREATE_FACTORY_DEBUG; // silence unused import in release mode

            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: width,
                Height: height,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: 0,
            };
            factory
                .CreateSwapChainForComposition(&dxgi_device, &desc, None)
                .map_err(|e| hr("CreateSwapChainForComposition", e))
        }
    }

    /// A swap chain shown as the topmost child of `composition.root` (an
    /// overlay above the window content and any other child, e.g. a WebView
    /// visual).
    pub(crate) fn new_child(
        device: &GraphicsDevice,
        composition: &crate::d2d::Composition,
        width: u32,
        height: u32,
        dpi_scale: f32,
    ) -> Result<Self, RenderError> {
        unsafe {
            let swapchain = Self::create_composition_swapchain(device, width, height)?;
            let visual = composition
                .device
                .CreateVisual()
                .map_err(|e| hr("CreateVisual", e))?;
            visual
                .SetContent(&swapchain)
                .map_err(|e| hr("SetContent", e))?;
            // Everything that can fail comes before `AddVisual`, so a failure
            // never leaves an orphan visual in the tree.
            let dpi_scale = dpi_scale.max(0.1);
            let target_bitmap = Self::create_target_bitmap(device, &swapchain, dpi_scale)?;
            // insertAbove = true with no reference: on top of every child.
            composition
                .root
                .AddVisual(&visual, true, None::<&IDCompositionVisual>)
                .map_err(|e| hr("AddVisual", e))?;
            if let Err(e) = composition.device.Commit() {
                let _ = composition.root.RemoveVisual(&visual);
                return Err(hr("Commit", e));
            }
            Ok(Self {
                swapchain,
                target_bitmap,
                dcomp_device: composition.device.clone(),
                _dcomp_target: None,
                dcomp_visual: visual,
                parent_visual: Some(composition.root.clone()),
                size: (width, height),
                dpi_scale,
            })
        }
    }

    /// The DirectComposition device and this surface's own visual (the root
    /// visual for a window surface).
    pub(crate) fn composition(&self) -> crate::d2d::Composition {
        crate::d2d::Composition {
            device: self.dcomp_device.clone(),
            root: self.dcomp_visual.clone(),
        }
    }

    pub(crate) fn commit(&self) -> Result<(), RenderError> {
        unsafe { self.dcomp_device.Commit() }.map_err(|e| hr("Commit", e))
    }

    /// Create the target bitmap for the current back buffer, attach it to
    /// the device context, **and set that context's DPI**. The last part
    /// is a side effect the name does not promise, and is deliberate: this
    /// is the only place `RenderSurface` calls `SetTarget`, and `new`,
    /// `resize` and `set_dpi` all route through it, which makes it the one
    /// choke point where the context's DPI can be kept correct.
    unsafe fn create_target_bitmap(
        device: &GraphicsDevice,
        swapchain: &IDXGISwapChain1,
        dpi_scale: f32,
    ) -> Result<ID2D1Bitmap1, RenderError> {
        unsafe {
            let surface: IDXGISurface = swapchain.GetBuffer(0).map_err(|e| hr("GetBuffer", e))?;
            let props = bitmap_props(dpi_scale);
            let bitmap = device
                .d2d_context
                .CreateBitmapFromDxgiSurface(&surface, Some(&props))
                .map_err(|e| hr("CreateBitmapFromDxgiSurface", e))?;
            device.d2d_context.SetTarget(&bitmap);
            // Direct2D does NOT read the DPI off the target bitmap:
            // `SetTarget` leaves the context's own DPI untouched. Measured
            // on a fresh device — with a 144-DPI target bound, the context
            // still reports `GetDpi() == 96` and `GetSize()` in 1:1 pixels,
            // so every draw would land at 100% scale. The context's DPI is
            // the only thing that scales drawing, so it is set here, at the
            // single place that owns the target: `new`, `resize` and
            // `set_dpi` all route through this function.
            let dpi = 96.0 * dpi_scale.max(0.1);
            device.d2d_context.SetDpi(dpi, dpi);
            Ok(bitmap)
        }
    }

    /// Present the back buffer. `D2dBackend` counts successful presents
    /// (`D2dBackend::present_count`); this type keeps no counter of its own.
    pub(crate) fn present(&self) -> Result<(), RenderError> {
        unsafe {
            self.swapchain
                .Present(1, DXGI_PRESENT(0))
                .ok()
                .map_err(|e| hr("Present", e))?;
        }
        Ok(())
    }

    pub(crate) fn resize(
        &mut self,
        device: &GraphicsDevice,
        width: u32,
        height: u32,
    ) -> Result<(), RenderError> {
        unsafe {
            // Detach the current bitmap from the context and release it so the
            // swap chain buffer it wraps is no longer referenced when
            // ResizeBuffers runs.
            device.d2d_context.SetTarget(None);
            // Replace target_bitmap with a valid throw-away bitmap (matching
            // the swap-chain pixel format) so the old ID2D1Bitmap1 is dropped
            // *before* we ask DXGI to resize its buffers.
            let props = bitmap_props(self.dpi_scale);
            let placeholder = device
                .d2d_context
                .CreateBitmap(
                    D2D_SIZE_U {
                        width: 1,
                        height: 1,
                    },
                    None,
                    0,
                    &props,
                )
                .map_err(|e| hr("temp CreateBitmap", e))?;
            drop(std::mem::replace(&mut self.target_bitmap, placeholder));

            self.swapchain
                .ResizeBuffers(
                    0,
                    width,
                    height,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )
                .map_err(|e| hr("ResizeBuffers", e))?;
            self.target_bitmap =
                Self::create_target_bitmap(device, &self.swapchain, self.dpi_scale)?;
            self.size = (width, height);
        }
        Ok(())
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Adopt a new DPI scale. The swap-chain buffers are unaffected —
    /// they are always physical pixels — only the target bitmap's DPI
    /// and the context's DPI change, which is what turns D2D's
    /// coordinate space into DIPs at the new scale.
    ///
    /// The `SetTarget` cycle below does NOT disturb the text pipeline:
    /// measured across a detach and re-attach, the context keeps
    /// `antialias=1` (CLEARTYPE), `geometry=1` (RGB) and `mode=5`
    /// (NATURAL_SYMMETRIC), plus its gamma / contrast / cleartype level.
    /// That is why `apply_text_rendering_params` does not need
    /// re-applying here even though the old `rebuild_text_engine_for_dpi`
    /// used to do so.
    pub(crate) fn set_dpi(
        &mut self,
        device: &GraphicsDevice,
        dpi_scale: f32,
    ) -> Result<(), RenderError> {
        let clamped = dpi_scale.max(0.1);
        if (clamped - self.dpi_scale).abs() < f32::EPSILON {
            return Ok(());
        }
        // No pre-detach here: `create_target_bitmap` already does
        // `SetTarget(&new_bitmap)` unconditionally on success, so the old
        // target only needs to go away once the new one exists to replace
        // it. Detaching first (`SetTarget(None)`) before creating the
        // replacement would leave the context targetless — and therefore
        // unable to draw at all — for the rest of the session if
        // `create_target_bitmap` then failed, since nothing re-attaches
        // the old bitmap on that path. Leaving the old target bound until
        // the new one is ready means a failure here is a no-op: the
        // surface stays exactly as paintable as it was before the call.
        let new_bitmap = unsafe { Self::create_target_bitmap(device, &self.swapchain, clamped) }?;
        self.target_bitmap = new_bitmap;
        // Only commit the new scale once the bitmap that backs it exists,
        // so a failed call above never leaves `dpi_scale` describing a
        // bitmap that was never created.
        self.dpi_scale = clamped;
        Ok(())
    }

    pub(crate) fn dpi_scale(&self) -> f32 {
        self.dpi_scale
    }

    /// Re-attach this surface's target bitmap and DPI to the shared
    /// context after something else (an offscreen snapshot) retargeted it.
    pub(crate) fn rebind(&self, device: &GraphicsDevice) {
        let dpi = 96.0 * self.dpi_scale;
        unsafe {
            // SAFETY: target_bitmap belongs to device's context.
            device.d2d_context.SetTarget(&self.target_bitmap);
            device.d2d_context.SetDpi(dpi, dpi);
        }
    }
}

impl Drop for RenderSurface {
    fn drop(&mut self) {
        if let Some(parent) = &self.parent_visual {
            // SAFETY: both visuals belong to `dcomp_device`; failures are
            // ignored (nothing useful to do while dropping).
            unsafe {
                let _ = parent.RemoveVisual(&self.dcomp_visual);
                let _ = self.dcomp_device.Commit();
            }
        }
    }
}
