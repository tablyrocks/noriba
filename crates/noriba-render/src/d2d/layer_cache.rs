//! The Direct2D side of `Canvas::draw_cached_layer`: one baked bitmap per
//! layer id, redrawn only when its version (or its pixel size / DPI)
//! changes, and shown with a 1:1 pixel blit otherwise.
//!
//! A layer is baked on the backend's own `layer_bake` context (Ruling R2),
//! so the glyph bakes its content triggers keep running on the glyph bake
//! context and never nest inside the open layer bake. The baking context
//! runs at the frame's DPI with the layer's top-left (snapped to a whole
//! pixel) at its origin, so the content lands on the same pixels as a
//! direct draw would.
//!
//! The bitmap starts transparent. Grid glyphs are pasted from the glyph
//! cache with their own alpha, but plain `draw_text` blends ClearType-mode
//! text without writing alpha (see `glyph_cache.rs`), so a layer that
//! draws text should paint an opaque background under it first (the
//! terminal grid does).

use std::collections::HashMap;

use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, ID2D1Bitmap1};
use windows_numerics::Matrix3x2;

use super::bake::BakeContext;
use super::bake_failures::{BakeFailures, FailureNote};
use super::canvas::D2dCanvas;
use crate::{Bounds, Canvas, LayerRequest};

/// One baked layer.
struct StoredLayer {
    version: u64,
    size_px: (u32, u32),
    /// `f32::to_bits` of the DPI scale it was baked at.
    dpi_bits: u32,
    bitmap: ID2D1Bitmap1,
    used_this_frame: bool,
}

/// The backend's baked layers, keyed by `LayerRequest::id`.
#[derive(Default)]
pub(crate) struct LayerStore {
    layers: HashMap<u64, StoredLayer>,
    bakes: u64,
    /// Failed bakes; once it gives up every layer is drawn directly.
    failures: BakeFailures,
}

impl LayerStore {
    /// Number of layers baked since this store was created.
    pub(crate) fn bake_count(&self) -> u64 {
        self.bakes
    }

    /// Whether layers are still kept as images (`false` once the bakes
    /// failed repeatedly and every layer is drawn directly).
    pub(crate) fn caches(&self) -> bool {
        !self.failures.gave_up()
    }

    /// Drops every baked layer (their bitmaps belong to a device that is
    /// gone); each is baked again on next use. The bake counter stays
    /// monotonic, and a failure run on the old device does not carry over.
    pub(crate) fn drop_device_resources(&mut self) {
        self.layers.clear();
        self.failures = BakeFailures::default();
    }

    /// Drops every layer the frame that just ended did not draw.
    pub(crate) fn end_frame(&mut self) {
        self.layers.retain(|_, layer| layer.used_this_frame);
        for layer in self.layers.values_mut() {
            layer.used_this_frame = false;
        }
    }
}

/// What a frame's canvas borrows to cache layers.
pub(crate) struct LayerAccess<'a> {
    pub(crate) store: &'a mut LayerStore,
    /// Used only for layer bakes (never for glyphs).
    pub(crate) bake: &'a BakeContext,
}

/// `bounds` in whole device pixels at `dpi`: `(left, top)` and the size.
/// `None` when the snapped rect is empty or not finite.
fn pixel_rect(bounds: Bounds, dpi: f32) -> Option<((f32, f32), (u32, u32))> {
    let left = (bounds.left * dpi).round();
    let top = (bounds.top * dpi).round();
    let right = (bounds.right * dpi).round();
    let bottom = (bounds.bottom * dpi).round();
    let finite = [left, top, right, bottom].iter().all(|v| v.is_finite());
    if !finite || right <= left || bottom <= top {
        return None;
    }
    Some(((left, top), ((right - left) as u32, (bottom - top) as u32)))
}

