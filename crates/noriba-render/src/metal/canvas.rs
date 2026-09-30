use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_core_foundation::{CFAttributedString, CFDictionary, CFString, CFType, CGFloat};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColor, CGColorSpace, CGContext, CGImageAlphaInfo, CGImageByteOrderInfo,
};
use objc2_core_text::{CTLine, kCTFontAttributeName, kCTForegroundColorAttributeName};
use objc2_metal::{
    MTLDevice, MTLOrigin, MTLPixelFormat, MTLPrimitiveType, MTLRegion, MTLRenderCommandEncoder,
    MTLRenderPipelineState, MTLScissorRect, MTLSize, MTLTexture, MTLTextureDescriptor,
};

use super::{ClipUniform, GlyphCache, GlyphParams, RoundedRectVertex, SolidVertex, TexturedVertex};
use crate::backend::ShadowId;
use crate::canvas::Canvas;
use crate::coretext::CoreTextFontLoader;
use crate::text_api::{FontHandle, FontLoader, HAlign, TextRun, VAlign};
use crate::{Affine, Bounds, ClipShape, Color, GradientStop, Paint, Point};

pub struct MetalCanvas {
    pub encoder: Retained<ProtocolObject<dyn MTLRenderCommandEncoder>>,
    pub solid_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pub textured_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pub rounded_rect_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pub device: Retained<ProtocolObject<dyn MTLDevice>>,
    pub glyph_cache: GlyphCache,
    pub font_loader: Rc<CoreTextFontLoader>,
    pub drawable_width: f32,
    pub drawable_height: f32,
    pub dpi_scale: f32,
    pub transform: Affine,
    pub scissor_stack: Vec<MTLScissorRect>,
    /// Parallel to `scissor_stack`: whether that clip is empty (disjoint
    /// from its parent or entirely off-screen). Metal cannot express an
    /// empty scissor, so an empty clip installs a 1×1 placeholder and every
    /// draw is skipped while it is on top.
    clip_empty_stack: Vec<bool>,
    /// Parallel to `scissor_stack`: the rounded clip in effect at that
    /// depth (a `BottomRounded` push installs its own, any other push
    /// inherits its parent's). The top entry is what fragment buffer 0
    /// holds; with an empty stack it holds [`ClipUniform::DISABLED`].
    rounded_clip_stack: Vec<ClipUniform>,
    /// Bottom entries of the clip stacks installed by [`Self::push_root_clip`],
    /// which `pop_clip` never removes.
    root_clips: usize,
    pub shadow_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pub shadows: super::shadow::ShadowStoreRef,
    /// First deferred op error of the frame, surfaced by `end_frame` (D18).
    pub error: Option<crate::RenderError>,
}

