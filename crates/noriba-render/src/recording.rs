//! Test fakes: `RecordingCanvas` records every `Canvas` op as a `DrawCmd`
//! instead of drawing, and `FakeFontLoader` resolves fonts deterministically
//! without any real font backend. Used by inline widget tests across
//! `noriba-gallery` / `noriba-gui` (spec §4.2 / §4.3 / §6.2).

use std::cell::RefCell;

use crate::backend::ShadowId;
use crate::canvas::Canvas;
use crate::text_api::{
    FontDescriptor, FontError, FontHandle, FontLoader, FontMetrics, FontSource, HAlign, TextRun,
    VAlign,
};
use crate::{Affine, Bounds, ClipShape, Color, Paint, Point};

/// One recorded `Canvas` method call. Variant names mirror the method
/// names; `Text` owns its string (`TextRun` only borrows) so a recording
/// outlives the run it was built from.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawCmd {
    Clear(Color),
    FillRect {
        bounds: Bounds,
        color: Color,
    },
    StrokeRect {
        bounds: Bounds,
        color: Color,
        width: f32,
    },
    FillRoundedRect {
        bounds: Bounds,
        radius: f32,
        paint: Paint,
    },
    StrokeRoundedRect {
        bounds: Bounds,
        radius: f32,
        color: Color,
        width: f32,
    },
    StrokeArc {
        center: Point,
        radius: f32,
        start_rad: f32,
        sweep_rad: f32,
        color: Color,
        width: f32,
    },
    Text {
        text: String,
        font: FontHandle,
        bounds: Bounds,
        color: Color,
        h_align: HAlign,
        v_align: VAlign,
        wrap: bool,
        clip: bool,
        color_glyphs: bool,
    },
    DrawShadow {
        shadow: ShadowId,
        bounds: Bounds,
    },
    PushClip(ClipShape),
    PopClip,
    SetTransform(Affine),
}

/// A `Canvas` that records ops instead of drawing, for widget-level unit
/// tests that assert on colors / bounds / clip shapes without a real
/// device (spec §6.2).
pub struct RecordingCanvas {
    pub cmds: Vec<DrawCmd>,
    transform: Affine,
    dpi_scale: f32,
}

impl RecordingCanvas {
    pub fn new(dpi_scale: f32) -> Self {
        Self {
            cmds: Vec::new(),
            transform: Affine::IDENTITY,
            dpi_scale,
        }
    }
}

impl Canvas for RecordingCanvas {
    fn clear(&mut self, color: Color) {
        self.cmds.push(DrawCmd::Clear(color));
    }

    fn fill_rect(&mut self, bounds: Bounds, color: Color) {
        self.cmds.push(DrawCmd::FillRect { bounds, color });
    }

    fn stroke_rect(&mut self, bounds: Bounds, color: Color, width: f32) {
        self.cmds.push(DrawCmd::StrokeRect {
            bounds,
            color,
            width,
        });
    }

    fn fill_rounded_rect(&mut self, bounds: Bounds, radius: f32, paint: &Paint) {
        self.cmds.push(DrawCmd::FillRoundedRect {
            bounds,
            radius,
            paint: paint.clone(),
        });
    }

    fn stroke_rounded_rect(&mut self, bounds: Bounds, radius: f32, color: Color, width: f32) {
        self.cmds.push(DrawCmd::StrokeRoundedRect {
            bounds,
            radius,
            color,
            width,
        });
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
        self.cmds.push(DrawCmd::StrokeArc {
            center,
            radius,
            start_rad,
            sweep_rad,
            color,
            width,
        });
    }

    fn draw_text(&mut self, run: &TextRun<'_>) {
        self.cmds.push(DrawCmd::Text {
            text: run.text.to_string(),
            font: run.font,
            bounds: run.bounds,
            color: run.color,
            h_align: run.h_align,
            v_align: run.v_align,
            wrap: run.wrap,
            clip: run.clip,
            color_glyphs: run.color_glyphs,
        });
    }

