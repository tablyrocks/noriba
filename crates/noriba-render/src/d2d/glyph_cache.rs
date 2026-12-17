//! Direct2D glyph cache (spec v0.5.10 §2): terminal-grid glyphs
//! (`Canvas::draw_grid_glyph`) are rasterized once on the backend's glyph
//! `BakeContext` into premultiplied BGRA bitmaps and then drawn with
//! `DrawBitmap` (a colour-emoji `DrawText` costs ~1.8 ms, a bitmap draw
//! microseconds).
//!
//! A bitmap covers the glyph's ink (the layout box plus its overhangs), so
//! a glyph that overhangs its cell is not clipped; a `clip` run is baked
//! with the same `CLIP` option over its cell only. The bitmap's top-left is
//! a whole device-pixel offset from the cell's top-left, so the glyph is
//! rasterized at the same sub-pixel phase as a direct `DrawText` at a
//! pixel-snapped cell, and is pasted 1:1 with nearest-neighbour sampling.

use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_COLOR_F, D2D1_COLORMATRIX_ALPHA_MODE_STRAIGHT, D2D1_COMPOSITE_MODE_SOURCE_COPY,
};
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1ArithmeticComposite, CLSID_D2D1ColorMatrix,
    D2D1_ARITHMETICCOMPOSITE_PROP_COEFFICIENTS, D2D1_COLORMATRIX_PROP_ALPHA_MODE,
    D2D1_COLORMATRIX_PROP_COLOR_MATRIX, D2D1_DRAW_TEXT_OPTIONS, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_PROPERTY_TYPE_ENUM,
    D2D1_PROPERTY_TYPE_MATRIX_5X4, D2D1_PROPERTY_TYPE_VECTOR4, ID2D1Bitmap1, ID2D1DeviceContext,
    ID2D1Effect, ID2D1Image,
};
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows_numerics::{Matrix3x2, Vector2};

use super::bake::BakeContext;
use super::bake_failures::{BakeFailures, FailureNote};
use super::canvas::encode_cluster_utf16;
use super::fonts::DWriteFontLoader;
use crate::two_gen_cache::TwoGenCache;
use crate::{Affine, Color, FontHandle, HAlign, TextRun, VAlign};

/// Entries per generation (the same starting point as the Metal cache).
const GLYPH_CACHE_PER_GEN: usize = 2_048;
/// Upper bound on the baked pixels the cache holds in total (64 MiB of
/// BGRA). `TwoGenCache` caps each of its two generations, so each gets half.
const GLYPH_CACHE_PIXEL_BUDGET: u64 = 16 * 1024 * 1024;
/// Device pixels added on every side of the overhang box: antialiasing and
/// the baseline snap can reach about one pixel past the glyph's black box.
const INK_MARGIN_PX: i32 = 2;
/// A glyph bitmap larger than this on either side is drawn directly instead.
const MAX_BITMAP_SIDE_PX: i32 = 4_096;

#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct GlyphKey {
    pub text: Box<str>,
    pub font: FontHandle,
    /// RGBA8.
    pub color: u32,
    pub color_glyphs: bool,
    pub clip: bool,
    /// Bounds width in device pixels (after transform scale x dpi).
    pub cell_w_px: u32,
    pub cell_h_px: u32,
    /// `f32::to_bits` of the effective device scale on x (dpi x transform).
    pub scale_x_bits: u32,
    pub scale_y_bits: u32,
}

pub(crate) struct CachedGlyph {
    pub bitmap: ID2D1Bitmap1,
    pub size_px: (u32, u32),
    /// Device-pixel offset of the bitmap's top-left from the cell's snapped top-left
    /// (negative when the glyph overhangs left / up).
    pub offset_px: (i32, i32),
}

pub(crate) struct D2dGlyphCache {
    cache: TwoGenCache<GlyphKey, CachedGlyph>,
    bakes: u64,
    /// Failed bakes; once it gives up every glyph is drawn directly.
    failures: BakeFailures,
    /// Created on the glyph bake context by the first bake.
    extract: Option<AlphaExtract>,
}