impl MetalCanvas {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        encoder: Retained<ProtocolObject<dyn MTLRenderCommandEncoder>>,
        solid_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
        textured_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
        rounded_rect_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
        device: Retained<ProtocolObject<dyn MTLDevice>>,
        glyph_cache: GlyphCache,
        font_loader: Rc<CoreTextFontLoader>,
        drawable_width: f32,
        drawable_height: f32,
        dpi_scale: f32,
        shadow_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
        shadows: super::shadow::ShadowStoreRef,
    ) -> Self {
        let canvas = Self {
            encoder,
            solid_pipeline,
            textured_pipeline,
            rounded_rect_pipeline,
            device,
            glyph_cache,
            font_loader,
            drawable_width,
            drawable_height,
            dpi_scale,
            transform: Affine::IDENTITY,
            scissor_stack: Vec::new(),
            clip_empty_stack: Vec::new(),
            rounded_clip_stack: Vec::new(),
            root_clips: 0,
            shadow_pipeline,
            shadows,
            error: None,
        };
        // Every fragment shader reads buffer 0, and encoder bindings
        // persist across pipeline switches, so it is bound once here and
        // only rebound when push / pop changes the active rounded clip.
        canvas.bind_clip_uniform(&ClipUniform::DISABLED);
        canvas
    }

    fn active_rounded_clip(&self) -> ClipUniform {
        self.rounded_clip_stack
            .last()
            .copied()
            .unwrap_or(ClipUniform::DISABLED)
    }

    fn bind_clip_uniform(&self, uniform: &ClipUniform) {
        // SAFETY: `uniform` is a live `#[repr(C)]` struct matching the
        // shaders' `ClipUniform` layout (48 bytes, well under the 4 KB
        // `setFragmentBytes` limit); Metal copies the bytes during the
        // call.
        unsafe {
            self.encoder.setFragmentBytes_length_atIndex(
                NonNull::from(uniform).cast::<c_void>(),
                std::mem::size_of::<ClipUniform>(),
                0,
            );
        }
    }

    /// The fragment-shader half of `ClipShape::BottomRounded`: `bounds`
    /// (DIP, under the push-time transform) as physical px, with square
    /// top corners and `radius`-rounded bottom ones. The radius is scaled
    /// by the DPI only; callers push rounded clips under a translation-only
    /// transform.
    fn bottom_rounded_uniform(&self, bounds: Bounds, radius: f32) -> ClipUniform {
        let b = self.transform_bounds(bounds);
        let s = self.dpi_scale;
        let rect = [b.left * s, b.top * s, b.right * s, b.bottom * s];
        let half_min = ((rect[2] - rect[0]).min(rect[3] - rect[1]) * 0.5).max(0.0);
        let r = (radius * s).clamp(0.0, half_min);
        ClipUniform {
            rect,
            radii: [0.0, 0.0, r, r],
            enabled: 1,
            _pad: [0; 3],
        }
    }

    /// Install the partial frame's clip (spec §1-2) as the bottom of the
    /// scissor stack. `pop_clip` never removes it, so every later draw —
    /// `clear` included — stays inside the dirty rect.
    pub fn push_root_clip(&mut self, rect: MTLScissorRect) {
        self.encoder.setScissorRect(rect);
        self.scissor_stack.push(rect);
        self.clip_empty_stack.push(false);
        self.rounded_clip_stack.push(self.active_rounded_clip());
        self.root_clips += 1;
    }

    /// Whether `bounds` (DIP, pre-transform) can touch the current
    /// scissor. A draw entirely outside it is skipped on the CPU so its
    /// vertices are never encoded (spec §1-4).
    pub(super) fn visible(&self, bounds: Bounds) -> bool {
        let Some(scissor) = self.scissor_stack.last() else {
            return true;
        };
        let b = self.transform_bounds(bounds);
        let s = self.dpi_scale;
        let (l, t, r, btm) = (b.left * s, b.top * s, b.right * s, b.bottom * s);
        r > scissor.x as f32
            && btm > scissor.y as f32
            && l < (scissor.x + scissor.width) as f32
            && t < (scissor.y + scissor.height) as f32
    }

    /// Whether the innermost pushed clip is empty.
    pub fn clip_empty(&self) -> bool {
        self.clip_empty_stack.last().copied().unwrap_or(false)
    }

    /// Whether a draw call can produce any pixels.
    pub(super) fn can_draw(&self) -> bool {
        self.drawable_width > 0.0 && self.drawable_height > 0.0 && !self.clip_empty()
    }

    fn apply_transform(&self, x: f32, y: f32) -> (f32, f32) {
        let t = &self.transform;
        (x * t.m11 + y * t.m21 + t.dx, x * t.m12 + y * t.m22 + t.dy)
    }

    /// Axis-aligned bounding box of `bounds` under the current transform
    /// (matching Direct2D, which also clips to the transformed AABB).
    pub(super) fn transform_bounds(&self, bounds: Bounds) -> Bounds {
        let corners = [
            self.apply_transform(bounds.left, bounds.top),
            self.apply_transform(bounds.right, bounds.top),
            self.apply_transform(bounds.left, bounds.bottom),
            self.apply_transform(bounds.right, bounds.bottom),
        ];
        let (mut out_l, mut out_t) = corners[0];
        let (mut out_r, mut out_b) = corners[0];
        for &(x, y) in &corners[1..] {
            out_l = out_l.min(x);
            out_t = out_t.min(y);
            out_r = out_r.max(x);
            out_b = out_b.max(y);
        }
        Bounds::new(out_l, out_t, out_r, out_b)
    }

    pub fn intersect_scissor_rect(a: &MTLScissorRect, b: &MTLScissorRect) -> MTLScissorRect {
        intersect_scissor_rect(a, b)
    }

    pub(super) fn dip_to_ndc(&self, x: f32, y: f32) -> (f32, f32) {
        let (tx, ty) = self.apply_transform(x, y);

        let px_x = tx * self.dpi_scale;
        let px_y = ty * self.dpi_scale;

        let ndc_x = if self.drawable_width > 0.0 {
            (px_x / self.drawable_width) * 2.0 - 1.0
        } else {
            0.0
        };
        let ndc_y = if self.drawable_height > 0.0 {
            1.0 - (px_y / self.drawable_height) * 2.0
        } else {
            0.0
        };

        (ndc_x, ndc_y)
    }

    #[allow(clippy::too_many_arguments)]
    fn rasterize_text(
        &self,
        text: &str,
        font_handle: FontHandle,
        color: Color,
        bounds: Bounds,
        h_align: HAlign,
        v_align: VAlign,
    ) -> Option<Retained<ProtocolObject<dyn MTLTexture>>> {
        let width_dip = (bounds.right - bounds.left).abs();
        let height_dip = (bounds.bottom - bounds.top).abs();
        let width_px = (width_dip * self.dpi_scale).ceil().max(1.0) as usize;
        let height_px = (height_dip * self.dpi_scale).ceil().max(1.0) as usize;

        let fonts = self.font_loader.fonts.borrow();
        let ct_font = fonts.get(font_handle.0 as usize)?;

        let metrics = self.font_loader.metrics(font_handle);

        let cf_str = CFString::from_str(text);
        let cg_color = CGColor::new_srgb(
            color.r as CGFloat,
            color.g as CGFloat,
            color.b as CGFloat,
            color.a as CGFloat,
        );

        // SAFETY: CoreText's attribute-name constants are immutable
        // statics initialized by the framework before any user code runs.
        let keys = [unsafe { kCTFontAttributeName }, unsafe {
            kCTForegroundColorAttributeName
        }];
        let values: [&CFType; 2] = [ct_font.as_ref(), cg_color.as_ref()];
        let dict = CFDictionary::from_slices(&keys, &values);
        // SAFETY: `dict` maps CFString attribute names to a CTFont and a
        // CGColor, the value types CoreText expects for those keys.
        let attr_str =
            unsafe { CFAttributedString::new(None, Some(&cf_str), Some(dict.as_opaque()))? };
        // SAFETY: `attr_str` is a valid attributed string built above.
        let line = unsafe { CTLine::with_attributed_string(&attr_str) };

        // SAFETY: null out-pointers are documented as "not requested".
        let text_width = unsafe {
            line.typographic_bounds(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        } as f32;

        let x_offset = match h_align {
            HAlign::Leading => 0.0,
            HAlign::Center => ((width_dip - text_width) / 2.0).max(0.0),
            HAlign::Trailing => (width_dip - text_width).max(0.0),
        };

        // CoreGraphics' origin is the bottom-left corner, so these are
        // baseline heights above the box's bottom edge.
        let y_offset = match v_align {
            // Hang the line from the top edge: the ascent touches the top.
            VAlign::Top => height_dip - metrics.ascent,
            VAlign::Center => {
                let text_h = metrics.ascent + metrics.descent;
                if height_dip > text_h {
                    (height_dip - (metrics.ascent - metrics.descent)) / 2.0
                } else {
                    metrics.descent
                }
            }
        };

        let mut data = vec![0u8; width_px * height_px * 4];
        let color_space = CGColorSpace::new_device_rgb()?;
        let bitmap_info =
            CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0;
        // SAFETY: `data` is a zeroed `width_px * height_px * 4` byte buffer
        // matching the 8-bit RGBA layout and `width_px * 4` row stride; it
        // is declared before `context`, so it outlives every draw into it.
        let context = unsafe {
            CGBitmapContextCreate(
                data.as_mut_ptr() as *mut c_void,
                width_px,
                height_px,
                8,
                width_px * 4,
                Some(&color_space),
                bitmap_info,
            )?
        };

        CGContext::scale_ctm(
            Some(&context),
            self.dpi_scale as CGFloat,
            self.dpi_scale as CGFloat,
        );
        CGContext::set_text_position(Some(&context), x_offset as CGFloat, y_offset as CGFloat);
        // SAFETY: `line` and `context` are valid CoreText / CoreGraphics
        // objects owned by this function.
        unsafe {
            line.draw(&context);
        }

        // SAFETY: plain descriptor constructor with a valid pixel format
        // and non-zero dimensions.
        let tex_desc = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                MTLPixelFormat::RGBA8Unorm,
                width_px,
                height_px,
                false,
            )
        };
        let texture = self.device.newTextureWithDescriptor(&tex_desc)?;

        let region = MTLRegion {
            origin: MTLOrigin { x: 0, y: 0, z: 0 },
            size: MTLSize {
                width: width_px,
                height: height_px,
                depth: 1,
            },
        };
        // SAFETY: `data` holds exactly `region`'s pixels with a
        // `width_px * 4` row stride, and the pointer is non-null because
        // the buffer has at least one pixel.
        unsafe {
            texture.replaceRegion_mipmapLevel_withBytes_bytesPerRow(
                region,
                0,
                NonNull::new_unchecked(data.as_mut_ptr() as *mut c_void),
                width_px * 4,
            );
        }

        Some(texture)
    }

    fn draw_rounded_rect_impl(
        &mut self,
        bounds: Bounds,
        radius: f32,
        stroke_width: f32,
        paint: &Paint,
        fallback_color: Color,
    ) {
        let width_val = bounds.right - bounds.left;
        let height_val = bounds.bottom - bounds.top;
        if width_val <= 0.0 || height_val <= 0.0 {
            return;
        }

        let cx = (bounds.left + bounds.right) * 0.5;
        let cy = (bounds.top + bounds.bottom) * 0.5;
        let half_w = width_val * 0.5;
        let half_h = height_val * 0.5;
        let r = radius.max(0.0).min(half_w).min(half_h);

        let pad = if stroke_width > 0.0 {
            stroke_width * 0.5 + 1.5
        } else {
            1.5
        };

        let x_min = cx - half_w - pad;
        let x_max = cx + half_w + pad;
        let y_min = cy - half_h - pad;
        let y_max = cy + half_h + pad;

        let (ndc_x0, ndc_y0) = self.dip_to_ndc(x_min, y_min);
        let (ndc_x1, ndc_y1) = self.dip_to_ndc(x_min, y_max);
        let (ndc_x2, ndc_y2) = self.dip_to_ndc(x_max, y_min);
        let (ndc_x3, ndc_y3) = self.dip_to_ndc(x_max, y_max);

        let (color_0, color_1, color_2, grad_stops, grad_points) = match paint {
            Paint::Solid(c) => (
                [c.r, c.g, c.b, c.a],
                [0.0; 4],
                [0.0; 4],
                [0.0, 0.0, 0.0, 0.0],
                [0.0; 4],
            ),
            Paint::LinearGradient { start, end, stops } => {
                let stop0 = stops.first().copied().unwrap_or(GradientStop {
                    offset: 0.0,
                    color: fallback_color,
                });
                let stop1 = stops.get(1).copied().unwrap_or(stop0);
                let stop2 = stops.get(2).copied().unwrap_or(stop1);
                let num_stops = stops.len().min(3) as f32;
                (
                    [stop0.color.r, stop0.color.g, stop0.color.b, stop0.color.a],
                    [stop1.color.r, stop1.color.g, stop1.color.b, stop1.color.a],
                    [stop2.color.r, stop2.color.g, stop2.color.b, stop2.color.a],
                    [stop0.offset, stop1.offset, stop2.offset, num_stops],
                    [start.x, start.y, end.x, end.y],
                )
            }
        };

        let make_vertex =
            |ndc_x: f32, ndc_y: f32, loc_x: f32, loc_y: f32, abs_x: f32, abs_y: f32| {
                RoundedRectVertex {
                    position: [ndc_x, ndc_y],
                    local_pos: [loc_x, loc_y],
                    half_size: [half_w, half_h],
                    radius: r,
                    stroke_width,
                    color_0,
                    color_1,
                    color_2,
                    grad_stops,
                    grad_points,
                    abs_pos: [abs_x, abs_y],
                    _pad: [0.0; 2],
                }
            };

        let vertices = [
            make_vertex(ndc_x0, ndc_y0, -half_w - pad, -half_h - pad, x_min, y_min),
            make_vertex(ndc_x1, ndc_y1, -half_w - pad, half_h + pad, x_min, y_max),
            make_vertex(ndc_x2, ndc_y2, half_w + pad, -half_h - pad, x_max, y_min),
            make_vertex(ndc_x3, ndc_y3, half_w + pad, half_h + pad, x_max, y_max),
        ];

        self.encoder
            .setRenderPipelineState(&self.rounded_rect_pipeline);
        // SAFETY: `vertices` is a live, correctly laid out `#[repr(C)]`
        // array matching the shader's vertex struct; Metal copies the bytes
        // during the call, and the vertex count matches the array length.
        unsafe {
            self.encoder.setVertexBytes_length_atIndex(
                NonNull::new_unchecked(vertices.as_ptr() as *mut c_void),
                std::mem::size_of_val(&vertices),
                0,
            );
            self.encoder.drawPrimitives_vertexStart_vertexCount(
                MTLPrimitiveType::TriangleStrip,
                0,
                4,
            );
        }
    }
}

