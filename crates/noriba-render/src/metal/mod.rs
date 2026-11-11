//! macOS Metal render backend.

use std::cell::RefCell;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_core_foundation::CGSize;
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBlendFactor, MTLBlendOperation, MTLBlitCommandEncoder, MTLClearColor, MTLCommandBuffer,
    MTLCommandEncoder, MTLCommandQueue, MTLDevice, MTLLibrary, MTLLoadAction, MTLPixelFormat,
    MTLRenderPassDescriptor, MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLScissorRect,
    MTLStoreAction, MTLTexture,
};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer, CATransaction};

use crate::backend::{RenderBackend, ShadowFactory, ShadowId, ShadowSpec};
use crate::coretext::CoreTextFontLoader;
use crate::text_api::FontLoader;
use crate::{Rect, RenderError};

pub mod canvas;
pub mod frame;
pub mod glyph_cache;
mod offscreen;
pub mod partial;
#[cfg(test)]
mod partial_tests;
pub mod shadow;
#[doc(hidden)]
pub mod test_support;

pub use canvas::MetalCanvas;
pub use frame::MetalFrame;
pub use glyph_cache::{GenerationalCache, GlyphKey, GlyphParams};

pub const SHADER_SOURCE: &str = r#"
#include <metal_stdlib>
using namespace metal;

// Active rounded clip (`ClipShape::BottomRounded`), bound once per
// push/pop at fragment buffer 0 and shared by every pipeline. `rect` is
// (left, top, right, bottom) and `radii` is (top-left, top-right,
// bottom-right, bottom-left), all in physical pixels, the space of
// `[[position]]`. The rectangular part is also enforced by the hardware
// scissor; this only adds the curved corners.
struct ClipUniform {
    float4 rect;
    float4 radii;
    uint enabled;
    uint3 _pad;
};

// Coverage of the fragment at `pos` by the rounded clip: exactly 1.0 when
// the clip is disabled, so unclipped output is bit-identical.
static float clip_coverage(constant ClipUniform& clip, float2 pos) {
    if (clip.enabled == 0) {
        return 1.0;
    }
    float2 center = (clip.rect.xy + clip.rect.zw) * 0.5;
    float2 half_size = (clip.rect.zw - clip.rect.xy) * 0.5;
    float2 p = pos - center;
    // y grows downwards, so p.y > 0 is the bottom half.
    float r = p.x > 0.0 ? (p.y > 0.0 ? clip.radii.z : clip.radii.y)
                        : (p.y > 0.0 ? clip.radii.w : clip.radii.x);
    float2 q = abs(p) - half_size + r;
    float d = length(max(q, float2(0.0))) + min(max(q.x, q.y), 0.0) - r;
    float aa = max(fwidth(d), 0.0001);
    return 1.0 - smoothstep(-aa * 0.5, aa * 0.5, d);
}

struct SolidVertexIn {
    float2 position;
    float2 _pad;
    float4 color;
};

struct SolidVertexOut {
    float4 position [[position]];
    float4 color;
};

vertex SolidVertexOut solid_vertex(
    uint vertexID [[vertex_id]],
    constant SolidVertexIn* vertices [[buffer(0)]]
) {
    SolidVertexOut out;
    out.position = float4(vertices[vertexID].position, 0.0, 1.0);
    out.color = vertices[vertexID].color;
    return out;
}

fragment float4 solid_fragment(
    SolidVertexOut in [[stage_in]],
    constant ClipUniform& clip [[buffer(0)]]
) {
    if (clip.enabled == 0) {
        return in.color;
    }
    float coverage = clip_coverage(clip, in.position.xy);
    if (coverage <= 0.0001) {
        discard_fragment();
    }
    return float4(in.color.rgb, in.color.a * coverage);
}

struct TexturedVertexIn {
    float2 position;
    float2 uv;
};

struct TexturedVertexOut {
    float4 position [[position]];
    float2 uv;
};