/// Packs a colour into RGBA8 (red in the top byte).
fn rgba8(c: Color) -> u32 {
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    (ch(c.r) << 24) | (ch(c.g) << 16) | (ch(c.b) << 8) | ch(c.a)
}

/// The run's ink box in device pixels relative to the cell's top-left,
/// `(x0, y0, x1, y1)`; `None` when it is empty or implausibly large.
/// `overhang` is DirectWrite's `(left, top, right, bottom)` in DIPs.
fn ink_box_px(
    clip: bool,
    cell_dip: (f32, f32),
    overhang: (f32, f32, f32, f32),
    scale: (f32, f32),
) -> Option<(i32, i32, i32, i32)> {
    let (w, h) = cell_dip;
    let (sx, sy) = scale;
    // A value a float error away from an integer must not add a pixel.
    let ceil = |v: f32| (v - 1e-3).ceil() as i32;
    let floor = |v: f32| (v + 1e-3).floor() as i32;
    let (x0, y0, x1, y1) = if clip {
        (0, 0, ceil(w * sx), ceil(h * sy))
    } else {
        let (left, top, right, bottom) = overhang;
        (
            floor(-left * sx) - INK_MARGIN_PX,
            floor(-top * sy) - INK_MARGIN_PX,
            ceil((w + right) * sx) + INK_MARGIN_PX,
            ceil((h + bottom) * sy) + INK_MARGIN_PX,
        )
    };
    let (bw, bh) = (x1 - x0, y1 - y0);
    if bw <= 0 || bh <= 0 || bw > MAX_BITMAP_SIDE_PX || bh > MAX_BITMAP_SIDE_PX {
        return None;
    }
    Some((x0, y0, x1, y1))
}

fn matrix(t: Affine) -> Matrix3x2 {
    Matrix3x2 {
        M11: t.m11,
        M12: t.m12,
        M21: t.m21,
        M22: t.m22,
        M31: t.dx,
        M32: t.dy,
    }
}

/// One glyph's draw on the bake context: its layout and brush colour, the
/// `DrawText` options, the device scale and the device pixel of the
/// bitmap's top-left relative to the layout box's top-left.
struct GlyphDraw<'a> {
    layout: &'a IDWriteTextLayout,
    color: D2D1_COLOR_F,
    options: D2D1_DRAW_TEXT_OPTIONS,
    scale: (f32, f32),
    origin_px: (i32, i32),
}

impl GlyphDraw<'_> {
    /// Bakes the glyph over an opaque grey background of level `bg`.
    fn draw_over(
        &self,
        bake: &BakeContext,
        size_px: (u32, u32),
        bg: f32,
    ) -> Result<ID2D1Bitmap1, String> {
        let mut brush_error = None;
        let bitmap = bake.bake(size_px, |bctx| {
            // SAFETY: plain COM calls on the bake context inside its draw;
            // the layout and brush outlive them. The layout box's top-left
            // lands on device pixel `-origin_px` of the bitmap.
            unsafe {
                bctx.Clear(Some(&D2D1_COLOR_F {
                    r: bg,
                    g: bg,
                    b: bg,
                    a: 1.0,
                }));
                bctx.SetTransform(&Matrix3x2 {
                    M11: self.scale.0,
                    M12: 0.0,
                    M21: 0.0,
                    M22: self.scale.1,
                    M31: -self.origin_px.0 as f32,
                    M32: -self.origin_px.1 as f32,
                });
                match bctx.CreateSolidColorBrush(&self.color, None) {
                    Ok(brush) => bctx.DrawTextLayout(
                        Vector2 { X: 0.0, Y: 0.0 },
                        self.layout,
                        &brush,
                        self.options,
                    ),
                    Err(e) => brush_error = Some(e),
                }
                bctx.SetTransform(&Matrix3x2::identity());
            }
        });
        let bitmap = bitmap.map_err(|e| format!("glyph bake: {e}"))?;
        match brush_error {
            Some(e) => Err(format!("glyph brush: {e}")),
            None => Ok(bitmap),
        }
    }
}