impl Canvas for MetalCanvas {
    fn clear(&mut self, color: Color) {
        let w_dip = if self.dpi_scale > 0.0 {
            self.drawable_width / self.dpi_scale
        } else {
            self.drawable_width
        };
        let h_dip = if self.dpi_scale > 0.0 {
            self.drawable_height / self.dpi_scale
        } else {
            self.drawable_height
        };
        let old_t = self.transform;
        self.transform = Affine::IDENTITY;
        self.fill_rect(Bounds::new(0.0, 0.0, w_dip, h_dip), color);
        self.transform = old_t;
    }

    fn fill_rect(&mut self, bounds: Bounds, color: Color) {
        if !self.can_draw() || !self.visible(bounds) {
            return;
        }

        let (x0, y0) = self.dip_to_ndc(bounds.left, bounds.top);
        let (x1, y1) = self.dip_to_ndc(bounds.left, bounds.bottom);
        let (x2, y2) = self.dip_to_ndc(bounds.right, bounds.top);
        let (x3, y3) = self.dip_to_ndc(bounds.right, bounds.bottom);

        let vertices = [
            SolidVertex {
                position: [x0, y0],
                _pad: [0.0; 2],
                color: [color.r, color.g, color.b, color.a],
            },
            SolidVertex {
                position: [x1, y1],
                _pad: [0.0; 2],
                color: [color.r, color.g, color.b, color.a],
            },
            SolidVertex {
                position: [x2, y2],
                _pad: [0.0; 2],
                color: [color.r, color.g, color.b, color.a],
            },
            SolidVertex {
                position: [x3, y3],
                _pad: [0.0; 2],
                color: [color.r, color.g, color.b, color.a],
            },
        ];

        self.encoder.setRenderPipelineState(&self.solid_pipeline);
        // SAFETY: `vertices` is a live, correctly laid out `#[repr(C)]`
        // array matching the shader's vertex struct; Metal copies the bytes
        // during the call, and the vertex count matches the array length.
        unsafe {
            self.encoder.setVertexBytes_length_atIndex(
                NonNull::new_unchecked(vertices.as_ptr() as *mut c_void),
                std::mem::size_of_val(&vertices),
                0,
            );
            self.encoder.drawPrimitives_vertexStart_vertexCount(
                MTLPrimitiveType::TriangleStrip,
                0,
                4,
            );
        }
    }

