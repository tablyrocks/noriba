//! Baked drop-shadow store behind `ShadowFactory` / `Canvas::draw_shadow`
//! (spec §5.3, D12).
//!
//! The bake and draw code is a verbatim copy of `noriba-gallery`'s
//! `ElevationShadow` (`new_baked` / `draw`) with only the colour source
//! changed to `ShadowLayerSpec::color`, so a shadow drawn through the
//! `Canvas` is pixel-identical to one drawn through the gallery primitive.
//! Bakes are deduped by the bit pattern of every `f32` in the spec: the
//! bake is pinned to 96 DPI, so the same spec always produces the same
//! bitmap and re-baking on a DPI change can safely return the existing id.

use std::collections::HashMap;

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

use super::recovery::lost_or_hr;
use crate::device::GraphicsDevice;
use crate::{Bounds, RenderError, ShadowId, ShadowLayerSpec, ShadowSpec};

/// A single baked shadow layer: the blurred bitmap plus the geometry
/// `draw` needs to stretch it behind a target rect.
pub(crate) struct BakedLayer {
    bitmap: ID2D1Bitmap,
    source_size: (f32, f32),
    edge_margin: f32,
    offset_x: f32,
    offset_y: f32,
}

#[derive(Default)]
pub(crate) struct ShadowStore {
    /// Same index = same `ShadowId` as `specs`. An empty entry is a shadow
    /// with no bake (dropped with its device, or not re-baked yet); drawing
    /// it paints nothing.
    bakes: Vec<Vec<BakedLayer>>,
    /// What each id was created from, so a new device can re-bake every id
    /// that was already handed out.
    specs: Vec<ShadowSpec>,
    index: HashMap<Vec<u32>, ShadowId>,
}

impl ShadowStore {
    /// Must not be called between `BeginDraw` and `EndDraw` on `device`'s
    /// context — the bake retargets it (guaranteed by `RenderBackend`'s
    /// borrow shape: a frame holds `&mut D2dBackend`).
    pub(crate) fn create(
        &mut self,
        device: &GraphicsDevice,
        spec: &ShadowSpec,
    ) -> Result<ShadowId, RenderError> {
        let key = crate::backend::shadow_spec_key(spec);
        if let Some(id) = self.index.get(&key) {
            return Ok(*id);
        }
        let mut baked = Vec::with_capacity(spec.layers.len());
        for layer in &spec.layers {
            baked.push(bake_layer(device, spec.corner_radius, layer)?);
        }
        Ok(self.push(key, spec, baked))
    }

    /// Records `spec` and returns its id without baking it, for a device
    /// that is lost: the next successful `rebake_all` bakes it, and until
    /// then it draws nothing (like any shadow without a bake).
    pub(crate) fn record(&mut self, spec: &ShadowSpec) -> ShadowId {
        let key = crate::backend::shadow_spec_key(spec);
        if let Some(id) = self.index.get(&key) {
            return *id;
        }
        self.push(key, spec, Vec::new())
    }

    fn push(&mut self, key: Vec<u32>, spec: &ShadowSpec, baked: Vec<BakedLayer>) -> ShadowId {
        let id = ShadowId(self.bakes.len() as u32);
        self.bakes.push(baked);
        self.specs.push(spec.clone());
        self.index.insert(key, id);
        id
    }

    /// Drops every baked bitmap (they belong to a device that is gone) but
    /// keeps the specs and the id index, so every `ShadowId` stays valid.
    pub(crate) fn drop_device_resources(&mut self) {
        for baked in &mut self.bakes {
            baked.clear();
        }
    }

    /// Re-bakes every spec on `device` into the same index, so every
    /// `ShadowId` already handed out keeps drawing the same shadow. On an
    /// error the failed id and every later one are left with no bake and the
    /// error is returned; the caller treats the rebuild as failed and calls
    /// this again later. Same context rule as `create`.
    pub(crate) fn rebake_all(&mut self, device: &GraphicsDevice) -> Result<(), RenderError> {
        let mut failure = None;
        for (baked, spec) in self.bakes.iter_mut().zip(&self.specs) {
            baked.clear();
            if failure.is_some() {
                continue;
            }
            let mut layers = Vec::with_capacity(spec.layers.len());
            for layer in &spec.layers {
                match bake_layer(device, spec.corner_radius, layer) {
                    Ok(l) => layers.push(l),
                    Err(e) => {
                        failure = Some(e);
                        break;
                    }
                }
            }
            if failure.is_none() {
                *baked = layers;
            }
        }
        failure.map_or(Ok(()), Err)
    }