vertex TexturedVertexOut textured_vertex(
    uint vertexID [[vertex_id]],
    constant TexturedVertexIn* vertices [[buffer(0)]]
) {
    TexturedVertexOut out;
    out.position = float4(vertices[vertexID].position, 0.0, 1.0);
    out.uv = vertices[vertexID].uv;
    return out;
}

fragment float4 textured_fragment(
    TexturedVertexOut in [[stage_in]],
    texture2d<float> tex [[texture(0)]],
    constant ClipUniform& clip [[buffer(0)]]
) {
    constexpr sampler s(coord::normalized, address::clamp_to_edge, filter::linear);
    float4 texel = tex.sample(s, in.uv);
    if (clip.enabled == 0) {
        return texel;
    }
    float coverage = clip_coverage(clip, in.position.xy);
    if (coverage <= 0.0001) {
        discard_fragment();
    }
    // Premultiplied alpha: scale every channel.
    return texel * coverage;
}

struct RoundedRectVertexIn {
    float2 position;
    float2 local_pos;
    float2 half_size;
    float radius;
    float stroke_width;
    float4 color_0;
    float4 color_1;
    float4 color_2;
    float4 grad_stops;
    float4 grad_points;
    float2 abs_pos;
    float2 _pad;
};

struct RoundedRectVertexOut {
    float4 position [[position]];
    float2 local_pos;
    float2 half_size;
    float radius;
    float stroke_width;
    float4 color_0;
    float4 color_1;
    float4 color_2;
    float4 grad_stops;
    float4 grad_points;
    float2 abs_pos;
};

vertex RoundedRectVertexOut rounded_rect_vertex(
    uint vertexID [[vertex_id]],
    constant RoundedRectVertexIn* vertices [[buffer(0)]]
) {
    RoundedRectVertexOut out;
    out.position = float4(vertices[vertexID].position, 0.0, 1.0);
    out.local_pos = vertices[vertexID].local_pos;
    out.half_size = vertices[vertexID].half_size;
    out.radius = vertices[vertexID].radius;
    out.stroke_width = vertices[vertexID].stroke_width;
    out.color_0 = vertices[vertexID].color_0;
    out.color_1 = vertices[vertexID].color_1;
    out.color_2 = vertices[vertexID].color_2;
    out.grad_stops = vertices[vertexID].grad_stops;
    out.grad_points = vertices[vertexID].grad_points;
    out.abs_pos = vertices[vertexID].abs_pos;
    return out;
}

fragment float4 rounded_rect_fragment(
    RoundedRectVertexOut in [[stage_in]],
    constant ClipUniform& clip [[buffer(0)]]
) {
    float2 q = abs(in.local_pos) - in.half_size + in.radius;
    float d = length(max(q, float2(0.0))) + min(max(q.x, q.y), 0.0) - in.radius;

    float dist;
    if (in.stroke_width > 0.0) {
        dist = abs(d) - in.stroke_width * 0.5;
    } else {
        dist = d;
    }

    float aa = max(fwidth(dist), 0.0001);
    // smoothstep requires edge0 < edge1 in MSL, so invert an ascending
    // step rather than passing reversed edges.
    float coverage = 1.0 - smoothstep(-aa * 0.5, aa * 0.5, dist);
    // Evaluated before any discard so `fwidth` inside stays in uniform
    // control flow; multiplying by the disabled clip's exact 1.0 keeps the
    // unclipped output bit-identical.
    coverage *= clip_coverage(clip, in.position.xy);
    if (coverage <= 0.0001) {
        discard_fragment();
    }

    float4 col = in.color_0;
    int num_stops = int(in.grad_stops.w + 0.5);
    if (num_stops >= 2) {
        float2 p0 = in.grad_points.xy;
        float2 p1 = in.grad_points.zw;
        float2 v = p1 - p0;
        float v_len_sq = dot(v, v);
        float t = 0.0;
        if (v_len_sq > 0.0) {
            t = clamp(dot(in.abs_pos - p0, v) / v_len_sq, 0.0, 1.0);
        }
        if (num_stops == 2) {
            float o0 = in.grad_stops.x;
            float o1 = in.grad_stops.y;
            float span = max(o1 - o0, 0.0001);
            float factor = clamp((t - o0) / span, 0.0, 1.0);
            col = mix(in.color_0, in.color_1, factor);
        } else if (num_stops >= 3) {
            float o0 = in.grad_stops.x;
            float o1 = in.grad_stops.y;
            float o2 = in.grad_stops.z;
            if (t <= o1) {
                float span = max(o1 - o0, 0.0001);
                float factor = clamp((t - o0) / span, 0.0, 1.0);
                col = mix(in.color_0, in.color_1, factor);
            } else {
                float span = max(o2 - o1, 0.0001);
                float factor = clamp((t - o1) / span, 0.0, 1.0);
                col = mix(in.color_1, in.color_2, factor);
            }
        }
    }

    return float4(col.rgb, col.a * coverage);
}

