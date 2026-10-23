//! `draw_glyph` must reach the backend through `Canvas::draw_grid_glyph`.

use noriba_config::{FontConfig, ThemeConfig};
use noriba_terminal::Row;

use super::GridPainter;
use crate::text_api::TextRun;
use crate::{Affine, Bounds, Canvas, Color, FakeFontLoader, RecordingCanvas};

/// Counts glyph entry-point calls apart from direct `draw_text` calls.
struct CountingCanvas {
    inner: RecordingCanvas,
    grid_glyph_calls: usize,
    direct_draw_text: usize,
}

impl Canvas for CountingCanvas {
    fn clear(&mut self, color: Color) {
        self.inner.clear(color)
    }
    fn fill_rect(&mut self, bounds: Bounds, color: Color) {
        self.inner.fill_rect(bounds, color)
    }
    fn stroke_rect(&mut self, bounds: Bounds, color: Color, width: f32) {
        self.inner.stroke_rect(bounds, color, width)
    }
    fn fill_rounded_rect(&mut self, bounds: Bounds, radius: f32, paint: &crate::Paint) {
        self.inner.fill_rounded_rect(bounds, radius, paint)
    }
    fn stroke_rounded_rect(&mut self, b: Bounds, radius: f32, color: Color, width: f32) {
        self.inner.stroke_rounded_rect(b, radius, color, width)
    }
    fn stroke_arc(&mut self, c: crate::Point, r: f32, s: f32, sw: f32, col: Color, w: f32) {
        self.inner.stroke_arc(c, r, s, sw, col, w)
    }
    fn draw_text(&mut self, run: &TextRun<'_>) {
        self.direct_draw_text += 1;
        self.inner.draw_text(run)
    }
    fn draw_grid_glyph(&mut self, run: &TextRun<'_>) {
        self.grid_glyph_calls += 1;
        self.inner.draw_text(run)
    }
    fn draw_shadow(&mut self, shadow: crate::backend::ShadowId, bounds: Bounds) {
        self.inner.draw_shadow(shadow, bounds)
    }
    fn push_clip(&mut self, clip: crate::ClipShape) {
        self.inner.push_clip(clip)
    }
    fn pop_clip(&mut self) {
        self.inner.pop_clip()
    }
    fn transform(&self) -> Affine {
        self.inner.transform()
    }
    fn set_transform(&mut self, t: Affine) {
        self.inner.set_transform(t)
    }
    fn dpi_scale(&self) -> f32 {
        self.inner.dpi_scale()
    }
}

#[test]
fn grid_glyphs_go_through_draw_grid_glyph() {
    let fonts = FakeFontLoader::new();
    let font = FontConfig {
        family: "Fake Mono".into(),
        size: 10.0,
    };
    let mut p =
        GridPainter::new(&fonts, &font, &ThemeConfig::default(), 1.0).expect("GridPainter::new");
    let mut row = Row::blank(6);
    row.cells[0].ch = 'a';
    row.cells[1].ch = 'b';
    row.cells[3].ch = '日';
    let mut c = CountingCanvas {
        inner: RecordingCanvas::new(1.0),
        grid_glyph_calls: 0,
        direct_draw_text: 0,
    };
    p.paint(
        &mut c,
        (0.0, 0.0),
        &[&row],
        6,
        1,
        None,
        true,
        &[],
        None,
        &[],
    );
    assert_eq!(c.grid_glyph_calls, 3);
    assert_eq!(c.direct_draw_text, 0);
}
