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
    MTLRenderPipelineState, MTLSize, MTLTexture, MTLTextureDescriptor,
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
        }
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

    fn stroke_rounded_rect(&mut self, bounds: Bounds, _radius: f32, color: Color, _width: f32) {
        self.fill_rect(bounds, color);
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
                uv: [0.0, 1.0],
            },
            TexturedVertex {
                position: [x1, y1],
                uv: [0.0, 0.0],
            },
            TexturedVertex {
                position: [x2, y2],
                uv: [1.0, 1.0],
            },
            TexturedVertex {
                position: [x3, y3],
                uv: [1.0, 0.0],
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

    fn push_clip(&mut self, _clip: ClipShape) {}

    fn pop_clip(&mut self) {}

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
