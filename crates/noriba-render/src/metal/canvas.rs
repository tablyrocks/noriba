use super::frame::MetalFrame;
use crate::backend::ShadowId;
use crate::canvas::Canvas;
use crate::text_api::TextRun;
use crate::{Affine, Bounds, ClipShape, Color, Paint, Point};

pub struct MetalCanvas<'a> {
    pub frame: &'a mut MetalFrame<'a>,
}

impl<'a> Canvas for MetalCanvas<'a> {
    fn clear(&mut self, _color: Color) {
        todo!("mac.2: clear")
    }
    fn fill_rect(&mut self, _bounds: Bounds, _color: Color) {
        todo!("mac.2: fill_rect")
    }
    fn stroke_rect(&mut self, _bounds: Bounds, _color: Color, _width: f32) {
        todo!("mac.2: stroke_rect")
    }
    fn fill_rounded_rect(&mut self, _bounds: Bounds, _radius: f32, _paint: &Paint) {
        todo!("mac.2: fill_rounded_rect")
    }
    fn stroke_rounded_rect(&mut self, _bounds: Bounds, _radius: f32, _color: Color, _width: f32) {
        todo!("mac.2: stroke_rounded_rect")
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
        todo!("mac.2: stroke_arc")
    }
    fn draw_text(&mut self, _run: &TextRun<'_>) {
        todo!("mac.2: draw_text")
    }
    fn draw_shadow(&mut self, _shadow: ShadowId, _bounds: Bounds) {
        todo!("mac.2: draw_shadow")
    }
    fn push_clip(&mut self, _clip: ClipShape) {
        todo!("mac.2: push_clip")
    }
    fn pop_clip(&mut self) {
        todo!("mac.2: pop_clip")
    }
    fn transform(&self) -> Affine {
        todo!("mac.2: transform")
    }
    fn set_transform(&mut self, _t: Affine) {
        todo!("mac.2: set_transform")
    }
    fn dpi_scale(&self) -> f32 {
        todo!("mac.2: dpi_scale")
    }
}