    pub(crate) fn get(&self, id: ShadowId) -> Option<&[BakedLayer]> {
        self.bakes.get(id.0 as usize).map(Vec::as_slice)
    }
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

/// A loss code becomes `DeviceLost` (so `create_shadow` can record the spec
/// for the rebuild), any other failure `Hr`.
fn d2d_err(msg: &str, e: windows::core::Error) -> RenderError {
    lost_or_hr(msg, e)
}

/// Bake one shadow layer into an `ID2D1Bitmap` (copied from
/// `noriba-gallery`'s `elevation_shadow.rs::bake_layer`).
///
/// D2D Effects are only available on a real `ID2D1DeviceContext`, so the
/// *shared* context is retargeted to scratch `ID2D1Bitmap1`s (rounded
/// rect → `CLSID_D2D1GaussianBlur` → second bitmap) and its original
/// target and DPI are restored afterwards, success or failure.
fn bake_layer(
    device: &GraphicsDevice,
    corner_radius: f32,
    layer: &ShadowLayerSpec,
) -> Result<BakedLayer, RenderError> {
    let margin = (layer.blur_radius + layer.spread.abs() + 2.0).ceil();
    let side = (corner_radius * 2.0 + margin * 2.0 + 4.0).max(margin * 2.0 + 4.0);
    let side_px = side.ceil() as u32;

    let ctx = device.context();
    // Captured *before* any SetTarget below so we can put the context
    // back exactly as bake_layer found it, success or failure.
    // SAFETY: plain COM getter on the device's own context.
    let saved_target = unsafe { ctx.GetTarget() };
    // The scratch bitmaps below are allocated in *physical pixels*
    // (`side_px`) while the shape is drawn in DIP coordinates, so the
    // bake only lines up while the context sits at 96 DPI. `SetTarget`
    // never touches the context's DPI, so pin it to 96 here and restore
    // the DPI actually found afterwards.
    // SAFETY: `GetDpi` writes two f32 out-params owned by this frame.
    let saved_dpi = unsafe {
        let mut dpi_x = 0.0f32;
        let mut dpi_y = 0.0f32;
        ctx.GetDpi(&mut dpi_x, &mut dpi_y);
        (dpi_x, dpi_y)
    };
    // SAFETY: plain COM setter on the device's own context.
    unsafe { ctx.SetDpi(96.0, 96.0) };

    // SAFETY: every BeginDraw below is paired with an EndDraw before the
    // next SetTarget, and all resources are created on `ctx`'s device.
    let result: Result<BakedLayer, RenderError> = (|| unsafe {
        let (size, props) = target_bitmap_props(side_px);

        // Step 1: draw the shape (solid rounded rect) into a fresh bitmap.
        let shape_bmp: ID2D1Bitmap1 = ctx
            .CreateBitmap(size, None, 0, &props)
            .map_err(|e| d2d_err("CreateBitmap shape", e))?;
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
            .CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: layer.color.r,
                    g: layer.color.g,
                    b: layer.color.b,
                    a: layer.color.a,
                },
                None,
            )
            .map_err(|e| d2d_err("bake brush", e))?;
        ctx.BeginDraw();
        ctx.Clear(Some(&D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }));
        ctx.FillRoundedRectangle(&rounded, &brush);
        ctx.EndDraw(None, None)
            .map_err(|e| d2d_err("bake EndDraw shape", e))?;

        // Step 2: blur the shape bitmap into a second fresh bitmap.
        let effect: ID2D1Effect = ctx
            .CreateEffect(&CLSID_D2D1GaussianBlur)
            .map_err(|e| d2d_err("CreateEffect gauss", e))?;
        effect.SetInput(0, &shape_bmp, true);
        // Standard deviation ~= blur_radius / 2 in CSS terms.
        let std_dev: f32 = (layer.blur_radius / 2.0).max(0.5);
        effect
            .SetValue(
                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &std_dev.to_le_bytes(),
            )
            .map_err(|e| d2d_err("SetValue blur std dev", e))?;

        // `DrawImage` only accepts an `ID2D1Image`; resolve the effect to
        // its output image first.
        let effect_output = effect.GetOutput().map_err(|e| d2d_err("GetOutput", e))?;

        let blurred_bmp: ID2D1Bitmap1 = ctx
            .CreateBitmap(size, None, 0, &props)
            .map_err(|e| d2d_err("CreateBitmap blurred", e))?;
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
            .map_err(|e| d2d_err("bake EndDraw blurred", e))?;

        let bitmap: ID2D1Bitmap = blurred_bmp
            .cast()
            .map_err(|e| d2d_err("cast blurred bitmap", e))?;

        Ok(BakedLayer {
            bitmap,
            source_size: (side, side),
            edge_margin: margin + corner_radius,
            offset_x: layer.offset.x,
            offset_y: layer.offset.y,
        })
    })();

    // Always restore the context's original target and DPI, baking
    // succeeded or not.
    // SAFETY: restores state captured above on the same context.
    unsafe {
        match &saved_target {
            Ok(previous) => ctx.SetTarget(previous),
            Err(_) => ctx.SetTarget(None::<&ID2D1Image>),
        }
        ctx.SetDpi(saved_dpi.0, saved_dpi.1);
    }

    result
}

/// Draw every baked layer behind `bounds` as a stretched-bake blit
/// (copied from `ElevationShadow::draw`: whole source stretched into the
/// whole destination, offset per layer).
pub(crate) fn draw_layers(ctx: &ID2D1DeviceContext, layers: &[BakedLayer], bounds: Bounds) {
    for layer in layers {
        let m = layer.edge_margin;
        let (sw, sh) = layer.source_size;
        let dst_left = bounds.left + layer.offset_x - m;
        let dst_top = bounds.top + layer.offset_y - m;
        let dst_right = bounds.right + layer.offset_x + m;
        let dst_bottom = bounds.bottom + layer.offset_y + m;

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
        // SAFETY: `layer.bitmap` was created on this context's device and
        // `dst` / `src` outlive the call. The 6-arg
        // `ID2D1DeviceContext::DrawBitmap` (D2D1_INTERPOLATION_MODE) is the
        // one `ElevationShadow::draw` resolves to via Deref.
        unsafe {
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
}