// Elevation shadow (v0.5.0-mac.5b): one quad per layer. `rect` is the
// shadow shape (left, top, right, bottom) in physical px, `params` is
// (corner radius px, sigma px, _, _), `color` is straight (not
// premultiplied) RGBA; the solid-pipeline blend applies alpha.
struct ShadowVertexIn {
    float2 position;
    float2 _pad;
    float4 rect;
    float4 params;
    float4 color;
};

struct ShadowVertexOut {
    float4 position [[position]];
    float4 rect;
    float4 params;
    float4 color;
};

vertex ShadowVertexOut shadow_vertex(
    uint vertexID [[vertex_id]],
    constant ShadowVertexIn* vertices [[buffer(0)]]
) {
    ShadowVertexOut out;
    out.position = float4(vertices[vertexID].position, 0.0, 1.0);
    out.rect = vertices[vertexID].rect;
    out.params = vertices[vertexID].params;
    out.color = vertices[vertexID].color;
    return out;
}

// erf approximation (Abramowitz & Stegun 7.1.26 style, as in Wallace).
static float2 shadow_erf(float2 x) {
    float2 s = sign(x);
    float2 a = abs(x);
    x = 1.0 + (0.278393 + (0.230389 + 0.078108 * (a * a)) * a) * a;
    x *= x;
    return s - s / (x * x);
}

static float shadow_gaussian(float x, float sigma) {
    const float pi = 3.141592653589793;
    return exp(-(x * x) / (2.0 * sigma * sigma)) / (sqrt(2.0 * pi) * sigma);
}

// Blurred box along x for one horizontal slice at height `y`, with the
// rounded corners narrowing the box near the top / bottom edges.
static float shadow_x(float x, float y, float sigma, float corner, float2 half_size) {
    float delta = min(half_size.y - corner - abs(y), 0.0);
    float curved = half_size.x - corner + sqrt(max(0.0, corner * corner - delta * delta));
    float2 integral = 0.5 + 0.5 * shadow_erf((x + float2(-curved, curved)) * (sqrt(0.5) / sigma));
    return integral.y - integral.x;
}

static float shadow_coverage(float2 p, float2 half_size, float corner, float sigma) {
    // Integrate vertically over +-3 sigma with a few samples.
    float low = p.y - half_size.y;
    float high = p.y + half_size.y;
    float start = clamp(-3.0 * sigma, low, high);
    float end = clamp(3.0 * sigma, low, high);
    float step = (end - start) / 4.0;
    float y = start + step * 0.5;
    float value = 0.0;
    for (int i = 0; i < 4; i++) {
        value += shadow_x(p.x, p.y - y, sigma, corner, half_size) * shadow_gaussian(y, sigma) * step;
        y += step;
    }
    return value;
}