    fn stroke_rect(&mut self, bounds: Bounds, color: Color, width: f32) {
        let w = width.max(1.0);
        let width_val = bounds.right - bounds.left;
        let height_val = bounds.bottom - bounds.top;
        if width_val <= w * 2.0 || height_val <= w * 2.0 {
            self.fill_rect(bounds, color);
            return;
        }
        // Top edge
        self.fill_rect(
            Bounds::new(bounds.left, bounds.top, bounds.right, bounds.top + w),
            color,
        );
        // Bottom edge
        self.fill_rect(
            Bounds::new(bounds.left, bounds.bottom - w, bounds.right, bounds.bottom),
            color,
        );
        // Left edge (excluding corners already drawn)
        self.fill_rect(
            Bounds::new(
                bounds.left,
                bounds.top + w,
                bounds.left + w,
                bounds.bottom - w,
            ),
            color,
        );
        // Right edge (excluding corners already drawn)
        self.fill_rect(
            Bounds::new(
                bounds.right - w,
                bounds.top + w,
                bounds.right,
                bounds.bottom - w,
            ),
            color,
        );
    }

    fn fill_rounded_rect(&mut self, bounds: Bounds, radius: f32, paint: &Paint) {
        if !self.can_draw() || !self.visible(aa_padded(bounds, 0.0)) {
            return;
        }
        self.draw_rounded_rect_impl(bounds, radius, 0.0, paint, Color::TRANSPARENT);
    }

