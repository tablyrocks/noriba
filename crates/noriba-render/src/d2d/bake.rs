//! A second Direct2D device context used to rasterize bitmaps (glyphs,
//! cached layers) while the main context is in the middle of a frame.
//!
//! Both contexts live on the same `ID2D1Device`, so a bitmap baked here
//! is a device resource the main context can draw. Each context has its
//! own BeginDraw/EndDraw state: a bake never retargets the main context
//! (unlike `ShadowStore`, which must run outside a frame). One context
//! cannot nest two bakes, so every independent user (glyphs, cached
//! layers) owns its own `BakeContext`; there is no shared or global state.
//! A bake leaves the context outside a draw, without a target and at 96 DPI,
//! also when the draw closure unwinds (#45).

use windows::Win32::Graphics::Direct2D::Common::{
    D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
    ID2D1Bitmap1, ID2D1DeviceContext,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

use super::backend::apply_text_rendering_params;
use crate::RenderError;
use crate::device::{DeviceFactories, GraphicsDevice};

fn hr<E: std::fmt::Display>(msg: &str, e: E) -> RenderError {
    RenderError::Hr(format!("{msg}: {e}"))
}

/// A second ID2D1DeviceContext on the same ID2D1Device. Bitmaps it renders
/// are usable by the main context, and its BeginDraw/EndDraw pair can run
/// while the main context is between its own BeginDraw/EndDraw.
pub(crate) struct BakeContext {
    ctx: ID2D1DeviceContext,
}

impl BakeContext {
    pub(crate) fn new(
        device: &GraphicsDevice,
        factories: &DeviceFactories,
    ) -> Result<Self, RenderError> {
        // SAFETY: plain COM calls on the device's live D2D device; the new
        // context is not inside BeginDraw.
        let ctx = unsafe {
            let ctx = device
                .d2d_device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .map_err(|e| hr("CreateDeviceContext (bake)", e))?;
            // Bitmaps are sized in physical pixels and drawn in DIPs, so
            // the context stays at 96 DPI (SetTarget never changes it)
            // outside a `bake_scaled`.
            ctx.SetDpi(96.0, 96.0);
            ctx
        };
        apply_text_rendering_params(&ctx, factories.dwrite_factory())?;
        Ok(Self { ctx })
    }

    /// Creates a premultiplied BGRA bitmap of `size_px` (TARGET option) at 96 DPI,
    /// clears it to transparent, runs `draw` on this context with the bitmap as
    /// target, ends the draw and returns the bitmap.
    pub(crate) fn bake(
        &self,
        size_px: (u32, u32),
        draw: impl FnOnce(&ID2D1DeviceContext),
    ) -> Result<ID2D1Bitmap1, RenderError> {
        self.bake_scaled(size_px, 1.0, draw)
    }

    /// `bake`, with the context drawing at `dpi_scale` (one DIP is
    /// `dpi_scale` pixels of the bitmap, as on the main context at that
    /// scale) for the duration of `draw`; the context returns to 96 DPI.
    pub(crate) fn bake_scaled(
        &self,
        size_px: (u32, u32),
        dpi_scale: f32,
        draw: impl FnOnce(&ID2D1DeviceContext),
    ) -> Result<ID2D1Bitmap1, RenderError> {
        let dpi = 96.0 * dpi_scale;
        let size = D2D_SIZE_U {
            width: size_px.0,
            height: size_px.1,
        };
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
            colorContext: std::mem::ManuallyDrop::new(None),
        };
        let transparent = D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };
        // SAFETY: BeginDraw is paired with EndDraw before returning, and the
        // target is released afterwards, success or failure; `draw` only
        // receives `ctx` inside that pair.
        unsafe {
            let bitmap = self
                .ctx
                .CreateBitmap(size, None, 0, &props)
                .map_err(|e| hr("CreateBitmap (bake)", e))?;
            self.ctx.SetTarget(&bitmap);
            self.ctx.SetDpi(dpi, dpi);
            self.ctx.BeginDraw();
            // From here the guard ends the draw and releases the target,
            // also when `draw` unwinds (#45).
            let mut open = OpenDraw {
                ctx: &self.ctx,
                ended: false,
            };
            self.ctx.Clear(Some(&transparent));
            draw(&self.ctx);
            let end = open.end();
            drop(open);
            end.map_err(|e| hr("EndDraw (bake)", e))?;
            Ok(bitmap)
        }
    }
}

/// A bake between its `BeginDraw` and the reset of the context. Dropping it
/// ends the draw if `end` has not run (the draw closure unwound, #45) and puts
/// the context back to no target at 96 DPI, so the next bake never nests in a
/// draw that was left open.
struct OpenDraw<'a> {
    ctx: &'a ID2D1DeviceContext,
    ended: bool,
}

impl OpenDraw<'_> {
    /// Ends the draw and returns its result.
    ///
    /// SAFETY: the context is inside the `BeginDraw` this guard was made for.
    unsafe fn end(&mut self) -> windows::core::Result<()> {
        self.ended = true;
        // SAFETY: see the function's contract.
        unsafe { self.ctx.EndDraw(None, None) }
    }
}

