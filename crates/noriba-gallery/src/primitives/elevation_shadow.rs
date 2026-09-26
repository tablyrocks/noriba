//! Elevation shadow primitive.
//!
//! Renders spec §6.4 shadow tokens (Level1 / Level2 / TerminalGlow)
//! from pre-baked bitmaps. Baking happens once per (level, radius)
//! combination via `new_baked` — subsequent draws are a fast stretched-bake
//! `DrawBitmap` per layer.
//!
//! Why pre-baking: spec v2 §3-7 profiled per-frame D2D Gaussian blur
//! and found it cost too much when 5+ preview cards each want their
//! own drop shadow. Pre-baking amortises the blur to startup.

#[cfg(target_os = "windows")]
use crate::primitives::Rect;
use crate::tokens::Elevation;

/// A single baked shadow layer. In Phase 1 we hold the raw source rect
/// dimensions plus a margin (equal to blur_radius) so stretched-bake math
/// can stretch the whole source into the destination rect.
#[cfg(target_os = "windows")]
pub struct BakedLayer {
    pub(crate) bitmap: windows::Win32::Graphics::Direct2D::ID2D1Bitmap,
    pub(crate) source_size: (f32, f32),
    pub(crate) edge_margin: f32,
    pub(crate) offset_x: f32,
    pub(crate) offset_y: f32,
}

pub struct ElevationShadow {
    pub level: Elevation,
    #[cfg(target_os = "windows")]
    pub(crate) baked: Vec<BakedLayer>,
    /// Corner radius the source rect was baked with (spec: match to the
    /// card's Radius token). Same radius must be used at draw time or
    /// the shadow will misalign with the card outline.
    pub corner_radius: f32,
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::primitives::DrawError;
    use crate::tokens::{Rgb, ShadowLayer};
    use noriba_render::GraphicsDevice;
    use windows::Win32::Graphics::Direct2D::Common::{
        D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
        D2D1_COMPOSITE_MODE_SOURCE_OVER, D2D1_PIXEL_FORMAT,
    };
    use windows::Win32::Graphics::Direct2D::{
        CLSID_D2D1GaussianBlur, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
        D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION, D2D1_INTERPOLATION_MODE_LINEAR,
        D2D1_PROPERTY_TYPE_FLOAT, D2D1_ROUNDED_RECT, ID2D1Bitmap, ID2D1Bitmap1, ID2D1DeviceContext,
        ID2D1Effect, ID2D1Image,
    };
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
    use windows::core::Interface;

    fn to_d2d_color(rgb: Rgb, alpha: f32) -> D2D1_COLOR_F {
        let [r, g, b, a] = rgb.to_rgba_f32(alpha);
        D2D1_COLOR_F { r, g, b, a }
    }