    fn stroke_rounded_rect(&mut self, bounds: Bounds, radius: f32, color: Color, width: f32) {
        if !self.can_draw() || !self.visible(aa_padded(bounds, width.max(1.0) * 0.5)) {
            return;
        }
        self.draw_rounded_rect_impl(bounds, radius, width.max(1.0), &Paint::Solid(color), color);
    }

    fn stroke_arc(
        &mut self,
        center: Point,
        radius: f32,
        start_rad: f32,
        sweep_rad: f32,
        color: Color,
        width: f32,
    ) {
        if !self.can_draw() || radius <= 0.0 {
            return;
        }
        let reach = radius + width.max(1.0);
        let aabb = Bounds::new(
            center.x - reach,
            center.y - reach,
            center.x + reach,
            center.y + reach,
        );
        if !self.visible(aabb) {
            return;
        }

        const SEGMENTS: usize = 24;
        let half_w = width.max(1.0) * 0.5;
        let r_out = radius + half_w;
        let r_in = (radius - half_w).max(0.0);

        let mut vertices = Vec::with_capacity((SEGMENTS + 1) * 2);
        for i in 0..=SEGMENTS {
            let frac = i as f32 / SEGMENTS as f32;
            let theta = start_rad + sweep_rad * frac;
            let (sin_t, cos_t) = theta.sin_cos();

            let x_out = center.x + r_out * cos_t;
            let y_out = center.y + r_out * sin_t;
            let (ndc_x_out, ndc_y_out) = self.dip_to_ndc(x_out, y_out);

            let x_in = center.x + r_in * cos_t;
            let y_in = center.y + r_in * sin_t;
            let (ndc_x_in, ndc_y_in) = self.dip_to_ndc(x_in, y_in);

            vertices.push(SolidVertex {
                position: [ndc_x_out, ndc_y_out],
                _pad: [0.0; 2],
                color: [color.r, color.g, color.b, color.a],
            });
            vertices.push(SolidVertex {
                position: [ndc_x_in, ndc_y_in],
                _pad: [0.0; 2],
                color: [color.r, color.g, color.b, color.a],
            });
        }

        self.encoder.setRenderPipelineState(&self.solid_pipeline);
        // SAFETY: `vertices` is a live, correctly laid out `#[repr(C)]`
        // array matching the shader's vertex struct; Metal copies the bytes
        // during the call, and the vertex count matches the array length.
        unsafe {
            self.encoder.setVertexBytes_length_atIndex(
                NonNull::new_unchecked(vertices.as_ptr() as *mut c_void),
                std::mem::size_of_val(&vertices[..]),
                0,
            );
            self.encoder.drawPrimitives_vertexStart_vertexCount(
                MTLPrimitiveType::TriangleStrip,
                0,
                vertices.len(),
            );
        }
    }

