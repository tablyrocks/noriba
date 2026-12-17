//! `D2dCanvas`: the Direct2D implementation of `Canvas` (spec §4.2).
//!
//! Every op issues the same D2D call sequence (same parameters) as the
//! pre-migration code it replaces, so migrating a call site moves no
//! pixel: `push_clip(BottomRounded)` is the former gallery `push_body_clip`,
//! `stroke_arc` is `spinner.rs`, the gradient fill is `preview_card.rs`,
//! `draw_shadow` is `ElevationShadow::draw`.
//!
//! Ops are infallible (D5): a failed brush / geometry / layer skips the op
//! and records the first error, which `D2dFrame::end_frame` returns
//! instead of presenting (D18).

use std::collections::HashMap;
use std::hash::BuildHasherDefault;
use std::mem::ManuallyDrop;

use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN,
    D2D1_GRADIENT_STOP,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT,
    D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_BUFFER_PRECISION_8BPC_UNORM,
    D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED, D2D1_COLOR_SPACE_SRGB,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_EXTEND_MODE_CLAMP, D2D1_LAYER_OPTIONS1_NONE,
    D2D1_LAYER_PARAMETERS1, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, ID2D1DeviceContext, ID2D1Geometry, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL;
use windows::core::Interface;
use windows_numerics::{Matrix3x2, Vector2};

use super::bake::BakeContext;
use super::fonts::DWriteFontLoader;
use super::glyph_cache::D2dGlyphCache;
use super::layer_cache::LayerAccess;
use super::shadow::{ShadowStore, draw_layers};
use crate::{
    Affine, Bounds, Canvas, ClipShape, Color, LayerRequest, Paint, Point, ShadowId, TextRun,
};

/// Brush-cache cap. When full, the cache is flushed and restarted before
/// the next insert — the same flush-and-restart policy the old D2D-typed
/// `GridPainter` used for its RGB brushes. D2D keeps its own reference to any brush a
/// batched draw still needs, so a mid-frame flush is safe.
const MAX_BRUSHES: usize = 1024;

/// Brush-cache key: the bit patterns of `r, g, b, a` packed into one
/// `u128` (bit-exact, so two colours share a brush only when all four
/// f32s are identical).
fn brush_key(c: Color) -> u128 {
    (c.r.to_bits() as u128)
        | ((c.g.to_bits() as u128) << 32)
        | ((c.b.to_bits() as u128) << 64)
        | ((c.a.to_bits() as u128) << 96)
}

/// Multiply-xorshift hasher for `brush_key` values. The keys are not
/// attacker-controlled, so SipHash's DoS resistance buys nothing on this
/// per-op hot path (one lookup per fill / stroke / glyph).
#[derive(Default)]
struct BrushKeyHasher(u64);