/// `Canvas::draw_cached_layer` for `D2dCanvas`. Draws directly when the
/// canvas has no layer store (it is baking a layer itself), when `bounds`
/// covers no pixel, when the bake fails, or once the bakes failed repeatedly (until a device drop).
pub(super) fn draw_cached_layer(
    canvas: &mut D2dCanvas<'_>,
    req: LayerRequest,
    bounds: Bounds,
    draw: &mut dyn FnMut(&mut dyn Canvas),
) {
    let dpi = canvas.dpi_scale;
    let (Some(layer_bake), Some((origin_px, size_px))) = (
        canvas
            .layers
            .as_ref()
            .filter(|l| l.store.caches())
            .map(|l| l.bake),
        pixel_rect(bounds, dpi),
    ) else {
        draw(canvas);
        return;
    };
    let reusable = canvas
        .layers
        .as_ref()
        .and_then(|l| l.store.layers.get(&req.id))
        .is_some_and(|l| {
            l.size_px == size_px
                && l.dpi_bits == dpi.to_bits()
                && (l.version == req.version || req.allow_stale)
        });
    if !reusable {
        let origin = (origin_px.0 / dpi, origin_px.1 / dpi);
        let mut content_error = None;
        let baked = layer_bake.bake_scaled(size_px, dpi, |bctx| {
            let mut layer_canvas = D2dCanvas::for_bake(bctx, canvas, origin);
            draw(&mut layer_canvas);
            let leftover = layer_canvas.unwind_clips();
            if leftover > 0 {
                tracing::warn!(leftover, "cached layer: unwound unbalanced clips");
            }
            content_error = layer_canvas.take_error();
        });
        let Some(layers) = canvas.layers.as_mut() else {
            return;
        };
        let store = &mut *layers.store;
        // A layer that is not stored is drawn again next time.
        store.layers.remove(&req.id);
        match (baked, content_error) {
            (Ok(bitmap), None) => {
                store.failures.succeeded();
                store.bakes += 1;
                store.layers.insert(
                    req.id,
                    StoredLayer {
                        version: req.version,
                        size_px,
                        dpi_bits: dpi.to_bits(),
                        bitmap,
                        used_this_frame: false,
                    },
                );
            }
            // The content failed the way a direct draw would have: the
            // frame is not presented (D18).
            (Ok(_), Some(e)) => {
                canvas.record_error(e);
                return;
            }
            (Err(e), _) => {
                match store.failures.failed() {
                    FailureNote::First => {
                        tracing::warn!(error = %e, "layer bake failed; drawing the layer directly");
                    }
                    FailureNote::GaveUp => {
                        tracing::warn!(error = %e, "layer bakes keep failing; drawing every layer directly until the device is replaced");
                    }
                    FailureNote::Quiet => {}
                }
                draw(canvas);
                return;
            }
        }
    }
    let Some(layer) = canvas
        .layers
        .as_mut()
        .and_then(|l| l.store.layers.get_mut(&req.id))
    else {
        return;
    };
    layer.used_this_frame = true;
    let dest = D2D_RECT_F {
        left: origin_px.0 / dpi,
        top: origin_px.1 / dpi,
        right: (origin_px.0 + size_px.0 as f32) / dpi,
        bottom: (origin_px.1 + size_px.1 as f32) / dpi,
    };
    // SAFETY: plain COM calls on the live context inside its frame; the
    // bitmap is a resource of the same device. A canvas with a layer store
    // has its origin at (0, 0), so the identity transform maps page DIPs;
    // the canvas transform is restored right after.
    unsafe {
        canvas.ctx.SetTransform(&Matrix3x2::identity());
        canvas.ctx.DrawBitmap(
            &layer.bitmap,
            Some(&dest),
            1.0,
            D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            None,
            None,
        );
    }
    canvas.apply_transform();
}

#[cfg(test)]
mod tests {
    use super::LayerStore;
    use crate::d2d::bake_failures::GIVE_UP_AFTER;
    use std::cell::Cell;

    use crate::d2d::D2dBackend;
    use crate::{
        Affine, Bounds, Canvas, ClipShape, Color, HAlign, LayerRequest, RenderBackend, RenderFrame,
        TextRun, VAlign,
    };

    #[test]
    fn drop_device_resources_lets_a_given_up_store_cache_again() {
        let mut s = LayerStore::default();
        for _ in 0..GIVE_UP_AFTER {
            s.failures.failed();
        }
        s.bakes = 5;
        assert!(!s.caches());
        s.drop_device_resources();
        assert!(s.caches());
        assert_eq!(s.bake_count(), 5, "the counter stays monotonic");
    }

    const W: u32 = 240;
    const H: u32 = 160;
    const BLACK: Color = Color::rgba(0.0, 0.0, 0.0, 1.0);
    const RED: Color = Color::rgba(1.0, 0.0, 0.0, 1.0);
    const GREEN: Color = Color::rgba(0.0, 1.0, 0.0, 1.0);

    fn backend(scale: f32) -> D2dBackend {
        D2dBackend::new_offscreen(W, H, scale).expect("offscreen backend")
    }

    /// One full frame (begin, clear to black, `f`, end) and its pixels.
    fn frame(b: &mut D2dBackend, scale: f32, f: impl FnOnce(&mut dyn Canvas)) -> Vec<u8> {
        let mut fr = b.begin_frame(scale).expect("begin frame");
        fr.canvas().clear(BLACK);
        f(fr.canvas());
        fr.end_frame().expect("end frame");
        b.read_back().expect("read back")
    }