    fn draw_shadow(&mut self, shadow: ShadowId, bounds: Bounds) {
        self.cmds.push(DrawCmd::DrawShadow { shadow, bounds });
    }

    fn push_clip(&mut self, clip: ClipShape) {
        self.cmds.push(DrawCmd::PushClip(clip));
    }

    fn pop_clip(&mut self) {
        self.cmds.push(DrawCmd::PopClip);
    }

    fn transform(&self) -> Affine {
        self.transform
    }

    fn set_transform(&mut self, t: Affine) {
        self.transform = t;
        self.cmds.push(DrawCmd::SetTransform(t));
    }

    fn dpi_scale(&self) -> f32 {
        self.dpi_scale
    }
}

/// One interned fake font: its key (for dedup) and the size it was
/// requested at (metrics/measure are a pure function of size).
struct FakeFontEntry {
    key: (String, u16, u32),
    size_dip: f32,
}

/// Deterministic `FontLoader` fake: no real font backend, `measure` and
/// `metrics` are pure functions of the requested size (spec §4.3, test
/// fakes for widget unit tests that never touch DirectWrite/CoreText).
pub struct FakeFontLoader {
    fonts: RefCell<Vec<FakeFontEntry>>,
    bundled_registered: RefCell<bool>,
}

impl FakeFontLoader {
    pub fn new() -> Self {
        Self {
            fonts: RefCell::new(Vec::new()),
            bundled_registered: RefCell::new(false),
        }
    }

    fn intern(&self, family: &str, weight: u16, size_dip: f32) -> FontHandle {
        let key = (family.to_string(), weight, size_dip.to_bits());
        let mut fonts = self.fonts.borrow_mut();
        if let Some(pos) = fonts.iter().position(|e| e.key == key) {
            return FontHandle(pos as u32);
        }
        fonts.push(FakeFontEntry { key, size_dip });
        FontHandle((fonts.len() - 1) as u32)
    }

    fn size_of(&self, font: FontHandle) -> Option<f32> {
        self.fonts.borrow().get(font.0 as usize).map(|e| e.size_dip)
    }
}