    fn draw_text(&mut self, run: &TextRun<'_>) {
        if run.text.is_empty() || !self.can_draw() || !self.visible(run.bounds) {
            return;
        }

        let width_dip = (run.bounds.right - run.bounds.left).abs();
        let height_dip = (run.bounds.bottom - run.bounds.top).abs();
        if width_dip <= 0.0 || height_dip <= 0.0 {
            return;
        }

        let width_px = (width_dip * self.dpi_scale).ceil().max(1.0) as u32;
        let height_px = (height_dip * self.dpi_scale).ceil().max(1.0) as u32;

        let color_u32 = ((run.color.r.clamp(0.0, 1.0) * 255.0).round() as u32)
            | (((run.color.g.clamp(0.0, 1.0) * 255.0).round() as u32) << 8)
            | (((run.color.b.clamp(0.0, 1.0) * 255.0).round() as u32) << 16)
            | (((run.color.a.clamp(0.0, 1.0) * 255.0).round() as u32) << 24);

        let params = GlyphParams {
            font: run.font,
            color: color_u32,
            width_px,
            height_px,
            dpi_bits: self.dpi_scale.to_bits(),
            h_align: run.h_align,
            v_align: run.v_align,
        };

        let cached = self.glyph_cache.borrow_mut().get(run.text, &params);
        let texture = if let Some(tex) = cached {
            tex
        } else {
            let Some(tex) = self.rasterize_text(
                run.text,
                run.font,
                run.color,
                run.bounds,
                run.h_align,
                run.v_align,
            ) else {
                return;
            };
            self.glyph_cache
                .borrow_mut()
                .insert(run.text, params, tex.clone());
            tex
        };

        let (x0, y0) = self.dip_to_ndc(run.bounds.left, run.bounds.top);
        let (x1, y1) = self.dip_to_ndc(run.bounds.left, run.bounds.bottom);
        let (x2, y2) = self.dip_to_ndc(run.bounds.right, run.bounds.top);
        let (x3, y3) = self.dip_to_ndc(run.bounds.right, run.bounds.bottom);

        let vertices = [
            TexturedVertex {
                position: [x0, y0],
                uv: [0.0, 0.0],
            },
            TexturedVertex {
                position: [x1, y1],
                uv: [0.0, 1.0],
            },
            TexturedVertex {
                position: [x2, y2],
                uv: [1.0, 0.0],
            },
            TexturedVertex {
                position: [x3, y3],
                uv: [1.0, 1.0],
            },
        ];

        self.encoder.setRenderPipelineState(&self.textured_pipeline);
        // SAFETY: `vertices` is a live, correctly laid out `#[repr(C)]`
        // array (and `texture` a live texture) matching the shader's vertex struct; Metal copies the bytes
        // during the call, and the vertex count matches the array length.
        unsafe {
            self.encoder.setVertexBytes_length_atIndex(
                NonNull::new_unchecked(vertices.as_ptr() as *mut c_void),
                std::mem::size_of_val(&vertices),
                0,
            );
            self.encoder.setFragmentTexture_atIndex(Some(&texture), 0);
            self.encoder.drawPrimitives_vertexStart_vertexCount(
                MTLPrimitiveType::TriangleStrip,
                0,
                4,
            );
        }
    }

    fn draw_shadow(&mut self, shadow: ShadowId, bounds: Bounds) {
        self.draw_shadow_impl(shadow, bounds);
    }

    fn push_clip(&mut self, clip: ClipShape) {
        // Rounded part: the innermost `BottomRounded` wins. Nesting two
        // rounded clips keeps only the inner one's corners (an
        // approximation; no caller nests them), while the rectangular part
        // below still intersects with every ancestor.
        let parent_rounded = self.active_rounded_clip();
        let rounded = match clip {
            ClipShape::BottomRounded { bounds, radius } => {
                self.bottom_rounded_uniform(bounds, radius)
            }
            ClipShape::Rect { .. } => parent_rounded,
        };
        if rounded != parent_rounded {
            self.bind_clip_uniform(&rounded);
        }
        self.rounded_clip_stack.push(rounded);

        let bounds = self.transform_bounds(clip.bounds());
        let max_w = self.drawable_width.max(0.0).ceil() as usize;
        let max_h = self.drawable_height.max(0.0).ceil() as usize;

        // Physical px, clamped to the drawable. NaN maps to 0 via `max`.
        let px = |v: f32, round: fn(f32) -> f32, max: usize| {
            (round(v * self.dpi_scale).max(0.0) as usize).min(max)
        };
        let left_px = px(bounds.left, f32::floor, max_w);
        let top_px = px(bounds.top, f32::floor, max_h);
        let right_px = px(bounds.right, f32::ceil, max_w);
        let bottom_px = px(bounds.bottom, f32::ceil, max_h);

        let own = (right_px > left_px && bottom_px > top_px).then(|| MTLScissorRect {
            x: left_px,
            y: top_px,
            width: right_px - left_px,
            height: bottom_px - top_px,
        });
        let rect = if self.clip_empty() {
            None
        } else {
            match (own, self.scissor_stack.last()) {
                (Some(own), Some(parent)) => scissor_intersection(parent, &own),
                (own, _) => own,
            }
        };

        let empty = rect.is_none();
        // Metal rejects zero-sized scissors; the placeholder never shows
        // because draws are skipped while an empty clip is on top.
        let rect = rect.unwrap_or(MTLScissorRect {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        });
        self.encoder.setScissorRect(rect);
        self.scissor_stack.push(rect);
        self.clip_empty_stack.push(empty);
    }