    /// BGRA of physical pixel (x, y).
    fn px(pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
        let i = ((y * W + x) * 4) as usize;
        [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
    }

    fn req(id: u64, version: u64, allow_stale: bool) -> LayerRequest {
        LayerRequest {
            id,
            version,
            allow_stale,
        }
    }

    const LAYER: Bounds = Bounds::new(8.0, 8.0, 40.0, 40.0);

    /// Draws a layer whose content is a `color` square, counting draws.
    fn square_layer(
        c: &mut dyn Canvas,
        r: LayerRequest,
        bounds: Bounds,
        color: Color,
        draws: &Cell<u32>,
    ) {
        c.draw_cached_layer(r, bounds, &mut |c| {
            draws.set(draws.get() + 1);
            c.fill_rect(bounds, color);
        });
    }

    #[test]
    fn same_version_reuses_the_image() {
        let mut b = backend(1.0);
        let draws = Cell::new(0);
        let first = frame(&mut b, 1.0, |c| {
            square_layer(c, req(1, 1, false), LAYER, RED, &draws)
        });
        let second = frame(&mut b, 1.0, |c| {
            square_layer(c, req(1, 1, false), LAYER, RED, &draws)
        });
        assert_eq!(draws.get(), 1);
        assert_eq!(b.layer_bake_count(), 1);
        assert_eq!(px(&first, 20, 20), [0, 0, 255, 255], "the layer is shown");
        assert_eq!(px(&first, 4, 4), [0, 0, 0, 255], "outside the layer");
        assert!(first == second, "the reused image matches the baked frame");
    }

    #[test]
    fn new_version_redraws_unless_stale_is_allowed() {
        let mut b = backend(1.0);
        let draws = Cell::new(0);
        frame(&mut b, 1.0, |c| {
            square_layer(c, req(1, 1, false), LAYER, RED, &draws)
        });
        let stale = frame(&mut b, 1.0, |c| {
            square_layer(c, req(1, 2, true), LAYER, GREEN, &draws)
        });
        assert_eq!(draws.get(), 1, "a stale image is allowed: no redraw");
        assert_eq!(px(&stale, 20, 20), [0, 0, 255, 255], "the old image");
        let fresh = frame(&mut b, 1.0, |c| {
            square_layer(c, req(1, 2, false), LAYER, GREEN, &draws)
        });
        assert_eq!(draws.get(), 2, "a new version without allow_stale redraws");
        assert_eq!(px(&fresh, 20, 20), [0, 255, 0, 255], "the new image");
        assert_eq!(b.layer_bake_count(), 2);
    }

    #[test]
    fn a_size_change_always_redraws() {
        let mut b = backend(1.0);
        let draws = Cell::new(0);
        frame(&mut b, 1.0, |c| {
            square_layer(c, req(1, 1, false), LAYER, RED, &draws)
        });
        let wider = Bounds::new(8.0, 8.0, 41.0, 40.0);
        frame(&mut b, 1.0, |c| {
            square_layer(c, req(1, 1, true), wider, RED, &draws)
        });
        assert_eq!(draws.get(), 2, "a different pixel size is redrawn");
        // The same DIP bounds at another DPI is another pixel size too.
        frame(&mut b, 1.5, |c| {
            square_layer(c, req(1, 1, true), wider, RED, &draws)
        });
        assert_eq!(draws.get(), 3, "a different DPI is redrawn");
    }

    #[test]
    fn unused_layers_are_dropped_at_end_frame() {
        let mut b = backend(1.0);
        let draws = Cell::new(0);
        let other = Bounds::new(48.0, 8.0, 80.0, 40.0);
        frame(&mut b, 1.0, |c| {
            square_layer(c, req(1, 1, false), LAYER, RED, &draws);
            square_layer(c, req(2, 1, false), other, RED, &draws);
        });
        assert_eq!(draws.get(), 2);
        frame(&mut b, 1.0, |c| {
            square_layer(c, req(1, 1, false), LAYER, RED, &draws)
        });
        assert_eq!(draws.get(), 2, "id 1 is reused");
        frame(&mut b, 1.0, |c| {
            square_layer(c, req(1, 1, false), LAYER, RED, &draws);
            square_layer(c, req(2, 1, true), other, RED, &draws);
        });
        assert_eq!(draws.get(), 3, "id 2 was dropped, so it is redrawn");
    }

    /// Largest per-channel difference and the number of pixels differing
    /// by more than one 8-bit level.
    fn diff(a: &[u8], b: &[u8]) -> (u8, usize) {
        let mut max = 0;
        let mut beyond = 0;
        for (pa, pb) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
            let d = pa
                .iter()
                .zip(pb)
                .map(|(x, y)| x.abs_diff(*y))
                .max()
                .unwrap_or(0);
            max = max.max(d);
            beyond += usize::from(d > 1);
        }
        (max, beyond)
    }