impl std::hash::Hasher for BrushKeyHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn write_u128(&mut self, n: u128) {
        let mixed = (n as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ ((n >> 64) as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
        self.0 = mixed ^ (mixed >> 29);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// Solid-colour brushes keyed by the bit pattern of `r, g, b, a`. Owned
/// by `D2dBackend` and lent to each frame's canvas.
#[derive(Default)]
pub(crate) struct BrushCache {
    map: HashMap<u128, ID2D1SolidColorBrush, BuildHasherDefault<BrushKeyHasher>>,
    /// The most recently returned brush. Consecutive ops very often share
    /// a colour (a run of same-coloured glyphs, a widget's fill then its
    /// label), so this skips the map entirely for them. Survives a flush
    /// of `map`: it holds its own reference to a still-valid brush.
    last: Option<(u128, ID2D1SolidColorBrush)>,
}

impl BrushCache {
    /// Drops every brush, `last` included: they belong to a device context
    /// that is gone.
    pub(crate) fn drop_device_resources(&mut self) {
        self.map.clear();
        self.last = None;
    }

    fn get(
        &mut self,
        ctx: &ID2D1DeviceContext,
        c: Color,
    ) -> windows::core::Result<&ID2D1SolidColorBrush> {
        let key = brush_key(c);
        let last_matches = matches!(&self.last, Some((k, _)) if *k == key);
        if !last_matches {
            let brush = match self.map.get(&key) {
                Some(brush) => brush.clone(),
                None => {
                    // SAFETY: plain COM factory call on a live context with
                    // a well-formed colour struct.
                    let brush = unsafe { ctx.CreateSolidColorBrush(&color_f(c), None) }?;
                    if self.map.len() >= MAX_BRUSHES {
                        self.map.clear();
                    }
                    self.map.insert(key, brush.clone());
                    brush
                }
            };
            self.last = Some((key, brush));
        }
        Ok(&self.last.as_ref().expect("`last` is set above").1)
    }
}

/// What one `push_clip` put on the D2D context, so `pop_clip` / frame
/// unwinding undo exactly that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClipEntry {
    Axis,
    AxisPlusLayer,
    /// Nothing was pushed (geometry creation failed); popping consumes it.
    Skipped,
}

fn color_f(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

fn rect_f(b: Bounds) -> D2D_RECT_F {
    D2D_RECT_F {
        left: b.left,
        top: b.top,
        right: b.right,
        bottom: b.bottom,
    }
}

/// Records `msg` as the frame's deferred error if none is set yet; only
/// the first error is kept and warned about (spec §4.2).
fn record(error: &mut Option<String>, msg: String) {
    if error.is_none() {
        tracing::warn!(error = %msg, "canvas op failed; frame will not present");
        *error = Some(msg);
    }
}

/// Encode a grapheme cluster string into UTF-16 using `stack_buf` when length <= 32,
/// only spilling to `heap_buf` for abnormally long clusters.
pub(crate) fn encode_cluster_utf16<'a>(
    text: &str,
    stack_buf: &'a mut [u16; 32],
    heap_buf: &'a mut Option<Vec<u16>>,
) -> &'a [u16] {
    let mut len = 0;
    for u in text.encode_utf16() {
        if len < stack_buf.len() && heap_buf.is_none() {
            stack_buf[len] = u;
            len += 1;
        } else {
            let v = heap_buf.get_or_insert_with(|| {
                let mut vec = Vec::with_capacity(text.len());
                vec.extend_from_slice(&stack_buf[..len]);
                vec
            });
            v.push(u);
        }
    }
    if let Some(h) = heap_buf.as_deref() {
        h
    } else {
        &stack_buf[..len]
    }
}

/// One frame's Direct2D canvas. Borrows the backend's context, fonts,
/// shadow store, brush cache, glyph cache, glyph bake context and layer
/// store for the frame's lifetime.
pub struct D2dCanvas<'a> {
    pub(super) ctx: &'a ID2D1DeviceContext,
    fonts: &'a DWriteFontLoader,
    shadows: &'a ShadowStore,
    brushes: &'a mut BrushCache,
    glyphs: &'a mut D2dGlyphCache,
    bake: &'a BakeContext,
    /// The layer store and its bake context; `None` on a canvas that is
    /// itself baking a layer (a nested layer is drawn directly).
    pub(super) layers: Option<LayerAccess<'a>>,
    clips: Vec<ClipEntry>,
    /// The transform `Canvas::transform` reports (page DIPs).
    pub(super) transform: Affine,
    /// Page DIP that maps to the context's (0, 0): `(0, 0)` on a frame,
    /// a layer's top-left while baking it (a whole number of pixels).
    origin: (f32, f32),
    pub(super) dpi_scale: f32,
    error: Option<String>,
}

impl<'a> D2dCanvas<'a> {
    pub(crate) fn new(
        ctx: &'a ID2D1DeviceContext,
        fonts: &'a DWriteFontLoader,
        shadows: &'a ShadowStore,
        brushes: &'a mut BrushCache,
        glyphs: &'a mut D2dGlyphCache,
        bake: &'a BakeContext,
        dpi_scale: f32,
    ) -> Self {
        // SAFETY: reset context transform to identity to match initial canvas state.
        unsafe { ctx.SetTransform(&Matrix3x2::identity()) };
        Self {
            ctx,
            fonts,
            shadows,
            brushes,
            glyphs,
            bake,
            layers: None,
            clips: Vec::new(),
            transform: Affine::IDENTITY,
            origin: (0.0, 0.0),
            dpi_scale,
            error: None,
        }
    }

    /// Lends this canvas the layer store (`draw_cached_layer` then caches).
    pub(crate) fn with_layers(mut self, layers: LayerAccess<'a>) -> Self {
        self.layers = Some(layers);
        self
    }