    fn pop_clip(&mut self) {
        if self.scissor_stack.len() <= self.root_clips {
            // Unbalanced pop: keep the frame clip (spec §1-2).
            return;
        }
        self.scissor_stack.pop();
        self.clip_empty_stack.pop();
        if let Some(popped) = self.rounded_clip_stack.pop() {
            let restored = self.active_rounded_clip();
            if restored != popped {
                self.bind_clip_uniform(&restored);
            }
        }
        if let Some(prev) = self.scissor_stack.last() {
            self.encoder.setScissorRect(*prev);
        } else {
            let width = (self.drawable_width.max(1.0)).ceil() as usize;
            let height = (self.drawable_height.max(1.0)).ceil() as usize;
            let full_rect = MTLScissorRect {
                x: 0,
                y: 0,
                width,
                height,
            };
            self.encoder.setScissorRect(full_rect);
        }
    }

    fn transform(&self) -> Affine {
        self.transform
    }

    fn set_transform(&mut self, t: Affine) {
        self.transform = t;
    }

    fn dpi_scale(&self) -> f32 {
        self.dpi_scale
    }
}

/// `b` grown by the rounded-rect shader's quad pad (`extra` = half the
/// stroke width, plus the 1.5 DIP anti-aliasing pad rounded up), so
/// culling never drops an edge's soft fringe.
fn aa_padded(b: Bounds, extra: f32) -> Bounds {
    let p = extra + 2.0;
    Bounds::new(b.left - p, b.top - p, b.right + p, b.bottom + p)
}

/// Intersection of two scissor rects, or `None` when they do not overlap.
pub fn scissor_intersection(a: &MTLScissorRect, b: &MTLScissorRect) -> Option<MTLScissorRect> {
    let x_start = a.x.max(b.x);
    let x_end = (a.x + a.width).min(b.x + b.width);
    let y_start = a.y.max(b.y);
    let y_end = (a.y + a.height).min(b.y + b.height);
    (x_end > x_start && y_end > y_start).then(|| MTLScissorRect {
        x: x_start,
        y: y_start,
        width: x_end - x_start,
        height: y_end - y_start,
    })
}