    /// The `ScaledTerminalRenderer::draw` call pattern: a page-space clip,
    /// an absolute scale + translate transform, a background and grid
    /// glyphs in grid space, then a reset to the identity scale.
    fn scaled_grid(c: &mut dyn Canvas, rect: Bounds, font: crate::FontHandle, cell: (f32, f32)) {
        c.push_clip(ClipShape::Rect {
            bounds: rect,
            antialiased: true,
        });
        c.set_transform(Affine::scale_translate(0.5, rect.left, rect.top));
        c.fill_rect(
            Bounds::new(0.0, 0.0, cell.0 * 12.0, cell.1 * 4.0),
            Color::rgba(0.118, 0.118, 0.118, 1.0),
        );
        c.fill_rect(
            Bounds::new(cell.0 * 2.0, cell.1, cell.0 * 5.0, cell.1 * 2.0),
            Color::rgba(0.2, 0.4, 0.8, 1.0),
        );
        for (i, text) in ["a", "B", "日", "#", "g"].iter().enumerate() {
            let left = cell.0 * (i as f32 * 2.0);
            c.draw_grid_glyph(&TextRun {
                text,
                font,
                bounds: Bounds::new(left, cell.1, left + cell.0 * 2.0, cell.1 * 2.0),
                color: Color::rgba(0.85, 0.85, 0.85, 1.0),
                h_align: HAlign::Leading,
                v_align: VAlign::Top,
                wrap: false,
                clip: false,
                color_glyphs: true,
            });
        }
        c.set_transform(Affine::scale_translate(1.0, 0.0, 0.0));
        c.pop_clip();
    }

    #[test]
    fn layer_draws_at_page_coordinates() {
        let mut failures = Vec::new();
        for scale in [1.0, 1.5] {
            // A 4x4 rectangle at (110, 60) inside a layer starting at
            // (100, 50); the second layer starts off the pixel grid.
            for bounds in [
                Bounds::new(100.0, 50.0, 140.0, 90.0),
                Bounds::new(100.3, 50.2, 140.0, 90.0),
            ] {
                let rect = Bounds::new(110.0, 60.0, 114.0, 64.0);
                let mut b = backend(scale);
                let direct = frame(&mut b, scale, |c| c.fill_rect(rect, RED));
                let layered = frame(&mut b, scale, |c| {
                    c.draw_cached_layer(req(1, 1, false), bounds, &mut |c| c.fill_rect(rect, RED));
                });
                assert_eq!(b.layer_bake_count(), 1);
                if direct != layered {
                    failures.push(format!("solid rect in {bounds:?} at {scale}"));
                }
            }

            let mut b = backend(scale);
            let font = b
                .font_loader()
                .terminal_font("Cascadia Mono", 14.0)
                .expect("font");
            let m = b.font_loader().metrics(font);
            let cell = (m.cell_width, m.cell_height);
            let rect = Bounds::new(100.0, 50.0, 100.0 + cell.0 * 6.0, 50.0 + cell.1 * 2.0);
            let direct = frame(&mut b, scale, |c| scaled_grid(c, rect, font, cell));
            let layered = frame(&mut b, scale, |c| {
                c.draw_cached_layer(req(1, 1, false), rect, &mut |c| {
                    scaled_grid(c, rect, font, cell)
                });
            });
            assert_eq!(b.layer_bake_count(), 1);
            let (max, beyond) = diff(&direct, &layered);
            // Ruling R7: max 8 per channel, at most 1% beyond rounding.
            if max > 8 || beyond * 100 > (W * H) as usize {
                failures.push(format!(
                    "scaled grid at {scale}: max {max}, {beyond} beyond rounding"
                ));
            }
            // The glyph paste must not be left at the origin or the page
            // corner: something other than black was drawn inside `rect`.
            let inside = px(
                &layered,
                ((rect.left + 2.0) * scale) as u32,
                ((rect.top + 2.0) * scale) as u32,
            );
            if inside == [0, 0, 0, 255] {
                failures.push(format!("scaled grid at {scale}: layer not shown"));
            }
        }
        assert!(
            failures.is_empty(),
            "layer differs from direct: {failures:?}"
        );
    }
}
