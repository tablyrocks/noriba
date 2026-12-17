//! Offscreen rendering target used by pixel snapshot tests and tools.
//!
//! Modelled on the standalone target bitmap that `device_smoke.rs`
//! already creates: a D2D bitmap with `D2D1_BITMAP_OPTIONS_TARGET` that
//! the shared device context can be pointed at, plus a CPU-readable
//! staging bitmap to copy the result into.

use super::recovery::lost_or_hr;
use crate::RenderError;
use crate::device::GraphicsDevice;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_CPU_READ,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_MAP_OPTIONS_READ, ID2D1Bitmap1,
    ID2D1DeviceContext,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

pub(crate) struct OffscreenTarget {
    pub(crate) target: ID2D1Bitmap1,
    staging: ID2D1Bitmap1,
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// DPI in D2D units (96.0 = 100%). Applied to the shared device
    /// context inside `draw`, mirroring what `RenderSurface` does for
    /// the real swap-chain target.
    dpi: f32,
}

fn props(dpi: f32, options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: dpi,
        dpiY: dpi,
        bitmapOptions: options,
        colorContext: std::mem::ManuallyDrop::new(None),
    }
}

impl OffscreenTarget {
    /// `dpi_scale` of 1.0 means a 96-DPI bitmap, i.e. one DIP == one
    /// physical pixel. `width` / `height` are always PHYSICAL pixels —
    /// the bitmap's own size never changes with DPI, only how many DIPs
    /// it represents does. Fallible so a bitmap-creation failure surfaces
    /// as a `RenderError` instead of a panic.
    pub(crate) fn try_new(
        device: &GraphicsDevice,
        width: u32,
        height: u32,
        dpi_scale: f32,
    ) -> Result<Self, RenderError> {
        let size = D2D_SIZE_U { width, height };
        let dpi = 96.0 * dpi_scale;
        // SAFETY: `ctx` is the device's own D2D context, valid for the
        // device's lifetime; `CreateBitmap` is a plain COM call with a
        // well-formed properties struct.
        unsafe {
            let ctx = device.context();
            let target = ctx
                .CreateBitmap(size, None, 0, &props(dpi, D2D1_BITMAP_OPTIONS_TARGET))
                .map_err(|e| lost_or_hr("CreateBitmap target", e))?;
            let staging = ctx
                .CreateBitmap(
                    size,
                    None,
                    0,
                    &props(
                        dpi,
                        D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    ),
                )
                .map_err(|e| lost_or_hr("CreateBitmap staging", e))?;
            Ok(Self {
                target,
                staging,
                width,
                height,
                dpi,
            })
        }
    }

    /// Point the shared context at this bitmap and run `f` between
    /// BeginDraw and EndDraw.
    ///
    /// `SetDpi` is not optional: Direct2D does not adopt a target
    /// bitmap's DPI on `SetTarget`, so without this the context would
    /// draw at 96 DPI no matter what the bitmap says. `RenderSurface`
    /// does the same thing for the real swap-chain target. The context
    /// is shared and outlives this target, so the DPI is put back to 96
    /// afterwards. A lost device surfaces as `RenderError::DeviceLost`
    /// (the context is still detached and its DPI restored).
    fn draw<F: FnOnce(&ID2D1DeviceContext)>(
        &self,
        device: &GraphicsDevice,
        f: F,
    ) -> Result<(), RenderError> {
        // SAFETY: BeginDraw/EndDraw are correctly paired around `f`, and
        // `f` only receives `ctx` for the duration of this block.
        unsafe {
            let ctx = device.context();
            ctx.SetTarget(&self.target);
            ctx.SetDpi(self.dpi, self.dpi);
            ctx.BeginDraw();
            f(ctx);
            let end = ctx.EndDraw(None, None);
            ctx.SetTarget(None);
            ctx.SetDpi(96.0, 96.0);
            end.map_err(|e| lost_or_hr("EndDraw", e))
        }
    }

    /// Same as `draw`, returning the wall time from just before
    /// `BeginDraw` to just after `EndDraw` (readback excluded, spec §5.5).
    pub(crate) fn draw_timed<F: FnOnce(&ID2D1DeviceContext)>(
        &self,
        device: &GraphicsDevice,
        f: F,
    ) -> Result<std::time::Duration, RenderError> {
        let start = std::time::Instant::now();
        self.draw(device, f)?;
        Ok(start.elapsed())
    }

    /// Copy the target into the staging bitmap and read it back as
    /// BGRA bytes, row-major, tightly packed to `width * 4`.
    ///
    /// `D2D1_MAPPED_RECT::pitch` is the row stride in BYTES and is not
    /// necessarily `width * 4`, so the source is walked a `pitch` at a
    /// time while the returned buffer stays tightly packed.
    pub(crate) fn try_read_back(&self) -> Result<Vec<u8>, RenderError> {
        let hr = lost_or_hr;
        // SAFETY: `mapped.bits` is valid for `mapped.pitch * height` bytes
        // for the duration of the Map/Unmap pair below, and each row read
        // (`width * 4` bytes) fits within one `pitch`-sized row.
        unsafe {
            self.staging
                .CopyFromBitmap(None, &self.target, None)
                .map_err(|e| hr("CopyFromBitmap", e))?;
            // `windows` 0.62 returns the mapped rect rather than filling an
            // out-parameter the way the raw C signature does.
            let mapped = self
                .staging
                .Map(D2D1_MAP_OPTIONS_READ)
                .map_err(|e| hr("Map", e))?;
            let mut out = Vec::with_capacity((self.width * self.height * 4) as usize);
            for y in 0..self.height {
                let row = mapped.bits.add((y * mapped.pitch) as usize);
                out.extend_from_slice(std::slice::from_raw_parts(row, (self.width * 4) as usize));
            }
            self.staging.Unmap().map_err(|e| hr("Unmap", e))?;
            Ok(out)
        }
    }
}