/// Intersection of two scissor rects, clamped to a 1×1 minimum on each
/// axis when they do not overlap. `push_clip` uses
/// [`scissor_intersection`] instead so it can tell an empty clip apart.
pub fn intersect_scissor_rect(a: &MTLScissorRect, b: &MTLScissorRect) -> MTLScissorRect {
    let x_start = a.x.max(b.x);
    let x_end = (a.x + a.width).min(b.x + b.width);
    let y_start = a.y.max(b.y);
    let y_end = (a.y + a.height).min(b.y + b.height);

    let (x, width) = if x_end > x_start {
        (x_start, x_end - x_start)
    } else {
        (x_start, 1)
    };

    let (y, height) = if y_end > y_start {
        (y_start, y_end - y_start)
    } else {
        (y_start, 1)
    };

    MTLScissorRect {
        x,
        y,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metal::test_support::Offscreen;
    use crate::text_api::{HAlign, TextRun, VAlign};

    fn run(text: &str, font: FontHandle, bounds: Bounds, h_align: HAlign) -> TextRun<'_> {
        TextRun {
            text,
            font,
            bounds,
            color: Color::rgba(1.0, 1.0, 1.0, 1.0),
            h_align,
            v_align: VAlign::Top,
            wrap: false,
            clip: false,
            color_glyphs: false,
        }
    }

    #[test]
    fn test_glyph_rendering_orientation_is_upright() {
        let Some(off) = Offscreen::new("test_glyph_rendering_orientation_is_upright", 20, 20)
        else {
            return;
        };
        let handle = off.font_loader.terminal_font("Menlo", 16.0).unwrap();

        // Draw "F" in [2, 2, 12, 18]
        let buf = off.render(1.0, |canvas| {
            canvas.draw_text(&run(
                "F",
                handle,
                Bounds::new(2.0, 2.0, 12.0, 18.0),
                HAlign::Leading,
            ));
        });

        // Verify that 'F' is rendered upright and not mirrored. Rows are
        // located from the ink itself so the check does not depend on the
        // exact baseline placement.
        let lit_rows: Vec<usize> = (0..off.height)
            .filter(|&y| off.count_lit(&buf, y..y + 1, 0..off.width, 64) > 0)
            .collect();
        let (first, last) = (lit_rows[0], *lit_rows.last().unwrap());
        assert!(last >= first + 6, "glyph too short: rows {first}..={last}");

        // 1. The top bar of 'F' spans many columns, while the bottom of the
        //    stem is a single column.
        let top_bar_pixel_count = (0..off.width)
            .filter(|&x| off.count_lit(&buf, first..first + 2, x..x + 1, 64) > 0)
            .count();
        let bottom_stem_pixel_count = (0..off.width)
            .filter(|&x| off.count_lit(&buf, last - 1..last + 1, x..x + 1, 64) > 0)
            .count();
        assert!(
            top_bar_pixel_count > bottom_stem_pixel_count,
            "Glyph 'F' must have wider top bar than bottom stem (upright orientation); got top={} bottom={}",
            top_bar_pixel_count,
            bottom_stem_pixel_count,
        );

        // 2. The stem of 'F' on the lower part of the glyph is on the left
        //    side (x < 10), not on the right side (x >= 10).
        let lower = last - 3..last + 1;
        let left_pixel_count = off.count_lit(&buf, lower.clone(), 0..10, 64);
        let right_pixel_count = off.count_lit(&buf, lower, 10..off.width, 64);
        assert!(
            left_pixel_count > 0 && right_pixel_count == 0,
            "Glyph 'F' stem must be on the left side; got left={} right={}",
            left_pixel_count,
            right_pixel_count,
        );
    }

    #[test]
    fn test_draw_text_horizontal_centering() {
        let Some(off) = Offscreen::new("test_draw_text_horizontal_centering", 40, 20) else {
            return;
        };
        let handle = off.font_loader.terminal_font("Menlo", 16.0).unwrap();

        // Draw "F" centered in [0, 0, 40, 20]
        let buf = off.render(1.0, |canvas| {
            canvas.draw_text(&run(
                "F",
                handle,
                Bounds::new(0.0, 0.0, 40.0, 20.0),
                HAlign::Center,
            ));
        });

        // In a 40px wide box, "F" (cell_width ~9.6) centered starts around x=15.
        // Therefore, x in 0..10 MUST have 0 pixels rendered!
        let left_edge_pixels = off.count_lit(&buf, 0..off.height, 0..10, 64);
        assert_eq!(
            left_edge_pixels, 0,
            "Centered text should leave left edge empty, got {} pixels in 0..10",
            left_edge_pixels
        );

        // Center area (x in 12..28) must have the glyph pixels!
        assert!(
            off.count_lit(&buf, 0..off.height, 12..28, 64) > 0,
            "Centered text must have pixels in the center region (12..28)"
        );
    }

    #[test]
    fn valign_top_puts_ink_in_top_half_of_tall_box() {
        let Some(off) = Offscreen::new("valign_top_puts_ink_in_top_half_of_tall_box", 60, 40)
        else {
            return;
        };
        let handle = off.font_loader.terminal_font("Menlo", 16.0).unwrap();

        // A 40-DIP box is much taller than Menlo 16's line (~19 DIP):
        // top alignment must hang the line from the top edge.
        let buf = off.render(1.0, |canvas| {
            canvas.draw_text(&run(
                "F",
                handle,
                Bounds::new(0.0, 0.0, 60.0, 40.0),
                HAlign::Leading,
            ));
        });

        let top = off.count_lit(&buf, 0..20, 0..off.width, 64);
        let bottom = off.count_lit(&buf, 20..40, 0..off.width, 64);
        assert!(
            top > 0 && bottom == 0,
            "VAlign::Top ink must sit in the top half; got top={top} bottom={bottom}"
        );
    }

    #[test]
    fn glyph_cache_keeps_recent_entries_past_capacity() {
        let Some(off) = Offscreen::new("glyph_cache_keeps_recent_entries_past_capacity", 16, 16)
        else {
            return;
        };
        let handle = off.font_loader.terminal_font("Menlo", 8.0).unwrap();

        // One glyph per call, like the terminal grid: 2100 distinct CJK
        // ideographs exceed the 2048-entry budget.
        const DISTINCT: u32 = 2100;
        let texts: Vec<String> = (0..DISTINCT)
            .map(|i| char::from_u32(0x4E00 + i).unwrap().to_string())
            .collect();
        off.render(1.0, |canvas| {
            for text in &texts {
                canvas.draw_text(&run(
                    text,
                    handle,
                    Bounds::new(0.0, 0.0, 8.0, 8.0),
                    HAlign::Leading,
                ));
            }
        });

        let len = off.glyph_cache.borrow().len();
        assert!(
            len >= 2048,
            "overflowing the budget must not evict the recent entries; cache holds {len}"
        );
    }

    #[test]
    fn glyph_cache_key_includes_dpi_scale() {
        let Some(off) = Offscreen::new("glyph_cache_key_includes_dpi_scale", 40, 40) else {
            return;
        };
        let handle = off.font_loader.terminal_font("Menlo", 12.0).unwrap();

        // Both boxes are 20×20 physical px; only the DPI differs, so the
        // rasterization (glyph size in px) differs and must not be shared.
        off.render(1.0, |canvas| {
            canvas.draw_text(&run(
                "A",
                handle,
                Bounds::new(0.0, 0.0, 20.0, 20.0),
                HAlign::Leading,
            ));
        });
        off.render(2.0, |canvas| {
            canvas.draw_text(&run(
                "A",
                handle,
                Bounds::new(0.0, 0.0, 10.0, 10.0),
                HAlign::Leading,
            ));
        });

        assert_eq!(off.glyph_cache.borrow().len(), 2);
    }
}