/// `D2D1_COLORMATRIX` rows are the input channels (r, g, b, a, offset) and
/// columns the output channels (r, g, b, a). Over black the pixel is the
/// glyph's premultiplied colour: keep rgb and copy red into alpha.
#[rustfmt::skip]
const ON_BLACK_MATRIX: [f32; 20] = [
    1.0, 0.0, 0.0, 1.0,
    0.0, 1.0, 0.0, 0.0,
    0.0, 0.0, 1.0, 0.0,
    0.0, 0.0, 0.0, 0.0,
    0.0, 0.0, 0.0, 0.0,
];
/// Over white: `(0, 0, 0, 1 - red)`.
#[rustfmt::skip]
const ON_WHITE_MATRIX: [f32; 20] = [
    0.0, 0.0, 0.0, -1.0,
    0.0, 0.0, 0.0, 0.0,
    0.0, 0.0, 0.0, 0.0,
    0.0, 0.0, 0.0, 0.0,
    0.0, 0.0, 0.0, 1.0,
];

fn f32_bytes(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Effect graph that turns a glyph drawn over opaque black (`B`) and over
/// opaque white (`W`) into the premultiplied glyph `(B.rgb, B.r + 1 - W.r)`:
/// with coverage `a` and colour `c`, `B = a c` and `W = a c + 1 - a`, so
/// `B.r + 1 - W.r = a` for any colour (colour-font layers included). Every
/// intermediate value stays within 0..=1.
struct AlphaExtract {
    on_black: ID2D1Effect,
    on_white: ID2D1Effect,
    sum: ID2D1Effect,
}

impl AlphaExtract {
    /// SAFETY: `ctx` must be a live device context; the effects can only
    /// be drawn on it.
    unsafe fn new(ctx: &ID2D1DeviceContext) -> windows::core::Result<Self> {
        let matrix = |m: &[f32; 20]| -> windows::core::Result<ID2D1Effect> {
            // SAFETY: plain COM factory / property calls on live objects.
            unsafe {
                let e = ctx.CreateEffect(&CLSID_D2D1ColorMatrix)?;
                e.SetValue(
                    D2D1_COLORMATRIX_PROP_COLOR_MATRIX.0 as u32,
                    D2D1_PROPERTY_TYPE_MATRIX_5X4,
                    &f32_bytes(m),
                )?;
                // STRAIGHT applies the matrix to the values as they are and does
                // not premultiply the output (PREMULTIPLIED would do both).
                e.SetValue(
                    D2D1_COLORMATRIX_PROP_ALPHA_MODE.0 as u32,
                    D2D1_PROPERTY_TYPE_ENUM,
                    &(D2D1_COLORMATRIX_ALPHA_MODE_STRAIGHT.0 as u32).to_le_bytes(),
                )?;
                Ok(e)
            }
        };
        let on_black = matrix(&ON_BLACK_MATRIX)?;
        let on_white = matrix(&ON_WHITE_MATRIX)?;
        // SAFETY: plain COM factory / property calls on live objects.
        unsafe {
            let sum = ctx.CreateEffect(&CLSID_D2D1ArithmeticComposite)?;
            // C1 * src * dst + C2 * src + C3 * dst + C4 = src + dst.
            sum.SetValue(
                D2D1_ARITHMETICCOMPOSITE_PROP_COEFFICIENTS.0 as u32,
                D2D1_PROPERTY_TYPE_VECTOR4,
                &f32_bytes(&[0.0, 1.0, 1.0, 0.0]),
            )?;
            sum.SetInput(0, &on_black.GetOutput()?, false);
            sum.SetInput(1, &on_white.GetOutput()?, false);
            Ok(Self {
                on_black,
                on_white,
                sum,
            })
        }
    }

    /// The premultiplied glyph recovered from the two bitmaps.
    ///
    /// SAFETY: both bitmaps must belong to the effects' device.
    unsafe fn image(
        &self,
        on_black: &ID2D1Bitmap1,
        on_white: &ID2D1Bitmap1,
    ) -> windows::core::Result<ID2D1Image> {
        // SAFETY: plain COM calls on live effects and bitmaps.
        unsafe {
            self.on_black.SetInput(0, on_black, true);
            self.on_white.SetInput(0, on_white, true);
            self.sum.GetOutput()
        }
    }

    /// Drops the effects' references to the last pair of bitmaps.
    fn release_inputs(&self) {
        // SAFETY: plain COM calls on live effects.
        unsafe {
            self.on_black.SetInput(0, None::<&ID2D1Image>, true);
            self.on_white.SetInput(0, None::<&ID2D1Image>, true);
        }
    }
}

impl D2dGlyphCache {
    pub(crate) fn new() -> Self {
        Self {
            cache: TwoGenCache::new(GLYPH_CACHE_PER_GEN, GLYPH_CACHE_PIXEL_BUDGET / 2),
            bakes: 0,
            failures: BakeFailures::default(),
            extract: None,
        }
    }

    pub(crate) fn clear(&mut self) {
        self.cache.clear();
    }

    /// Drops everything bound to a device that is gone: the baked bitmaps and
    /// the alpha-extraction effects of the old glyph bake context. The bake
    /// counter stays monotonic, and a failure run on the old device does not
    /// carry over to the new one.
    pub(crate) fn drop_device_resources(&mut self) {
        self.cache.clear();
        self.extract = None;
        self.failures = BakeFailures::default();
    }

    /// Number of glyph bitmaps baked since this cache was created.
    #[doc(hidden)]
    pub fn bake_count(&self) -> u64 {
        self.bakes
    }

    /// Draws `run` on `ctx` from the cache, baking it on a miss. `transform`
    /// is the canvas transform (DIPs) and `dpi_scale` the context's DPI
    /// scale. Returns `false` when the run must be drawn with `draw_text`
    /// instead (a shape the cache does not handle, or a failed bake).
    pub(crate) fn draw(
        &mut self,
        ctx: &ID2D1DeviceContext,
        bake: &BakeContext,
        fonts: &DWriteFontLoader,
        run: &TextRun<'_>,
        transform: Affine,
        dpi_scale: f32,
    ) -> bool {
        if self.failures.gave_up() {
            return false;
        }
        // `GridPainter` only sends top-left anchored, unwrapped runs under a
        // scale + translate transform; anything else is drawn directly.
        let t = transform;
        let sx = t.m11 * dpi_scale;
        let sy = t.m22 * dpi_scale;
        if run.h_align != HAlign::Leading
            || run.v_align != VAlign::Top
            || run.wrap
            || t.m12 != 0.0
            || t.m21 != 0.0
            || !(sx.is_finite() && sx > 0.0 && sy.is_finite() && sy > 0.0)
        {
            return false;
        }
        if run.text.chars().all(char::is_whitespace) {
            // Nothing visible (and a zero-size bake is an error).
            return true;
        }
        let cell_dip = (
            run.bounds.right - run.bounds.left,
            run.bounds.bottom - run.bounds.top,
        );
        if !(cell_dip.0 > 0.0 && cell_dip.1 > 0.0) {
            return false;
        }
        let key = GlyphKey {
            text: run.text.into(),
            font: run.font,
            color: rgba8(run.color),
            color_glyphs: run.color_glyphs,
            clip: run.clip,
            cell_w_px: (cell_dip.0 * sx).round() as u32,
            cell_h_px: (cell_dip.1 * sy).round() as u32,
            scale_x_bits: sx.to_bits(),
            scale_y_bits: sy.to_bits(),
        };
        if self.cache.get(&key).is_none() {
            match self.bake(bake, fonts, run, cell_dip, (sx, sy)) {
                Ok(Some(glyph)) => {
                    self.failures.succeeded();
                    let weight = u64::from(glyph.size_px.0) * u64::from(glyph.size_px.1);
                    self.cache.insert(key.clone(), glyph, weight);
                }
                Ok(None) => return false,
                Err(e) => {
                    match self.failures.failed() {
                        FailureNote::First => {
                            tracing::warn!(error = %e, "glyph bake failed; drawing the glyph directly");
                        }
                        FailureNote::GaveUp => {
                            tracing::warn!(error = %e, "glyph bakes keep failing; drawing every glyph directly until the device is replaced");
                        }
                        FailureNote::Quiet => {}
                    }
                    return false;
                }
            }
        }
        let Some(glyph) = self.cache.get(&key) else {
            return false;
        };
        // The cell's snapped top-left in device pixels (whole pixels for the
        // main grid; a scaled preview rounds to the nearest pixel).
        let cell_x = ((t.m11 * run.bounds.left + t.dx) * dpi_scale).round();
        let cell_y = ((t.m22 * run.bounds.top + t.dy) * dpi_scale).round();
        let left = cell_x + glyph.offset_px.0 as f32;
        let top = cell_y + glyph.offset_px.1 as f32;
        // The context maps DIPs to device pixels through its DPI, so the
        // destination is given in DIPs under an identity transform.
        let dest = D2D_RECT_F {
            left: left / dpi_scale,
            top: top / dpi_scale,
            right: (left + glyph.size_px.0 as f32) / dpi_scale,
            bottom: (top + glyph.size_px.1 as f32) / dpi_scale,
        };
        // SAFETY: plain COM calls on the live context inside its frame; the
        // bitmap is a resource of the same device; the canvas transform is
        // restored right after.
        unsafe {
            ctx.SetTransform(&Matrix3x2::identity());
            ctx.DrawBitmap(
                &glyph.bitmap,
                Some(&dest),
                1.0,
                D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                None,
                None,
            );
            ctx.SetTransform(&matrix(t));
        }
        true
    }

    /// Rasterizes `run` into a new bitmap. `Ok(None)` when the glyph has no
    /// ink box worth baking (the caller draws it directly).
    fn bake(
        &mut self,
        bake: &BakeContext,
        fonts: &DWriteFontLoader,
        run: &TextRun<'_>,
        cell_dip: (f32, f32),
        scale: (f32, f32),
    ) -> Result<Option<CachedGlyph>, String> {
        let mut stack_buf = [0u16; 32];
        let mut heap_buf = None;
        let wide = encode_cluster_utf16(run.text, &mut stack_buf, &mut heap_buf);
        let layout = fonts
            .text_layout(
                run.font,
                run.h_align,
                run.v_align,
                run.wrap,
                wide,
                cell_dip.0,
                cell_dip.1,
            )
            .map_err(|e| format!("glyph layout: {e}"))?;
        let overhang = if run.clip {
            (0.0, 0.0, 0.0, 0.0)
        } else {
            // SAFETY: plain COM getter on a live layout.
            let m = unsafe { layout.GetOverhangMetrics() }
                .map_err(|e| format!("GetOverhangMetrics: {e}"))?;
            (m.left, m.top, m.right, m.bottom)
        };
        let Some((x0, y0, x1, y1)) = ink_box_px(run.clip, cell_dip, overhang, scale) else {
            return Ok(None);
        };
        let size_px = ((x1 - x0) as u32, (y1 - y0) as u32);
        // The same options as `D2dCanvas::draw_text`.
        let mut options = D2D1_DRAW_TEXT_OPTIONS_NONE;
        if run.clip {
            options |= D2D1_DRAW_TEXT_OPTIONS_CLIP;
        }
        if run.color_glyphs {
            options |= D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT;
        }
        let color = D2D1_COLOR_F {
            r: run.color.r,
            g: run.color.g,
            b: run.color.b,
            a: run.color.a,
        };
        // Direct2D blends ClearType-mode text into a premultiplied target
        // without writing alpha, so the glyph cannot be drawn onto a
        // transparent bitmap directly. It is drawn over opaque black and
        // over opaque white instead, and `AlphaExtract` recovers the
        // premultiplied glyph from the pair: what the main context blends
        // when it draws the same text over any background.
        let glyph = GlyphDraw {
            layout: &layout,
            color,
            options,
            scale,
            origin_px: (x0, y0),
        };
        let on_black = glyph.draw_over(bake, size_px, 0.0)?;
        let on_white = glyph.draw_over(bake, size_px, 1.0)?;
        let mut effect_error = None;
        let extract = &mut self.extract;
        let bitmap = bake.bake(size_px, |bctx| {
            if extract.is_none() {
                // SAFETY: `bctx` is the glyph bake context, the only one
                // these effects are ever drawn on.
                match unsafe { AlphaExtract::new(bctx) } {
                    Ok(e) => *extract = Some(e),
                    Err(e) => {
                        effect_error = Some(e);
                        return;
                    }
                }
            }
            let Some(extract) = extract.as_ref() else {
                return;
            };
            // SAFETY: both bitmaps were baked on this device; DrawImage is a
            // plain COM call inside the bake's draw.
            match unsafe { extract.image(&on_black, &on_white) } {
                Ok(image) => unsafe {
                    bctx.DrawImage(
                        &image,
                        None,
                        None,
                        D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                        D2D1_COMPOSITE_MODE_SOURCE_COPY,
                    );
                },
                Err(e) => effect_error = Some(e),
            }
            extract.release_inputs();
        });
        let bitmap = bitmap.map_err(|e| format!("glyph bake: {e}"))?;
        if let Some(e) = effect_error {
            return Err(format!("glyph alpha effect: {e}"));
        }
        self.bakes += 1;
        Ok(Some(CachedGlyph {
            bitmap,
            size_px,
            offset_px: (x0, y0),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::D2dGlyphCache;
    use crate::d2d::D2dBackend;
    use crate::d2d::bake_failures::GIVE_UP_AFTER;
    use crate::{
        Affine, Bounds, Canvas, Color, FontHandle, HAlign, RenderBackend, TextRun, VAlign,
    };

    #[test]
    fn drop_device_resources_lets_a_given_up_cache_bake_again() {
        let mut c = D2dGlyphCache::new();
        for _ in 0..GIVE_UP_AFTER {
            c.failures.failed();
        }
        c.bakes = 7;
        assert!(c.failures.gave_up());
        c.drop_device_resources();
        assert!(!c.failures.gave_up());
        assert_eq!(c.bake_count(), 7, "the counter stays monotonic");
    }

    const FAMILY: &str = "Cascadia Mono";
    const SIZE: f32 = 14.0;

    fn backend() -> D2dBackend {
        D2dBackend::new_offscreen(8, 8, 1.0).expect("offscreen backend")
    }

    fn font(b: &D2dBackend, size: f32) -> FontHandle {
        b.font_loader().terminal_font(FAMILY, size).expect("font")
    }

    /// One grid glyph the way `GridPainter::draw_glyph` builds it: top-left
    /// anchored, no wrap, colour glyphs on, `span` cells wide.
    fn run(
        text: &str,
        font: FontHandle,
        left: f32,
        top: f32,
        cell: (f32, f32),
        span: f32,
    ) -> TextRun<'_> {
        TextRun {
            text,
            font,
            bounds: Bounds::new(left, top, left + cell.0 * span, top + cell.1),
            color: Color::rgba(0.9, 0.9, 0.9, 1.0),
            h_align: HAlign::Leading,
            v_align: VAlign::Top,
            wrap: false,
            clip: false,
            color_glyphs: true,
        }
    }

    fn draw_a(b: &mut D2dBackend, font: FontHandle, scale: f32, color: Color, times: usize) {
        b.render_offscreen(32, 32, scale, |c| {
            for _ in 0..times {
                let mut r = run("a", font, 2.0, 2.0, (8.0, 16.0), 1.0);
                r.color = color;
                c.draw_grid_glyph(&r);
            }
        })
        .expect("render");
    }

    #[test]
    fn second_draw_hits_the_cache() {
        let mut b = backend();
        let f = font(&b, SIZE);
        draw_a(&mut b, f, 1.0, Color::rgba(1.0, 1.0, 1.0, 1.0), 2);
        assert_eq!(b.glyph_bake_count(), 1);
        draw_a(&mut b, f, 1.0, Color::rgba(1.0, 1.0, 1.0, 1.0), 1);
        assert_eq!(b.glyph_bake_count(), 1);
    }

    #[test]
    fn same_text_in_two_colours_is_two_entries() {
        let mut b = backend();
        let f = font(&b, SIZE);
        draw_a(&mut b, f, 1.0, Color::rgba(1.0, 1.0, 1.0, 1.0), 1);
        draw_a(&mut b, f, 1.0, Color::rgba(0.0, 0.0, 0.0, 1.0), 1);
        assert_eq!(b.glyph_bake_count(), 2);
    }

    #[test]
    fn font_or_dpi_change_misses_the_cache() {
        let mut b = backend();
        let small = font(&b, SIZE);
        let large = font(&b, SIZE + 6.0);
        assert_ne!(small, large);
        let white = Color::rgba(1.0, 1.0, 1.0, 1.0);
        draw_a(&mut b, small, 1.0, white, 1);
        assert_eq!(b.glyph_bake_count(), 1);
        draw_a(&mut b, small, 1.5, white, 1);
        assert_eq!(b.glyph_bake_count(), 2);
        draw_a(&mut b, large, 1.0, white, 1);
        assert_eq!(b.glyph_bake_count(), 3);
    }

    #[test]
    fn clear_drops_every_entry() {
        let mut b = backend();
        let f = font(&b, SIZE);
        let white = Color::rgba(1.0, 1.0, 1.0, 1.0);
        draw_a(&mut b, f, 1.0, white, 1);
        b.clear_glyph_cache();
        draw_a(&mut b, f, 1.0, white, 1);
        assert_eq!(b.glyph_bake_count(), 2);
    }

    /// Background / foreground pairs the comparison runs under (dark and
    /// light terminal schemes).
    const SCHEMES: [(Color, Color); 2] = [
        (
            Color::rgba(0.118, 0.118, 0.118, 1.0),
            Color::rgba(0.85, 0.85, 0.85, 1.0),
        ),
        (
            Color::rgba(0.98, 0.98, 0.98, 1.0),
            Color::rgba(0.2, 0.2, 0.25, 1.0),
        ),
    ];

    struct Frame {
        pixels: Vec<u8>,
        width: u32,
        height: u32,
    }

    /// Draws `text` once with `draw_text` and once with `draw_grid_glyph` at the
    /// same spot (the ambiguous-width case under the same 0.5x horizontal
    /// transform and clip `GridPainter` uses) and returns both frames.
    fn draw_both(
        text: &str,
        span: f32,
        ambiguous: bool,
        scale: f32,
        scheme: (Color, Color),
    ) -> (Frame, Frame, Bounds) {
        let mut b = backend();
        let f = font(&b, SIZE);
        let m = b.font_loader().metrics(f);
        let cell = (m.cell_width, m.cell_height);
        // Whole device pixels at `scale`, as `snap_to_pixel` would give.
        let left = (12.0 * scale).round() / scale;
        let top = (8.0 * scale).round() / scale;
        let width = (((left + cell.0 * 6.0) * scale).ceil()) as u32;
        let height = (((top + cell.1 * 2.0) * scale).ceil()) as u32;
        let mut r = run(text, f, left, top, cell, if ambiguous { 2.0 } else { span });
        r.color = scheme.1;
        r.clip = ambiguous;
        let draw = |c: &mut dyn Canvas, cached: bool| {
            c.clear(scheme.0);
            let orig = c.transform();
            if ambiguous {
                c.set_transform(Affine::horizontal_scale_around(0.5, left).then(&orig));
            }
            if cached {
                c.draw_grid_glyph(&r);
            } else {
                c.draw_text(&r);
            }
            c.set_transform(orig);
        };
        let (direct, _) = b
            .render_offscreen(width, height, scale, |c| draw(c, false))
            .expect("direct render");
        let (cached, _) = b
            .render_offscreen(width, height, scale, |c| draw(c, true))
            .expect("cached render");
        assert_eq!(
            b.glyph_bake_count(),
            1,
            "{text:?} must be baked exactly once"
        );
        (
            Frame {
                pixels: direct,
                width,
                height,
            },
            Frame {
                pixels: cached,
                width,
                height,
            },
            r.bounds,
        )
    }

    /// How far a cached frame is from the direct one.
    struct Diff {
        /// Largest per-channel difference.
        max: u8,
        /// Pixels that differ at all.
        differing: usize,
        /// Pixels that differ by more than one 8-bit level. A glyph bitmap
        /// stores its colour and alpha rounded to 8 bits before it is
        /// blended, where `DrawText` blends unrounded coverage, so a
        /// one-level difference on an edge pixel is inherent to caching.
        beyond_rounding: usize,
        total: usize,
    }

    impl Diff {
        fn of(a: &Frame, b: &Frame) -> Self {
            let mut d = Diff {
                max: 0,
                differing: 0,
                beyond_rounding: 0,
                total: (a.width * a.height) as usize,
            };
            for (pa, pb) in a
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .zip(b.pixels.as_chunks::<4>().0)
            {
                let px = pa
                    .iter()
                    .zip(pb)
                    .map(|(x, y)| x.abs_diff(*y))
                    .max()
                    .unwrap_or(0);
                d.max = d.max.max(px);
                d.differing += usize::from(px > 0);
                d.beyond_rounding += usize::from(px > 1);
            }
            d
        }

        /// Max 2 per channel (measured: 1) and at most 1% of the frame's
        /// pixels beyond 8-bit rounding (spec §2: indistinguishable by eye).
        fn indistinguishable(&self) -> bool {
            self.max <= 2 && self.beyond_rounding * 100 <= self.total
        }
    }

    impl std::fmt::Display for Diff {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(
                f,
                "max {}, {} differing / {} beyond rounding of {} pixels",
                self.max, self.differing, self.beyond_rounding, self.total
            )
        }
    }

    #[test]
    fn cached_glyph_matches_direct_draw_text() {
        let cases: [(&str, f32, bool); 4] = [
            ("a", 1.0, false),
            ("日", 2.0, false),
            ("🎉", 2.0, false),
            ("①", 1.0, true),
        ];
        let mut failures = Vec::new();
        for scale in [1.0, 1.5] {
            for scheme in SCHEMES {
                for (text, span, ambiguous) in cases {
                    let (direct, cached, _) = draw_both(text, span, ambiguous, scale, scheme);
                    let d = Diff::of(&direct, &cached);
                    if !d.indistinguishable() {
                        failures.push(format!("{text:?} at {scale}: {d}"));
                    }
                }
            }
        }
        assert!(failures.is_empty(), "cached glyphs differ: {failures:?}");
    }

    #[test]
    fn overhanging_glyph_is_not_clipped() {
        let scheme = SCHEMES[0];
        let (direct, cached, bounds) = draw_both("⚠", 1.0, false, 1.0, scheme);
        let painted = |f: &Frame, x: u32, y: u32| {
            let i = ((y * f.width + x) * 4) as usize;
            f.pixels[i..i + 4] != [30, 30, 30, 255]
        };
        // Pixels strictly right of the cell that the direct draw painted.
        let cell_right = bounds.right.ceil() as u32;
        let outside: Vec<(u32, u32)> = (0..direct.height)
            .flat_map(|y| (cell_right + 1..direct.width).map(move |x| (x, y)))
            .filter(|&(x, y)| painted(&direct, x, y))
            .collect();
        assert!(
            !outside.is_empty(),
            "precondition: the direct draw of U+26A0 overhangs its cell"
        );
        let kept = outside
            .iter()
            .filter(|&&(x, y)| painted(&cached, x, y))
            .count();
        assert_eq!(
            kept,
            outside.len(),
            "the cached glyph keeps every overhanging pixel"
        );
        let d = Diff::of(&direct, &cached);
        assert!(d.indistinguishable(), "{d}");
    }
}