fragment float4 shadow_fragment(
    ShadowVertexOut in [[stage_in]],
    constant ClipUniform& clip [[buffer(0)]]
) {
    float2 center = (in.rect.xy + in.rect.zw) * 0.5;
    float2 half_size = (in.rect.zw - in.rect.xy) * 0.5;
    float corner = min(in.params.x, min(half_size.x, half_size.y));
    float sigma = max(in.params.y, 0.5);
    float coverage = shadow_coverage(in.position.xy - center, half_size, corner, sigma);
    coverage *= clip_coverage(clip, in.position.xy);
    if (coverage <= 0.0001) {
        discard_fragment();
    }
    return float4(in.color.rgb, in.color.a * coverage);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SolidVertex {
    pub position: [f32; 2],
    pub _pad: [f32; 2],
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TexturedVertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct RoundedRectVertex {
    pub position: [f32; 2],
    pub local_pos: [f32; 2],
    pub half_size: [f32; 2],
    pub radius: f32,
    pub stroke_width: f32,
    pub color_0: [f32; 4],
    pub color_1: [f32; 4],
    pub color_2: [f32; 4],
    pub grad_stops: [f32; 4],
    pub grad_points: [f32; 4],
    pub abs_pos: [f32; 2],
    pub _pad: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ShadowVertex {
    pub position: [f32; 2],
    pub _pad: [f32; 2],
    /// Shadow shape (left, top, right, bottom), physical px.
    pub rect: [f32; 4],
    /// (corner radius px, sigma px, 0, 0).
    pub params: [f32; 4],
    pub color: [f32; 4],
}

/// Mirror of the shaders' `ClipUniform` (fragment buffer 0): the active
/// rounded clip in physical pixels. `enabled == 0` disables it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClipUniform {
    /// (left, top, right, bottom).
    pub rect: [f32; 4],
    /// (top-left, top-right, bottom-right, bottom-left).
    pub radii: [f32; 4],
    pub enabled: u32,
    pub _pad: [u32; 3],
}

impl ClipUniform {
    /// No rounded clip: every fragment keeps full coverage.
    pub const DISABLED: Self = Self {
        rect: [0.0; 4],
        radii: [0.0; 4],
        enabled: 0,
        _pad: [0; 3],
    };
}

pub fn create_pipeline(
    device: &ProtocolObject<dyn MTLDevice>,
    library: &ProtocolObject<dyn MTLLibrary>,
    vert: &str,
    frag: &str,
    textured: bool,
) -> Retained<ProtocolObject<dyn MTLRenderPipelineState>> {
    let vert_str = NSString::from_str(vert);
    let frag_str = NSString::from_str(frag);
    let vert_fn = library
        .newFunctionWithName(&vert_str)
        .unwrap_or_else(|| panic!("failed to find vertex function {}", vert));
    let frag_fn = library
        .newFunctionWithName(&frag_str)
        .unwrap_or_else(|| panic!("failed to find fragment function {}", frag));

    let desc = MTLRenderPipelineDescriptor::new();
    desc.setVertexFunction(Some(&vert_fn));
    desc.setFragmentFunction(Some(&frag_fn));

    let color_attachments = desc.colorAttachments();
    // SAFETY: index 0 is valid for color attachments
    let color_att = unsafe { color_attachments.objectAtIndexedSubscript(0) };
    color_att.setPixelFormat(MTLPixelFormat::BGRA8Unorm);

    color_att.setBlendingEnabled(true);
    color_att.setRgbBlendOperation(MTLBlendOperation::Add);
    color_att.setAlphaBlendOperation(MTLBlendOperation::Add);
    if textured {
        color_att.setSourceRGBBlendFactor(MTLBlendFactor::One);
        color_att.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        color_att.setSourceAlphaBlendFactor(MTLBlendFactor::One);
        color_att.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
    } else {
        color_att.setSourceRGBBlendFactor(MTLBlendFactor::SourceAlpha);
        color_att.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        color_att.setSourceAlphaBlendFactor(MTLBlendFactor::One);
        color_att.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
    }

    device
        .newRenderPipelineStateWithDescriptor_error(&desc)
        .unwrap_or_else(|e| panic!("failed to create pipeline state: {:?}", e))
}

pub type GlyphTexture = Retained<ProtocolObject<dyn MTLTexture>>;
pub type GlyphCache = Rc<RefCell<GenerationalCache<GlyphTexture>>>;

/// The last presented drawable's texture plus what it was drawn for
/// (spec §1-1). A partial frame starts from a copy of it.
pub struct RetainedFrame {
    pub texture: Retained<ProtocolObject<dyn MTLTexture>>,
    pub size_px: (u32, u32),
    pub scale: f32,
}

pub struct MetalBackend {
    pub device: Retained<ProtocolObject<dyn MTLDevice>>,
    pub queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    pub layer: Retained<CAMetalLayer>,
    pub size_px: (u32, u32),
    pub solid_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pub textured_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pub rounded_rect_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pub shadow_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pub shadows: shadow::ShadowStoreRef,
    pub glyph_cache: GlyphCache,
    pub font_loader: Rc<CoreTextFontLoader>,
    pub current_drawable: Option<Retained<ProtocolObject<dyn CAMetalDrawable>>>,
    pub current_command_buffer: Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>>,
    pub dpi_scale: f32,
    pub present_count: u64,
    pub last_presented: Option<RetainedFrame>,
    pub partial_frame_count: u64,
    /// Clear colour of full frames (`set_clear_color`).
    clear_color: MTLClearColor,
}

impl MetalBackend {
    pub fn new(layer: Retained<CAMetalLayer>) -> Result<Self, RenderError> {
        Self::new_with_fonts(layer, Rc::new(CoreTextFontLoader::new()))
    }

    /// `new`, drawing text through `fonts` instead of a fresh loader
    /// (v0.4.20): a `FontHandle` is an index into one loader's table, so a
    /// modal sheet must share the main backend's loader to draw `App`'s
    /// fonts. Mirrors `D2dBackend::new_with_fonts`.
    pub fn new_with_fonts(
        layer: Retained<CAMetalLayer>,
        fonts: Rc<CoreTextFontLoader>,
    ) -> Result<Self, RenderError> {
        let device = layer
            .device()
            .or_else(|| objc2_metal::MTLCreateSystemDefaultDevice())
            .ok_or_else(|| RenderError::Init("no Metal device available".into()))?;
        layer.setDevice(Some(&device));
        layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        layer.setFramebufferOnly(false);

        let queue = device
            .newCommandQueue()
            .ok_or_else(|| RenderError::Init("failed to create MTLCommandQueue".into()))?;

        let shader_src = NSString::from_str(SHADER_SOURCE);
        let library = device
            .newLibraryWithSource_options_error(&shader_src, None)
            .map_err(|e| RenderError::Init(format!("failed to compile Metal shaders: {:?}", e)))?;

        let solid_pipeline =
            create_pipeline(&device, &library, "solid_vertex", "solid_fragment", false);
        let textured_pipeline = create_pipeline(
            &device,
            &library,
            "textured_vertex",
            "textured_fragment",
            true,
        );
        let rounded_rect_pipeline = create_pipeline(
            &device,
            &library,
            "rounded_rect_vertex",
            "rounded_rect_fragment",
            false,
        );
        let shadow_pipeline =
            create_pipeline(&device, &library, "shadow_vertex", "shadow_fragment", false);

        let glyph_cache = GlyphCache::default();
        let font_loader = fonts;

        Ok(Self {
            device,
            queue,
            layer,
            size_px: (0, 0),
            solid_pipeline,
            textured_pipeline,
            rounded_rect_pipeline,
            shadow_pipeline,
            shadows: shadow::ShadowStoreRef::default(),
            glyph_cache,
            font_loader,
            current_drawable: None,
            current_command_buffer: None,
            dpi_scale: 1.0,
            present_count: 0,
            last_presented: None,
            partial_frame_count: 0,
            clear_color: MTLClearColor {
                red: 0.0,
                green: 0.0,
                blue: 0.0,
                alpha: 1.0,
            },
        })
    }

    /// v0.5.0: the clear colour of full frames (an overlay clears to
    /// transparent; partial frames keep loading the retained texture).
    pub fn set_clear_color(&mut self, rgba: [f64; 4]) {
        self.clear_color = MTLClearColor {
            red: rgba[0],
            green: rgba[1],
            blue: rgba[2],
            alpha: rgba[3],
        };
    }

    /// A transparent overlay's layer must not be opaque, or Core Animation
    /// skips what is below it.
    pub fn set_layer_opaque(&self, opaque: bool) {
        self.layer.setOpaque(opaque);
    }

    /// The loader this backend draws text with, to share with another
    /// backend (`new_with_fonts`).
    pub fn coretext_font_loader(&self) -> Rc<CoreTextFontLoader> {
        self.font_loader.clone()
    }

    pub fn size(&self) -> (u32, u32) {
        self.size_px
    }

    pub fn dpi_scale(&self) -> f32 {
        self.dpi_scale
    }

    pub fn set_dpi(&mut self, scale: f32) -> Result<(), RenderError> {
        self.dpi_scale = scale;
        Ok(())
    }

    pub fn present_count(&self) -> u64 {
        self.present_count
    }

    /// Frames presented through the partial path (test observation).
    pub fn partial_frame_count(&self) -> u64 {
        self.partial_frame_count
    }

    /// Whether a partial frame could start from the last presented one.
    pub fn has_retained_frame(&self) -> bool {
        self.last_presented.is_some()
    }

    /// The retained texture, for test read-back.
    pub fn retained_texture(&self) -> Option<Retained<ProtocolObject<dyn MTLTexture>>> {
        self.last_presented.as_ref().map(|r| r.texture.clone())
    }

    /// Opens a render pass on `target` in `cmd_buf` — `load` (clear to
    /// the clear colour, or keep the texture's pixels), store — and returns a
    /// `MetalCanvas` encoding into it with the backend's pipelines, caches
    /// and fonts, for a `width_px × height_px` target at `scale`. The one
    /// place a canvas is set up: the product frame (`open_frame`) and the
    /// offscreen draws (`draw_into_texture`) both go through it. The caller
    /// ends the encoder (`endEncoding`) before committing `cmd_buf`.
    fn open_canvas(
        &self,
        cmd_buf: &ProtocolObject<dyn MTLCommandBuffer>,
        target: &ProtocolObject<dyn MTLTexture>,
        load: MTLLoadAction,
        width_px: f32,
        height_px: f32,
        scale: f32,
    ) -> Result<MetalCanvas, RenderError> {
        let render_pass_desc = MTLRenderPassDescriptor::renderPassDescriptor();
        let color_attachments = render_pass_desc.colorAttachments();
        // SAFETY: color attachment index 0 always exists on a render pass
        // descriptor.
        let color_att = unsafe { color_attachments.objectAtIndexedSubscript(0) };
        color_att.setTexture(Some(target));
        color_att.setLoadAction(load);
        color_att.setStoreAction(MTLStoreAction::Store);
        color_att.setClearColor(self.clear_color);
        let encoder = cmd_buf
            .renderCommandEncoderWithDescriptor(&render_pass_desc)
            .ok_or_else(|| RenderError::Init("failed to create render command encoder".into()))?;
        Ok(MetalCanvas::new(
            encoder,
            self.solid_pipeline.clone(),
            self.textured_pipeline.clone(),
            self.rounded_rect_pipeline.clone(),
            self.device.clone(),
            self.glyph_cache.clone(),
            self.font_loader.clone(),
            width_px,
            height_px,
            scale,
            self.shadow_pipeline.clone(),
            self.shadows.clone(),
        ))
    }

    /// Shared setup of `begin_frame` / `begin_partial_frame`. With
    /// `partial`, the retained texture is blitted into the new drawable,
    /// the pass loads instead of clearing, and the clip is installed as
    /// the canvas's root clip.
    fn open_frame(
        &mut self,
        scale: f32,
        partial: Option<(MTLScissorRect, Retained<ProtocolObject<dyn MTLTexture>>)>,
    ) -> Result<MetalFrame<'_>, RenderError> {
        let drawable = self.layer.nextDrawable().ok_or_else(|| {
            RenderError::Init("failed to acquire next drawable from CAMetalLayer".into())
        })?;
        let target = drawable.texture();
        let cmd_buf = self
            .queue
            .commandBuffer()
            .ok_or_else(|| RenderError::Init("failed to create command buffer".into()))?;

        // A retained texture whose dims differ from the new drawable's can
        // neither be blitted (Metal asserts on a size mismatch) nor trusted
        // as the frame's base: draw a full frame instead.
        let partial = partial.filter(|(_, previous)| {
            previous.width() == target.width() && previous.height() == target.height()
        });
        let is_partial = partial.is_some();
        if let Some((_, previous)) = &partial
            && Retained::as_ptr(previous) != Retained::as_ptr(&target)
        {
            let blit = cmd_buf
                .blitCommandEncoder()
                .ok_or_else(|| RenderError::Init("failed to create blit encoder".into()))?;
            // SAFETY: both textures are BGRA8 of equal dims (the filter
            // above) and stay alive until the command buffer completes
            // (the retained one is owned by `self`, the target by the
            // drawable).
            unsafe { blit.copyFromTexture_toTexture(previous, &target) };
            blit.endEncoding();
        }

        let drawable_size = self.layer.drawableSize();
        let load = if is_partial {
            MTLLoadAction::Load
        } else {
            MTLLoadAction::Clear
        };
        let mut canvas = self.open_canvas(
            &cmd_buf,
            &target,
            load,
            drawable_size.width as f32,
            drawable_size.height as f32,
            scale,
        )?;
        self.current_drawable = Some(drawable);
        self.current_command_buffer = Some(cmd_buf);

        if let Some((clip, _)) = partial {
            canvas.push_root_clip(clip);
        }
        Ok(MetalFrame {
            backend: self,
            canvas,
            ended: false,
            partial: is_partial,
            scale,
        })
    }
}

impl ShadowFactory for MetalBackend {
    /// Registers `spec` (nothing is baked, so this cannot fail); identical
    /// specs share one id, like the Direct2D store.
    fn create_shadow(&mut self, spec: &ShadowSpec) -> Result<ShadowId, RenderError> {
        Ok(self.shadows.borrow_mut().register(spec))
    }
}

impl RenderBackend for MetalBackend {
    type Frame<'a> = MetalFrame<'a>;

    fn begin_frame(&mut self, scale: f32) -> Result<Self::Frame<'_>, RenderError> {
        self.open_frame(scale, None)
    }

    /// Spec §1-2: blit the retained frame into the new drawable, then load
    /// it and draw only inside `dirty` (the frame clip). Falls back to a
    /// full frame whenever the retained frame cannot be trusted.
    fn begin_partial_frame(
        &mut self,
        scale: f32,
        dirty: Rect,
    ) -> Result<Self::Frame<'_>, RenderError> {
        let size = self.size();
        let partial = self.last_presented.as_ref().and_then(|r| {
            if r.size_px != size || r.scale != scale {
                return None;
            }
            let clip = partial::dirty_to_px(dirty, scale, size)?;
            Some((clip, r.texture.clone()))
        });
        self.open_frame(scale, partial)
    }

    fn resize(&mut self, width_px: u32, height_px: u32) -> Result<(), RenderError> {
        // Spec §1-3: a resized drawable cannot start from the old pixels.
        self.last_presented = None;
        self.size_px = (width_px, height_px);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.layer
            .setDrawableSize(CGSize::new(width_px as f64, height_px as f64));
        CATransaction::commit();
        Ok(())
    }

    fn font_loader(&self) -> Rc<dyn FontLoader> {
        self.font_loader.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_with_fonts_shares_the_given_loader_so_handles_resolve_alike() {
        let name = "new_with_fonts_shares_the_given_loader_so_handles_resolve_alike";
        let Some(main) = test_support::metal_backend(name) else {
            return;
        };
        let loader = main.coretext_font_loader();
        let handle = loader.terminal_font("Menlo", 13.0).expect("font");
        let sheet = MetalBackend::new_with_fonts(CAMetalLayer::new(), loader.clone())
            .expect("sheet backend");
        assert!(Rc::ptr_eq(&sheet.coretext_font_loader(), &loader));
        assert_eq!(
            sheet.coretext_font_loader().metrics(handle),
            main.coretext_font_loader().metrics(handle),
            "a handle from the main loader means the same font in the sheet"
        );
    }

    #[test]
    fn test_metal_shader_compilation_and_pipeline_creation() {
        let Some(device) =
            test_support::metal_device("test_metal_shader_compilation_and_pipeline_creation")
        else {
            return;
        };

        let shader_src = NSString::from_str(SHADER_SOURCE);
        let library = device
            .newLibraryWithSource_options_error(&shader_src, None)
            .expect("compile MSL shader");

        let solid_pipeline =
            create_pipeline(&device, &library, "solid_vertex", "solid_fragment", false);
        let _ = solid_pipeline.label();

        let textured_pipeline = create_pipeline(
            &device,
            &library,
            "textured_vertex",
            "textured_fragment",
            true,
        );
        let _ = textured_pipeline.label();

        let rounded_rect_pipeline = create_pipeline(
            &device,
            &library,
            "rounded_rect_vertex",
            "rounded_rect_fragment",
            false,
        );
        let _ = rounded_rect_pipeline.label();
    }

    #[test]
    fn test_metal_backend_deterministic_size_tracking() {
        let Some(mut backend) =
            test_support::metal_backend("test_metal_backend_deterministic_size_tracking")
        else {
            return;
        };

        assert_eq!(backend.size(), (0, 0), "initial size is (0, 0)");
        backend.resize(800, 600).expect("resize");
        assert_eq!(
            backend.size(),
            (800, 600),
            "size matches resized width/height"
        );
        backend.resize(1024, 768).expect("resize again");
        assert_eq!(
            backend.size(),
            (1024, 768),
            "size updates deterministically"
        );
    }

    #[test]
    fn test_metal_backend_creation_and_resize() {
        let Some(mut backend) =
            test_support::metal_backend("test_metal_backend_creation_and_resize")
        else {
            return;
        };

        backend.resize(800, 600).expect("resize");
        let size = backend.layer.drawableSize();
        assert_eq!(size.width, 800.0);
        assert_eq!(size.height, 600.0);

        let shadow = backend.create_shadow(&ShadowSpec {
            layers: vec![],
            corner_radius: 0.0,
        });
        let first = shadow.unwrap();
        let again = backend
            .create_shadow(&ShadowSpec {
                layers: vec![],
                corner_radius: 0.0,
            })
            .unwrap();
        assert_eq!(first, again, "identical specs share one id");

        let loader = backend.font_loader();
        let handle = loader.terminal_font("Menlo", 16.0).expect("resolve font");
        let metrics = loader.metrics(handle);
        assert!(metrics.cell_width > 0.0);
    }

    #[test]
    fn test_metal_frame_and_canvas_drawing() {
        use crate::backend::RenderFrame;
        use crate::text_api::{HAlign, TextRun, VAlign};
        use crate::{Bounds, Color};

        let Some(mut backend) = test_support::metal_backend("test_metal_frame_and_canvas_drawing")
        else {
            return;
        };

        backend.resize(200, 100).expect("resize");
        let handle = backend
            .font_loader
            .terminal_font("Menlo", 16.0)
            .expect("load font");

        if let Ok(mut frame) = backend.begin_frame(1.0) {
            let canvas = frame.canvas();
            canvas.clear(Color::rgba(0.1, 0.1, 0.1, 1.0));
            canvas.fill_rect(
                Bounds::new(10.0, 10.0, 50.0, 50.0),
                Color::rgba(1.0, 0.0, 0.0, 1.0),
            );
            canvas.draw_text(&TextRun {
                text: "A",
                font: handle,
                bounds: Bounds::new(10.0, 10.0, 30.0, 30.0),
                color: Color::rgba(1.0, 1.0, 1.0, 1.0),
                h_align: HAlign::Leading,
                v_align: VAlign::Top,
                wrap: false,
                clip: false,
                color_glyphs: false,
            });
            canvas.stroke_rect(
                Bounds::new(60.0, 10.0, 100.0, 50.0),
                Color::rgba(0.0, 1.0, 0.0, 0.8),
                2.0,
            );
            frame.end_frame().expect("end_frame");
        }
    }
}