impl Default for FakeFontLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl FontLoader for FakeFontLoader {
    fn register_bundled(&self, _ttf: &[&'static [u8]]) -> Result<(), FontError> {
        let mut registered = self.bundled_registered.borrow_mut();
        if *registered {
            return Err(FontError::AlreadyRegistered);
        }
        *registered = true;
        Ok(())
    }

    fn font(&self, desc: &FontDescriptor) -> Result<FontHandle, FontError> {
        let family = match &desc.source {
            FontSource::Bundled(name) => (*name).to_string(),
            FontSource::System(name) => name.clone(),
        };
        Ok(self.intern(&family, desc.weight, desc.size_dip))
    }

    fn terminal_font(&self, family: &str, size_dip: f32) -> Result<FontHandle, FontError> {
        Ok(self.intern(family, 400, size_dip))
    }

    fn metrics(&self, font: FontHandle) -> FontMetrics {
        // Unknown handle: fall back to size 10 rather than panic (brief).
        let s = self.size_of(font).unwrap_or(10.0);
        FontMetrics {
            ascent: 0.8 * s,
            descent: 0.2 * s,
            line_gap: 0.0,
            baseline: 0.8 * s,
            cell_width: 0.6 * s,
            cell_height: 1.25 * s,
        }
    }

    fn measure(&self, font: FontHandle, text: &str) -> Result<f32, FontError> {
        let s = self.size_of(font).ok_or(FontError::UnknownHandle(font))?;
        Ok(text.chars().count() as f32 * 0.6 * s)
    }

    fn system_families(&self) -> Result<Vec<String>, FontError> {
        Ok(vec!["Fake Mono".into()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Bounds, ClipShape, Color, FontDescriptor, FontLoader, FontSource, HAlign, TextRun, VAlign,
    };

    #[test]
    fn records_ops_in_order_with_values() {
        let mut c = RecordingCanvas::new(1.5);
        let red = Color::rgba(1.0, 0.0, 0.0, 1.0);
        c.push_clip(ClipShape::Rect {
            bounds: Bounds::new(0.0, 0.0, 10.0, 10.0),
            antialiased: true,
        });
        c.fill_rect(Bounds::new(1.0, 2.0, 3.0, 4.0), red);
        c.pop_clip();
        assert_eq!(
            c.cmds,
            vec![
                DrawCmd::PushClip(ClipShape::Rect {
                    bounds: Bounds::new(0.0, 0.0, 10.0, 10.0),
                    antialiased: true
                }),
                DrawCmd::FillRect {
                    bounds: Bounds::new(1.0, 2.0, 3.0, 4.0),
                    color: red
                },
                DrawCmd::PopClip,
            ]
        );
        assert_eq!(c.dpi_scale(), 1.5);
    }

    /// The default `draw_cached_layer` records the layer's ops as if they
    /// were drawn directly, every time (no op of its own).
    #[test]
    fn cached_layer_records_its_ops_directly() {
        let mut c = RecordingCanvas::new(1.0);
        let red = Color::rgba(1.0, 0.0, 0.0, 1.0);
        let fill = DrawCmd::FillRect {
            bounds: Bounds::new(1.0, 2.0, 3.0, 4.0),
            color: red,
        };
        let req = crate::LayerRequest {
            id: 1,
            version: 1,
            allow_stale: false,
        };
        for _ in 0..2 {
            c.draw_cached_layer(req, Bounds::new(0.0, 0.0, 10.0, 10.0), &mut |c| {
                c.fill_rect(Bounds::new(1.0, 2.0, 3.0, 4.0), red)
            });
        }
        assert_eq!(c.cmds, vec![fill.clone(), fill]);
    }

    #[test]
    fn transform_is_tracked() {
        let mut c = RecordingCanvas::new(1.0);
        assert_eq!(c.transform(), crate::Affine::IDENTITY);
        c.set_transform(crate::Affine::scale_translate(0.5, 1.0, 2.0));
        assert_eq!(c.transform(), crate::Affine::scale_translate(0.5, 1.0, 2.0));
    }

    #[test]
    fn text_is_recorded_with_owned_string() {
        let mut c = RecordingCanvas::new(1.0);
        let fonts = FakeFontLoader::new();
        let f = fonts.terminal_font("Mono", 10.0).unwrap();
        c.draw_text(&TextRun {
            text: "ab",
            font: f,
            bounds: Bounds::new(0.0, 0.0, 6.0, 12.5),
            color: Color::TRANSPARENT,
            h_align: HAlign::Leading,
            v_align: VAlign::Top,
            wrap: true,
            clip: false,
            color_glyphs: true,
        });
        assert!(matches!(&c.cmds[0], DrawCmd::Text { text, wrap: true, .. } if text == "ab"));
    }

    #[test]
    fn fake_font_loader_is_deterministic_and_interns() {
        let fonts = FakeFontLoader::new();
        let d = FontDescriptor {
            source: FontSource::Bundled("X"),
            weight: 400,
            size_dip: 10.0,
        };
        let a = fonts.font(&d).unwrap();
        let b = fonts.font(&d).unwrap();
        assert_eq!(a, b);
        let m = fonts.metrics(a);
        assert_eq!((m.cell_width, m.cell_height), (6.0, 12.5));
        assert_eq!(fonts.measure(a, "abc").unwrap(), 18.0);
        assert!(fonts.register_bundled(&[]).is_ok());
        assert!(matches!(
            fonts.register_bundled(&[]),
            Err(crate::FontError::AlreadyRegistered)
        ));
    }
}
