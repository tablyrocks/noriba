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

use super::{GlyphCache, SolidVertex, TexturedVertex};
use crate::backend::ShadowId;
use crate::canvas::Canvas;
use crate::coretext::CoreTextFontLoader;
use crate::text_api::{FontHandle, FontLoader, TextRun};
use crate::{Affine, Bounds, ClipShape, Color, Paint, Point};

pub struct MetalCanvas {
    pub encoder: Retained<ProtocolObject<dyn MTLRenderCommandEncoder>>,
    pub solid_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pub textured_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pub device: Retained<ProtocolObject<dyn MTLDevice>>,
    pub glyph_cache: GlyphCache,
    pub font_loader: Rc<CoreTextFontLoader>,
    pub drawable_width: f32,
    pub drawable_height: f32,
    pub dpi_scale: f32,
    pub transform: Affine,
    pub scissor_stack: Vec<MTLScissorRect>,
}

impl MetalCanvas {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        encoder: Retained<ProtocolObject<dyn MTLRenderCommandEncoder>>,
        solid_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
        textured_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
        device: Retained<ProtocolObject<dyn MTLDevice>>,
        glyph_cache: GlyphCache,
        font_loader: Rc<CoreTextFontLoader>,
        drawable_width: f32,
        drawable_height: f32,
        dpi_scale: f32,
    ) -> Self {
        Self {
            encoder,
            solid_pipeline,
            textured_pipeline,
            device,
            glyph_cache,
            font_loader,
            drawable_width,
            drawable_height,
            dpi_scale,
            transform: Affine::IDENTITY,
            scissor_stack: Vec::new(),
        }
    }

    pub fn intersect_scissor_rect(
        a: &MTLScissorRect,
        b: &MTLScissorRect,
    ) -> MTLScissorRect {
        intersect_scissor_rect(a, b)
    }

    fn dip_to_ndc(&self, x: f32, y: f32) -> (f32, f32) {
        let tx = x * self.transform.m11 + y * self.transform.m21 + self.transform.dx;
        let ty = x * self.transform.m12 + y * self.transform.m22 + self.transform.dy;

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

    fn rasterize_glyph(
        &self,
        text: &str,
        font_handle: FontHandle,
        color: Color,
        bounds: Bounds,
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

        let keys = [unsafe { kCTFontAttributeName }, unsafe {
            kCTForegroundColorAttributeName
        }];
        let values: [&CFType; 2] = [ct_font.as_ref(), cg_color.as_ref()];
        let dict = CFDictionary::from_slices(&keys, &values);
        let attr_str =
            unsafe { CFAttributedString::new(None, Some(&cf_str), Some(dict.as_opaque()))? };
        let line = unsafe { CTLine::with_attributed_string(&attr_str) };

        let mut data = vec![0u8; width_px * height_px * 4];
        let color_space = CGColorSpace::new_device_rgb()?;
        let bitmap_info =
            CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0;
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
        CGContext::set_text_position(Some(&context), 0.0, metrics.descent as CGFloat);
        unsafe {
            line.draw(&context);
        }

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
        if self.drawable_width <= 0.0 || self.drawable_height <= 0.0 {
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

    fn fill_rounded_rect(&mut self, bounds: Bounds, _radius: f32, paint: &Paint) {
        let color = match paint {
            Paint::Solid(c) => *c,
            Paint::LinearGradient { stops, .. } => {
                stops.first().map(|s| s.color).unwrap_or(Color::TRANSPARENT)
            }
        };
        self.fill_rect(bounds, color);
    }

    fn stroke_rounded_rect(&mut self, bounds: Bounds, _radius: f32, color: Color, width: f32) {
        self.stroke_rect(bounds, color, width);
    }

    fn stroke_arc(
        &mut self,
        _center: Point,
        _radius: f32,
        _start_rad: f32,
        _sweep_rad: f32,
        _color: Color,
        _width: f32,
    ) {
    }

    fn draw_text(&mut self, run: &TextRun<'_>) {
        if run.text.is_empty() || self.drawable_width <= 0.0 || self.drawable_height <= 0.0 {
            return;
        }

        let color_u32 = ((run.color.r.clamp(0.0, 1.0) * 255.0).round() as u32)
            | (((run.color.g.clamp(0.0, 1.0) * 255.0).round() as u32) << 8)
            | (((run.color.b.clamp(0.0, 1.0) * 255.0).round() as u32) << 16)
            | (((run.color.a.clamp(0.0, 1.0) * 255.0).round() as u32) << 24);

        let mut chars = run.text.chars();
        let first_char = chars.next();
        let is_single_char = first_char.is_some() && chars.next().is_none();

        let texture = if is_single_char {
            let ch = first_char.unwrap();
            let key = (ch, run.font, color_u32);
            let cached = self.glyph_cache.borrow().get(&key).cloned();
            if let Some(tex) = cached {
                tex
            } else {
                let Some(tex) = self.rasterize_glyph(run.text, run.font, run.color, run.bounds)
                else {
                    return;
                };
                self.glyph_cache.borrow_mut().insert(key, tex.clone());
                tex
            }
        } else {
            let Some(tex) = self.rasterize_glyph(run.text, run.font, run.color, run.bounds) else {
                return;
            };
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

    fn draw_shadow(&mut self, _shadow: ShadowId, _bounds: Bounds) {}

    fn push_clip(&mut self, clip: ClipShape) {
        let bounds = clip.bounds();
        let max_w = (self.drawable_width.max(1.0)).ceil() as usize;
        let max_h = (self.drawable_height.max(1.0)).ceil() as usize;

        let left_px = (bounds.left * self.dpi_scale).floor().max(0.0) as usize;
        let top_px = (bounds.top * self.dpi_scale).floor().max(0.0) as usize;
        let right_px = (bounds.right * self.dpi_scale).ceil().max(0.0) as usize;
        let bottom_px = (bounds.bottom * self.dpi_scale).ceil().max(0.0) as usize;

        let left_px = left_px.min(max_w.saturating_sub(1));
        let top_px = top_px.min(max_h.saturating_sub(1));
        let right_px = right_px.min(max_w);
        let bottom_px = bottom_px.min(max_h);

        let width_px = right_px.saturating_sub(left_px).max(1);
        let height_px = bottom_px.saturating_sub(top_px).max(1);

        let new_rect = MTLScissorRect {
            x: left_px,
            y: top_px,
            width: width_px,
            height: height_px,
        };

        let intersected = if let Some(parent) = self.scissor_stack.last() {
            intersect_scissor_rect(parent, &new_rect)
        } else {
            new_rect
        };

        let safe_x = intersected.x.min(max_w.saturating_sub(1));
        let safe_y = intersected.y.min(max_h.saturating_sub(1));
        let safe_width = intersected.width.min(max_w.saturating_sub(safe_x)).max(1);
        let safe_height = intersected.height.min(max_h.saturating_sub(safe_y)).max(1);
        let final_rect = MTLScissorRect {
            x: safe_x,
            y: safe_y,
            width: safe_width,
            height: safe_height,
        };

        self.encoder.setScissorRect(final_rect);
        self.scissor_stack.push(final_rect);
    }

    fn pop_clip(&mut self) {
        self.scissor_stack.pop();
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

pub fn intersect_scissor_rect(
    a: &MTLScissorRect,
    b: &MTLScissorRect,
) -> MTLScissorRect {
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

    #[test]
    fn test_glyph_rendering_orientation_is_upright() {
        use crate::text_api::{HAlign, TextRun, VAlign};
        use objc2_foundation::NSString;
        use objc2_metal::{
            MTLClearColor, MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue,
            MTLCreateSystemDefaultDevice, MTLLoadAction, MTLOrigin, MTLPixelFormat, MTLRegion,
            MTLRenderPassDescriptor, MTLSize, MTLStoreAction, MTLTextureDescriptor,
        };
        use std::cell::RefCell;
        use std::collections::HashMap;

        let device = match MTLCreateSystemDefaultDevice() {
            Some(d) => d,
            None => return,
        };
        let queue = device.newCommandQueue().unwrap();

        let width = 20usize;
        let height = 20usize;
        let tex_desc = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                MTLPixelFormat::BGRA8Unorm,
                width,
                height,
                false,
            )
        };
        tex_desc.setUsage(
            objc2_metal::MTLTextureUsage::RenderTarget | objc2_metal::MTLTextureUsage::ShaderRead,
        );
        let target_tex = device.newTextureWithDescriptor(&tex_desc).unwrap();

        let pass_desc = MTLRenderPassDescriptor::renderPassDescriptor();
        let color_att = unsafe { pass_desc.colorAttachments().objectAtIndexedSubscript(0) };
        color_att.setTexture(Some(&target_tex));
        color_att.setLoadAction(MTLLoadAction::Clear);
        color_att.setStoreAction(MTLStoreAction::Store);
        color_att.setClearColor(MTLClearColor {
            red: 0.0,
            green: 0.0,
            blue: 0.0,
            alpha: 1.0,
        });

        let cmd_buf = queue.commandBuffer().unwrap();
        let encoder = cmd_buf
            .renderCommandEncoderWithDescriptor(&pass_desc)
            .unwrap();

        let shader_src = NSString::from_str(crate::metal::SHADER_SOURCE);
        let library = device
            .newLibraryWithSource_options_error(&shader_src, None)
            .unwrap();
        let solid_pipeline = crate::metal::create_pipeline(
            &device,
            &library,
            "solid_vertex",
            "solid_fragment",
            false,
        );
        let textured_pipeline = crate::metal::create_pipeline(
            &device,
            &library,
            "textured_vertex",
            "textured_fragment",
            true,
        );

        let font_loader = Rc::new(CoreTextFontLoader::new());
        let handle = font_loader.terminal_font("Menlo", 16.0).unwrap();
        let glyph_cache = Rc::new(RefCell::new(HashMap::new()));

        let mut canvas = MetalCanvas::new(
            encoder,
            solid_pipeline,
            textured_pipeline,
            device,
            glyph_cache,
            font_loader,
            width as f32,
            height as f32,
            1.0,
        );

        // Draw "F" in [2, 2, 12, 18]
        canvas.draw_text(&TextRun {
            text: "F",
            font: handle,
            bounds: Bounds::new(2.0, 2.0, 12.0, 18.0),
            color: Color::rgba(1.0, 1.0, 1.0, 1.0),
            h_align: HAlign::Leading,
            v_align: VAlign::Top,
            wrap: false,
            clip: false,
            color_glyphs: false,
        });

        canvas.encoder.endEncoding();
        cmd_buf.commit();
        cmd_buf.waitUntilCompleted();

        let mut readback = vec![0u8; width * height * 4];
        let region = MTLRegion {
            origin: MTLOrigin { x: 0, y: 0, z: 0 },
            size: MTLSize {
                width,
                height,
                depth: 1,
            },
        };
        unsafe {
            target_tex.getBytes_bytesPerRow_fromRegion_mipmapLevel(
                NonNull::new(readback.as_mut_ptr() as *mut c_void).unwrap(),
                width * 4,
                region,
                0,
            );
        }

        // Verify that 'F' is rendered upright and not mirrored:
        // 1. Top bar of 'F' (around row 3-4) has many pixels across columns,
        //    while the bottom stem (around row 11-14) has only a single column of pixels.
        let mut top_bar_pixel_count = 0;
        for x in 0..width {
            if readback[(3 * width + x) * 4 + 2] > 64 || readback[(4 * width + x) * 4 + 2] > 64 {
                top_bar_pixel_count += 1;
            }
        }
        let mut bottom_stem_pixel_count = 0;
        for x in 0..width {
            if readback[(13 * width + x) * 4 + 2] > 64 || readback[(14 * width + x) * 4 + 2] > 64 {
                bottom_stem_pixel_count += 1;
            }
        }
        assert!(
            top_bar_pixel_count > bottom_stem_pixel_count,
            "Glyph 'F' must have wider top bar than bottom stem (upright orientation); got top={} bottom={}",
            top_bar_pixel_count,
            bottom_stem_pixel_count,
        );

        // 2. Vertical stem of 'F' on the lower half (row 11-14) is on the left side (x < 10),
        //    not on the right side (x >= 10).
        let mut left_pixel_count = 0;
        let mut right_pixel_count = 0;
        for y in 11..15 {
            for x in 0..10 {
                if readback[(y * width + x) * 4 + 2] > 64 {
                    left_pixel_count += 1;
                }
            }
            for x in 10..width {
                if readback[(y * width + x) * 4 + 2] > 64 {
                    right_pixel_count += 1;
                }
            }
        }
        assert!(
            left_pixel_count > 0 && right_pixel_count == 0,
            "Glyph 'F' stem must be on the left side; got left={} right={}",
            left_pixel_count,
            right_pixel_count,
        );
    }
}