    /// A canvas drawing on `ctx` (a layer bake context at `parent`'s DPI)
    /// with page DIP `origin` at the context's (0, 0). It shares `parent`'s
    /// fonts, shadows, brushes and glyph cache (glyphs still bake on the
    /// glyph bake context), starts from `parent`'s transform and caches no
    /// nested layer.
    pub(crate) fn for_bake<'b>(
        ctx: &'b ID2D1DeviceContext,
        parent: &'b mut D2dCanvas<'_>,
        origin: (f32, f32),
    ) -> D2dCanvas<'b> {
        let canvas = D2dCanvas {
            ctx,
            fonts: parent.fonts,
            shadows: parent.shadows,
            brushes: &mut *parent.brushes,
            glyphs: &mut *parent.glyphs,
            bake: parent.bake,
            layers: None,
            clips: Vec::new(),
            transform: parent.transform,
            origin,
            dpi_scale: parent.dpi_scale,
            error: None,
        };
        canvas.apply_transform();
        canvas
    }

    /// The transform the context draws with: `transform`, then the shift
    /// that puts `origin` at the context's (0, 0).
    pub(super) fn device_transform(&self) -> Affine {
        if self.origin == (0.0, 0.0) {
            return self.transform;
        }
        self.transform.then(&Affine::scale_translate(
            1.0,
            -self.origin.0,
            -self.origin.1,
        ))
    }

    /// Sets the context's transform to `device_transform()`.
    pub(super) fn apply_transform(&self) {
        let t = self.device_transform();
        // SAFETY: plain COM setter on the live context.
        unsafe {
            self.ctx.SetTransform(&Matrix3x2 {
                M11: t.m11,
                M12: t.m12,
                M21: t.m21,
                M22: t.m22,
                M31: t.dx,
                M32: t.dy,
            });
        }
    }

    /// Ends the frame for the layer store: drops the layers this frame did
    /// not draw.
    pub(crate) fn end_layer_frame(&mut self) {
        if let Some(layers) = self.layers.as_mut() {
            layers.store.end_frame();
        }
    }

    /// Records `msg` as this canvas's deferred error (first one wins).
    pub(super) fn record_error(&mut self, msg: String) {
        record(&mut self.error, msg);
    }

    pub(crate) fn context(&self) -> &'a ID2D1DeviceContext {
        self.ctx
    }

    /// Pops every clip still on the stack (innermost first) and returns
    /// how many there were. Called before `EndDraw`: an unbalanced push
    /// left on the context would make the next `BeginDraw` fail forever.
    pub(crate) fn unwind_clips(&mut self) -> usize {
        let n = self.clips.len();
        while let Some(entry) = self.clips.pop() {
            self.pop_entry(entry);
        }
        n
    }

    /// Takes the first deferred error, if any.
    pub(crate) fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }

    fn pop_entry(&self, entry: ClipEntry) {
        // SAFETY: each entry mirrors exactly what its push put on the
        // context, and entries are popped in reverse push order.
        unsafe {
            match entry {
                ClipEntry::Axis => self.ctx.PopAxisAlignedClip(),
                ClipEntry::AxisPlusLayer => {
                    self.ctx.PopLayer();
                    self.ctx.PopAxisAlignedClip();
                }
                ClipEntry::Skipped => {}
            }
        }
    }

    /// The former gallery `push_body_clip` (`rounded_rect.rs`), verbatim: a
    /// rounded-rect geometric layer extended UP by `radius` (so its top
    /// corners fall outside) under an axis clip pinned to `bounds`.
    fn push_bottom_rounded(&mut self, bounds: Bounds, radius_px: f32) {
        let axis = D2D_RECT_F {
            left: bounds.left,
            top: bounds.top,
            right: bounds.right,
            bottom: bounds.bottom,
        };
        let extended = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: bounds.left,
                top: bounds.top - radius_px,
                right: bounds.right,
                bottom: bounds.bottom,
            },
            radiusX: radius_px,
            radiusY: radius_px,
        };
        // Build the geometry BEFORE pushing anything so a failure here
        // leaves the context's clip stack untouched.
        // SAFETY: plain COM factory calls on the live context's factory.
        let base_geo: windows::core::Result<ID2D1Geometry> = unsafe {
            self.ctx
                .GetFactory()
                .and_then(|factory| factory.CreateRoundedRectangleGeometry(&extended))
                .and_then(|g| g.cast())
        };
        let base_geo = match base_geo {
            Ok(g) => g,
            Err(e) => {
                record(
                    &mut self.error,
                    format!("push_clip(BottomRounded) geometry: {e}"),
                );
                self.clips.push(ClipEntry::Skipped);
                return;
            }
        };
        let mut params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: axis,
            geometricMask: ManuallyDrop::new(Some(base_geo)),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            // D2D row-vector identity (windows_numerics 0.3 has no
            // `identity()` constructor).
            maskTransform: Matrix3x2 {
                M11: 1.0,
                M12: 0.0,
                M21: 0.0,
                M22: 1.0,
                M31: 0.0,
                M32: 0.0,
            },
            opacity: 1.0,
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        // SAFETY: `params` is fully initialised; D2D takes its own
        // reference to the geometry in PushLayer, so the struct's
        // reference is released right after (total ref count back to one,
        // D2D's, until the matching PopLayer).
        unsafe {
            self.ctx
                .PushAxisAlignedClip(&axis, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.ctx.PushLayer(&params, None);
            ManuallyDrop::drop(&mut params.geometricMask);
            ManuallyDrop::drop(&mut params.opacityBrush);
        }
        self.clips.push(ClipEntry::AxisPlusLayer);
    }
}