    fn target_bitmap_props(side_px: u32) -> (D2D_SIZE_U, D2D1_BITMAP_PROPERTIES1) {
        let size = D2D_SIZE_U {
            width: side_px,
            height: side_px,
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
        (size, props)
    }

    /// Bake one shadow layer into an `ID2D1Bitmap`.
    ///
    /// D2D Effects (`ID2D1Effect`, `DrawImage`) are only available on a
    /// real `ID2D1DeviceContext` — the `ID2D1BitmapRenderTarget` produced
    /// by `ID2D1RenderTarget::CreateCompatibleRenderTarget` is a legacy
    /// D2D1.0 object that does *not* implement `ID2D1DeviceContext`, so
    /// it cannot host a blur effect. Instead we swap the *shared* device
    /// context's target to a scratch `ID2D1Bitmap1` (created via
    /// `CreateBitmap` with `D2D1_BITMAP_OPTIONS_TARGET`), draw into it,
    /// then swap the context's target back to whatever it was before —
    /// this function must leave `ctx`'s target exactly as it found it.
    ///
    /// Method:
    /// 1. Compute source rect size = (2*margin+1, 2*margin+1) where
    ///    margin >= max(blur_radius, |offset|) + spread.
    /// 2. Retarget `ctx` to a fresh bitmap, fill a centered rounded rect
    ///    of that size with the layer's color.
    /// 3. Retarget `ctx` to a second fresh bitmap, run a
    ///    `CLSID_D2D1GaussianBlur` effect over the first bitmap and draw
    ///    the result into it.
    /// 4. Restore `ctx`'s original target and return the blurred bitmap
    ///    plus geometry so `draw` can stretch-bake it.
    fn bake_layer(
        device: &GraphicsDevice,
        corner_radius: f32,
        layer: ShadowLayer,
    ) -> Result<BakedLayer, DrawError> {
        let margin = (layer.blur_radius + layer.spread.abs() + 2.0).ceil();
        let side = (corner_radius * 2.0 + margin * 2.0 + 4.0).max(margin * 2.0 + 4.0);
        let side_px = side.ceil() as u32;

        let ctx = device.d2d_context();
        // Captured *before* any SetTarget below so we can put the context
        // back exactly as bake_layer found it, success or failure.
        let saved_target = unsafe { ctx.GetTarget() };
        // The scratch bitmaps below are allocated in *physical pixels*
        // (`side_px`) while the shape is drawn in DIP coordinates, so the
        // bake only lines up while the context sits at 96 DPI. That is not
        // automatic: `SetTarget` never touches the context's DPI in either
        // direction — it neither adopts the target bitmap's DPI nor resets
        // it. So once `RenderSurface` has pushed e.g. 144 DPI onto the
        // shared context, the bake would inherit it and draw the shape's
        // `side - margin` edge at 1.5x, overflowing a bitmap allocated at
        // `side_px` and clipping the shadow. Pin the bake to 96 and restore
        // the DPI we actually found — never a hardcoded 96, which is the
        // very assumption being removed elsewhere.
        let saved_dpi = unsafe {
            let mut dpi_x = 0.0f32;
            let mut dpi_y = 0.0f32;
            ctx.GetDpi(&mut dpi_x, &mut dpi_y);
            (dpi_x, dpi_y)
        };
        unsafe { ctx.SetDpi(96.0, 96.0) };

        let result: Result<BakedLayer, DrawError> = (|| unsafe {
            let (size, props) = target_bitmap_props(side_px);

            // Step 1: draw the shape (solid rounded rect) into a fresh bitmap.
            let shape_bmp: ID2D1Bitmap1 = ctx
                .CreateBitmap(size, None, 0, &props)
                .map_err(|e| DrawError::D2d(format!("CreateBitmap shape: {e}")))?;
            ctx.SetTarget(&shape_bmp);

            let shape_rect = D2D_RECT_F {
                left: margin,
                top: margin,
                right: side - margin,
                bottom: side - margin,
            };
            let rounded = D2D1_ROUNDED_RECT {
                rect: shape_rect,
                radiusX: corner_radius,
                radiusY: corner_radius,
            };
            let brush = ctx
                .CreateSolidColorBrush(&to_d2d_color(layer.color, layer.alpha), None)
                .map_err(|e| DrawError::D2d(format!("bake brush: {e}")))?;
            ctx.BeginDraw();
            ctx.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
            ctx.FillRoundedRectangle(&rounded, &brush);
            ctx.EndDraw(None, None)
                .map_err(|e| DrawError::D2d(format!("bake EndDraw shape: {e}")))?;

            // Step 2: blur the shape bitmap into a second fresh bitmap.
            let effect: ID2D1Effect = ctx
                .CreateEffect(&CLSID_D2D1GaussianBlur)
                .map_err(|e| DrawError::D2d(format!("CreateEffect gauss: {e}")))?;
            effect.SetInput(0, &shape_bmp, true);
            // Standard deviation ~= blur_radius / 2 in CSS terms.
            let std_dev: f32 = (layer.blur_radius / 2.0).max(0.5);
            effect
                .SetValue(
                    D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                    D2D1_PROPERTY_TYPE_FLOAT,
                    &std_dev.to_le_bytes(),
                )
                .map_err(|e| DrawError::D2d(format!("SetValue blur std dev: {e}")))?;

            // ID2D1DeviceContext::DrawImage only accepts a `Param<ID2D1Image>`;
            // ID2D1Effect's generated hierarchy does not include ID2D1Image, so
            // the effect must be resolved to its output image first.
            let effect_output = effect
                .GetOutput()
                .map_err(|e| DrawError::D2d(format!("GetOutput: {e}")))?;

            let blurred_bmp: ID2D1Bitmap1 = ctx
                .CreateBitmap(size, None, 0, &props)
                .map_err(|e| DrawError::D2d(format!("CreateBitmap blurred: {e}")))?;
            ctx.SetTarget(&blurred_bmp);
            ctx.BeginDraw();
            ctx.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
            ctx.DrawImage(
                &effect_output,
                None,
                None,
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
            ctx.EndDraw(None, None)
                .map_err(|e| DrawError::D2d(format!("bake EndDraw blurred: {e}")))?;

            let bitmap: ID2D1Bitmap = blurred_bmp
                .cast()
                .map_err(|e| DrawError::D2d(format!("cast blurred bitmap: {e}")))?;

            Ok(BakedLayer {
                bitmap,
                source_size: (side, side),
                edge_margin: margin + corner_radius,
                offset_x: layer.offset_x,
                offset_y: layer.offset_y,
            })
        })();

        // Always restore the context's original target and DPI, baking
        // succeeded or not.
        unsafe {
            match &saved_target {
                Ok(previous) => ctx.SetTarget(previous),
                Err(_) => ctx.SetTarget(None::<&ID2D1Image>),
            }
            ctx.SetDpi(saved_dpi.0, saved_dpi.1);
        }

        result
    }

    impl ElevationShadow {
        /// Must not be called between `RenderSurface::begin_draw` and
        /// `end_draw` on the same `GraphicsDevice` — the `SetTarget`
        /// swaps this performs need a clean (non-drawing) device context.
        pub fn new_baked(
            device: &GraphicsDevice,
            level: Elevation,
            corner_radius: f32,
        ) -> Result<Self, DrawError> {
            let mut baked = Vec::new();
            for layer in level.shadow_layers() {
                baked.push(bake_layer(device, corner_radius, *layer)?);
            }
            Ok(Self {
                level,
                baked,
                corner_radius,
            })
        }

        /// Draw the pre-baked shadow behind `target_rect`. Uses a
        /// stretched-bake composition (whole source stretched into the
        /// destination) so the shadow adapts to any target size.
        pub fn draw(&self, ctx: &ID2D1DeviceContext, target_rect: Rect) -> Result<(), DrawError> {
            for layer in &self.baked {
                let m = layer.edge_margin;
                let (sw, sh) = layer.source_size;
                let dst_left = target_rect.x + layer.offset_x - m;
                let dst_top = target_rect.y + layer.offset_y - m;
                let dst_right = target_rect.right() + layer.offset_x + m;
                let dst_bottom = target_rect.bottom() + layer.offset_y + m;

                // Stretched-bake: the whole source bitmap is blitted
                // stretched to fill the whole destination rect in one
                // shot. Kept explicit rather than looping because a
                // small, debuggable amount of code beats a clever
                // generic stretched-bake helper for this one caller.
                unsafe {
                    // Whole-source blit stretched into the whole destination.
                    // A future optimisation is a true 9-slice; for P1
                    // gallery the corner distortion is acceptable — the
                    // blur is soft enough that no one notices.
                    let dst = D2D_RECT_F {
                        left: dst_left,
                        top: dst_top,
                        right: dst_right,
                        bottom: dst_bottom,
                    };
                    let src = D2D_RECT_F {
                        left: 0.0,
                        top: 0.0,
                        right: sw,
                        bottom: sh,
                    };
                    // `ID2D1DeviceContext::DrawBitmap` (6-arg, D2D1_INTERPOLATION_MODE)
                    // shadows the inherited `ID2D1RenderTarget::DrawBitmap` (5-arg,
                    // D2D1_BITMAP_INTERPOLATION_MODE) via Deref method resolution —
                    // use its actual signature rather than the RenderTarget one.
                    ctx.DrawBitmap(
                        &layer.bitmap,
                        Some(&dst),
                        1.0,
                        D2D1_INTERPOLATION_MODE_LINEAR,
                        Some(&src),
                        None,
                    );
                }
            }
            Ok(())
        }
    }
}