impl Drop for OpenDraw<'_> {
    fn drop(&mut self) {
        // SAFETY: plain COM calls on the live bake context; `EndDraw` pairs
        // with the `BeginDraw` this guard was made for when `end` did not run.
        unsafe {
            if !self.ended {
                // The unwind is the error being reported; this result adds nothing.
                let _ = self.ctx.EndDraw(None, None);
            }
            // Do not keep the bitmap bound as this context's target while
            // the main context draws it.
            self.ctx.SetTarget(None);
            self.ctx.SetDpi(96.0, 96.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
    use windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR;

    use super::BakeContext;
    use crate::d2d::offscreen::OffscreenTarget;
    use crate::device::{DeviceFactories, DeviceKind, GraphicsDevice};

    const W: u32 = 64;
    const H: u32 = 32;

    fn color(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
        D2D1_COLOR_F { r, g, b, a }
    }

    fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
        D2D_RECT_F {
            left,
            top,
            right,
            bottom,
        }
    }

    /// BGRA of pixel (x, y) in a tightly packed `W`-wide readback.
    fn px(pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
        let i = ((y * W + x) * 4) as usize;
        [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
    }

    #[test]
    fn bake_inside_an_open_frame_keeps_earlier_draws() {
        let factories = DeviceFactories::new().expect("factories");
        let device = GraphicsDevice::new(&factories, DeviceKind::Hardware).expect("device");
        let bake = BakeContext::new(&device, &factories).expect("bake context");
        let target = OffscreenTarget::try_new(&device, W, H, 1.0).expect("offscreen target");

        let mut bake_result = None;
        // `draw_timed` runs the closure between the main context's
        // BeginDraw and EndDraw (it returns an error if EndDraw fails).
        target
            .draw_timed(&device, |ctx| unsafe {
                ctx.Clear(Some(&color(0.0, 0.0, 0.0, 0.0)));
                let red = ctx
                    .CreateSolidColorBrush(&color(1.0, 0.0, 0.0, 1.0), None)
                    .expect("red brush");
                ctx.FillRectangle(&rect(0.0, 0.0, 32.0, 32.0), &red);

                // Mid-frame bake on the second context.
                let baked = bake.bake((16, 16), |bctx| {
                    let white = bctx
                        .CreateSolidColorBrush(&color(1.0, 1.0, 1.0, 1.0), None)
                        .expect("white brush");
                    bctx.FillRectangle(&rect(0.0, 0.0, 16.0, 16.0), &white);
                });
                if let Ok(bitmap) = &baked {
                    ctx.DrawBitmap(
                        bitmap,
                        Some(&rect(40.0, 8.0, 56.0, 24.0)),
                        1.0,
                        D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                        None,
                        None,
                    );
                }
                bake_result = Some(baked.map(|_| ()));
            })
            .expect("draw");
        bake_result
            .expect("closure ran")
            .expect("bake inside an open frame");

        let pixels = target.try_read_back().expect("read back");
        let red = [0, 0, 255, 255];
        let white = [255, 255, 255, 255];
        let clear = [0, 0, 0, 0];
        for y in 0..H {
            for x in 0..32 {
                assert_eq!(px(&pixels, x, y), red, "left half at ({x}, {y})");
            }
        }
        for y in 8..24 {
            for x in 40..56 {
                assert_eq!(px(&pixels, x, y), white, "baked bitmap at ({x}, {y})");
            }
        }
        // Outside the baked square the right half stays cleared.
        for (x, y) in [(32, 0), (39, 8), (56, 8), (40, 7), (40, 24), (63, 31)] {
            assert_eq!(px(&pixels, x, y), clear, "right half at ({x}, {y})");
        }
    }

    #[test]
    fn a_panic_in_the_draw_closure_leaves_the_context_ready_for_the_next_bake() {
        let factories = DeviceFactories::new().expect("factories");
        let device = GraphicsDevice::new(&factories, DeviceKind::Hardware).expect("device");
        let bake = BakeContext::new(&device, &factories).expect("bake context");

        // The draw closure unwinds in the middle of a scaled bake.
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = bake.bake_scaled((16, 16), 2.0, |_| panic!("the draw closure panics"));
        }));
        assert!(outcome.is_err(), "precondition: the panic propagates");

        // The context is back at 96 DPI with no target bound.
        let (mut dpi_x, mut dpi_y) = (0.0f32, 0.0f32);
        // SAFETY: plain COM getters on the live bake context.
        let target = unsafe {
            bake.ctx.GetDpi(&mut dpi_x, &mut dpi_y);
            bake.ctx.GetTarget()
        };
        assert_eq!((dpi_x, dpi_y), (96.0, 96.0), "the DPI is reset");
        assert!(target.is_err(), "no bitmap stays bound as the target");

        // And the next bake is not nested in a draw that never ended.
        let target = OffscreenTarget::try_new(&device, W, H, 1.0).expect("offscreen target");
        let mut bake_result = None;
        target
            .draw_timed(&device, |ctx| unsafe {
                ctx.Clear(Some(&color(0.0, 0.0, 0.0, 0.0)));
                let baked = bake.bake((16, 16), |bctx| {
                    let white = bctx
                        .CreateSolidColorBrush(&color(1.0, 1.0, 1.0, 1.0), None)
                        .expect("white brush");
                    bctx.FillRectangle(&rect(0.0, 0.0, 16.0, 16.0), &white);
                });
                if let Ok(bitmap) = &baked {
                    ctx.DrawBitmap(
                        bitmap,
                        Some(&rect(40.0, 8.0, 56.0, 24.0)),
                        1.0,
                        D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                        None,
                        None,
                    );
                }
                bake_result = Some(baked.map(|_| ()));
            })
            .expect("draw");
        bake_result
            .expect("closure ran")
            .expect("the bake after the panic");
        let pixels = target.try_read_back().expect("read back");
        for y in 8..24 {
            for x in 40..56 {
                assert_eq!(
                    px(&pixels, x, y),
                    [255, 255, 255, 255],
                    "baked bitmap at ({x}, {y})"
                );
            }
        }
    }
}