impl Canvas for D2dCanvas<'_> {
    fn clear(&mut self, color: Color) {
        // SAFETY: plain COM call on the context inside BeginDraw/EndDraw.
        unsafe { self.ctx.Clear(Some(&color_f(color))) };
    }

    fn fill_rect(&mut self, bounds: Bounds, color: Color) {
        match self.brushes.get(self.ctx, color) {
            // SAFETY: brush created on this context; rect outlives the call.
            Ok(brush) => unsafe { self.ctx.FillRectangle(&rect_f(bounds), brush) },
            Err(e) => record(&mut self.error, format!("fill_rect brush: {e}")),
        }
    }

    fn stroke_rect(&mut self, bounds: Bounds, color: Color, width: f32) {
        match self.brushes.get(self.ctx, color) {
            // SAFETY: brush created on this context; rect outlives the call.
            Ok(brush) => unsafe { self.ctx.DrawRectangle(&rect_f(bounds), brush, width, None) },
            Err(e) => record(&mut self.error, format!("stroke_rect brush: {e}")),
        }
    }

    fn fill_rounded_rect(&mut self, bounds: Bounds, radius: f32, paint: &Paint) {
        let rounded = D2D1_ROUNDED_RECT {
            rect: rect_f(bounds),
            radiusX: radius,
            radiusY: radius,
        };
        match paint {
            Paint::Solid(color) => match self.brushes.get(self.ctx, *color) {
                // SAFETY: brush created on this context.
                Ok(brush) => unsafe { self.ctx.FillRoundedRectangle(&rounded, brush) },
                Err(e) => record(&mut self.error, format!("fill_rounded_rect brush: {e}")),
            },
            Paint::LinearGradient { start, end, stops } => {
                let stops: Vec<D2D1_GRADIENT_STOP> = stops
                    .iter()
                    .map(|s| D2D1_GRADIENT_STOP {
                        position: s.offset,
                        color: color_f(s.color),
                    })
                    .collect();
                // SAFETY: the 6-arg ID2D1DeviceContext overload (same as
                // `preview_card.rs`); all inputs outlive the calls.
                let brush = unsafe {
                    self.ctx
                        .CreateGradientStopCollection(
                            &stops,
                            D2D1_COLOR_SPACE_SRGB,
                            D2D1_COLOR_SPACE_SRGB,
                            D2D1_BUFFER_PRECISION_8BPC_UNORM,
                            D2D1_EXTEND_MODE_CLAMP,
                            D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
                        )
                        .and_then(|collection| {
                            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                                startPoint: Vector2 {
                                    X: start.x,
                                    Y: start.y,
                                },
                                endPoint: Vector2 { X: end.x, Y: end.y },
                            };
                            self.ctx
                                .CreateLinearGradientBrush(&props, None, &collection)
                        })
                };
                match brush {
                    // SAFETY: brush created on this context.
                    Ok(brush) => unsafe { self.ctx.FillRoundedRectangle(&rounded, &brush) },
                    Err(e) => record(&mut self.error, format!("linear gradient brush: {e}")),
                }
            }
        }
    }

    fn stroke_rounded_rect(&mut self, bounds: Bounds, radius: f32, color: Color, width: f32) {
        let rounded = D2D1_ROUNDED_RECT {
            rect: rect_f(bounds),
            radiusX: radius,
            radiusY: radius,
        };
        match self.brushes.get(self.ctx, color) {
            // SAFETY: brush created on this context.
            Ok(brush) => unsafe { self.ctx.DrawRoundedRectangle(&rounded, brush, width, None) },
            Err(e) => record(&mut self.error, format!("stroke_rounded_rect brush: {e}")),
        }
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
        // Geometry build copied from `spinner.rs`.
        let (cx, cy) = (center.x, center.y);
        let start_angle = start_rad;
        let end_angle = start_rad + sweep_rad;
        let start = Vector2 {
            X: cx + radius * start_angle.cos(),
            Y: cy + radius * start_angle.sin(),
        };
        let end = Vector2 {
            X: cx + radius * end_angle.cos(),
            Y: cy + radius * end_angle.sin(),
        };
        // SAFETY: plain COM calls on the context's factory; the sink is
        // closed before the geometry is used.
        let geometry: windows::core::Result<ID2D1Geometry> = unsafe {
            (|| {
                let factory = self.ctx.GetFactory()?;
                let path = factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(start, D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: end,
                    size: D2D_SIZE_F {
                        width: radius,
                        height: radius,
                    },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: if sweep_rad > std::f32::consts::PI {
                        D2D1_ARC_SIZE_LARGE
                    } else {
                        D2D1_ARC_SIZE_SMALL
                    },
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                path.cast()
            })()
        };
        let geometry = match geometry {
            Ok(g) => g,
            Err(e) => {
                record(&mut self.error, format!("stroke_arc geometry: {e}"));
                return;
            }
        };
        match self.brushes.get(self.ctx, color) {
            // SAFETY: geometry and brush created on this context's device.
            Ok(brush) => unsafe { self.ctx.DrawGeometry(&geometry, brush, width, None) },
            Err(e) => record(&mut self.error, format!("stroke_arc brush: {e}")),
        }
    }

    fn draw_text(&mut self, run: &TextRun<'_>) {
        if run.text.is_empty() {
            return;
        }
        let mut options = D2D1_DRAW_TEXT_OPTIONS_NONE;
        if run.clip {
            options |= D2D1_DRAW_TEXT_OPTIONS_CLIP;
        }
        if run.color_glyphs {
            options |= D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT;
        }
        let mut stack_buf = [0u16; 32];
        let mut heap_buf = None;
        let wide = encode_cluster_utf16(run.text, &mut stack_buf, &mut heap_buf);
        let ctx = self.ctx;
        let brushes = &mut *self.brushes;
        let error = &mut self.error;
        let drawn =
            self.fonts
                .with_format(
                    run.font,
                    run.h_align,
                    run.v_align,
                    run.wrap,
                    |format| match brushes.get(ctx, run.color) {
                        // SAFETY: format / brush are live COM objects; `wide` and
                        // the layout rect outlive the call.
                        Ok(brush) => unsafe {
                            ctx.DrawText(
                                wide,
                                format,
                                &rect_f(run.bounds),
                                brush,
                                options,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        },
                        Err(e) => record(error, format!("draw_text brush: {e}")),
                    },
                );
        if let Err(e) = drawn {
            record(&mut self.error, format!("draw_text format: {e}"));
        }
    }

    /// Draws the glyph from the glyph cache (baked on first use); runs the
    /// cache does not handle, or a failed bake, fall back to `draw_text`.
    fn draw_grid_glyph(&mut self, run: &TextRun<'_>) {
        let drawn = self.glyphs.draw(
            self.ctx,
            self.bake,
            self.fonts,
            run,
            self.device_transform(),
            self.dpi_scale,
        );
        if !drawn {
            self.draw_text(run);
        }
    }

    fn draw_cached_layer(
        &mut self,
        req: LayerRequest,
        bounds: Bounds,
        draw: &mut dyn FnMut(&mut dyn Canvas),
    ) {
        super::layer_cache::draw_cached_layer(self, req, bounds, draw);
    }

    fn draw_shadow(&mut self, shadow: ShadowId, bounds: Bounds) {
        match self.shadows.get(shadow) {
            Some(layers) => draw_layers(self.ctx, layers, bounds),
            None => record(&mut self.error, format!("draw_shadow: unknown {shadow:?}")),
        }
    }

    fn push_clip(&mut self, clip: ClipShape) {
        match clip {
            ClipShape::Rect {
                bounds,
                antialiased,
            } => {
                let mode = if antialiased {
                    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE
                } else {
                    D2D1_ANTIALIAS_MODE_ALIASED
                };
                // SAFETY: plain COM call; paired with a pop via `clips`.
                unsafe { self.ctx.PushAxisAlignedClip(&rect_f(bounds), mode) };
                self.clips.push(ClipEntry::Axis);
            }
            ClipShape::BottomRounded { bounds, radius } => {
                self.push_bottom_rounded(bounds, radius);
            }
        }
    }

    fn pop_clip(&mut self) {
        match self.clips.pop() {
            Some(entry) => self.pop_entry(entry),
            None => record(
                &mut self.error,
                "pop_clip without a matching push_clip".to_string(),
            ),
        }
    }

    fn transform(&self) -> Affine {
        self.transform
    }

    fn set_transform(&mut self, t: Affine) {
        self.transform = t;
        self.apply_transform();
    }

    fn dpi_scale(&self) -> f32 {
        self.dpi_scale
    }
}

#[cfg(test)]
mod tests {
    use super::{brush_key, encode_cluster_utf16};
    use crate::Color;

    /// Two colours share a cached brush only when all four channels are
    /// bit-identical — the same rule as the former `[u32; 4]` key.
    #[test]
    fn brush_key_is_bit_exact_per_channel() {
        let base = Color::rgba(0.25, 0.5, 0.75, 1.0);
        assert_eq!(
            brush_key(base),
            brush_key(Color::rgba(0.25, 0.5, 0.75, 1.0))
        );
        for other in [
            Color::rgba(0.5, 0.25, 0.75, 1.0),
            Color::rgba(0.25, 0.5, 0.75, 0.5),
            Color::rgba(0.25, 0.75, 0.5, 1.0),
            Color::rgba(1.0, 0.5, 0.75, 0.25),
        ] {
            assert_ne!(brush_key(base), brush_key(other), "{other:?}");
        }
        assert_ne!(
            brush_key(Color::rgba(0.0, 0.0, 0.0, 1.0)),
            brush_key(Color::rgba(-0.0, 0.0, 0.0, 1.0))
        );
    }

    #[test]
    fn encode_cluster_utf16_stack_and_fallback() {
        let mut stack_buf = [0u16; 32];
        let mut heap_buf = None;

        // Standard emoji cluster (e.g. 🎉)
        let s = encode_cluster_utf16("🎉", &mut stack_buf, &mut heap_buf);
        assert_eq!(s, &[0xD83C, 0xDF89]);
        assert!(heap_buf.is_none());

        // ZWJ family sequence (👨‍👩‍👧‍👦 = 7 chars, 11 UTF-16 code units)
        let s = encode_cluster_utf16("👨‍👩‍👧‍👦", &mut stack_buf, &mut heap_buf);
        assert_eq!(s.len(), 11);
        assert!(heap_buf.is_none());

        // Extremely long cluster (> 32 code units) triggers heap fallback
        let long_cluster = "a".repeat(35);
        let s = encode_cluster_utf16(&long_cluster, &mut stack_buf, &mut heap_buf);
        assert_eq!(s.len(), 35);
        assert!(heap_buf.is_some());
    }

    /// Single-scalar clusters (the per-cell common case): BMP scalars are
    /// one code unit, astral scalars a surrogate pair. Replaces the test of
    /// the removed `encode_char_utf16` (it lived beside `TextEngine`).
    #[test]
    fn encode_cluster_utf16_handles_bmp_and_astral_scalars() {
        let mut stack_buf = [0u16; 32];
        let mut heap_buf = None;
        assert_eq!(
            encode_cluster_utf16("A", &mut stack_buf, &mut heap_buf),
            &[0x0041]
        );
        let mut heap_buf = None;
        assert_eq!(
            encode_cluster_utf16("漢", &mut stack_buf, &mut heap_buf),
            &[0x6F22]
        );
        let mut heap_buf = None;
        assert_eq!(
            encode_cluster_utf16("🦀", &mut stack_buf, &mut heap_buf),
            &[0xD83E, 0xDD80]
        );
        assert!(heap_buf.is_none());
    }
}
