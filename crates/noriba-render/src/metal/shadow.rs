//! Elevation shadows for the Metal backend (v0.5.0-mac.5b spec §4).
//!
//! Unlike Direct2D, nothing is baked: `create_shadow` only registers the
//! spec, and `draw_shadow` draws one quad per layer whose fragment shader
//! evaluates a Gaussian-blurred rounded rectangle analytically (Evan
//! Wallace, "Fast Rounded Rectangle Shadows"). The geometry rules mirror
//! `d2d/shadow.rs` so both backends place the same shadow.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;

use objc2_metal::{MTLPrimitiveType, MTLRenderCommandEncoder};

use super::{MetalCanvas, ShadowVertex};
use crate::backend::{ShadowId, ShadowSpec, shadow_spec_key};
use crate::{Bounds, Color};

/// Registered specs, deduped by [`shadow_spec_key`].
#[derive(Debug, Default)]
pub struct ShadowStore {
    specs: Vec<ShadowSpec>,
    index: HashMap<Vec<u32>, ShadowId>,
}

pub type ShadowStoreRef = Rc<RefCell<ShadowStore>>;

impl ShadowStore {
    /// The id of `spec`, registering it on first sight.
    pub fn register(&mut self, spec: &ShadowSpec) -> ShadowId {
        let key = shadow_spec_key(spec);
        if let Some(id) = self.index.get(&key) {
            return *id;
        }
        let id = ShadowId(self.specs.len() as u32);
        self.specs.push(spec.clone());
        self.index.insert(key, id);
        id
    }

    pub fn get(&self, id: ShadowId) -> Option<&ShadowSpec> {
        self.specs.get(id.0 as usize)
    }
}

/// One layer's draw: `rect` is the inflated, offset shape (DIP) whose
/// blurred silhouette is the shadow; the quad covers `rect` grown by
/// `margin` on every side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowQuad {
    pub rect: Bounds,
    pub corner_radius: f32,
    pub sigma: f32,
    pub margin: f32,
    pub color: Color,
}

impl ShadowQuad {
    /// The quad actually rasterised: `rect` grown by `margin`.
    pub fn quad_bounds(&self) -> Bounds {
        Bounds::new(
            self.rect.left - self.margin,
            self.rect.top - self.margin,
            self.rect.right + self.margin,
            self.rect.bottom + self.margin,
        )
    }
}

/// Per-layer quads for `spec` behind `target` (DIP), in layer order.
pub fn shadow_quads(spec: &ShadowSpec, target: Bounds) -> Vec<ShadowQuad> {
    spec.layers
        .iter()
        .map(|l| {
            let rect = Bounds::new(
                target.left + l.offset.x - l.spread,
                target.top + l.offset.y - l.spread,
                target.right + l.offset.x + l.spread,
                target.bottom + l.offset.y + l.spread,
            );
            ShadowQuad {
                rect,
                corner_radius: (spec.corner_radius + l.spread).max(0.0),
                sigma: (l.blur_radius / 2.0).max(0.5),
                margin: (l.blur_radius + l.spread.abs() + 2.0).ceil(),
                color: l.color,
            }
        })
        .collect()
}

impl MetalCanvas {
    /// `Canvas::draw_shadow`: one analytic-blur quad per layer. An unknown
    /// id is a deferred error (surfaced by `end_frame`), like Direct2D.
    pub(super) fn draw_shadow_impl(&mut self, shadow: ShadowId, target: Bounds) {
        let quads = match self.shadows.borrow().get(shadow) {
            Some(spec) => shadow_quads(spec, target),
            None => {
                if self.error.is_none() {
                    self.error = Some(crate::RenderError::Init(format!(
                        "draw_shadow: unknown {shadow:?}"
                    )));
                }
                return;
            }
        };
        if !self.can_draw() {
            return;
        }
        let s = self.dpi_scale;
        self.encoder.setRenderPipelineState(&self.shadow_pipeline);
        for q in quads {
            let quad = q.quad_bounds();
            if !self.visible(quad) {
                continue;
            }
            let shape = self.transform_bounds(q.rect);
            let rect = [
                shape.left * s,
                shape.top * s,
                shape.right * s,
                shape.bottom * s,
            ];
            let params = [q.corner_radius * s, q.sigma * s, 0.0, 0.0];
            let color = [q.color.r, q.color.g, q.color.b, q.color.a];
            let corners = [
                (quad.left, quad.top),
                (quad.left, quad.bottom),
                (quad.right, quad.top),
                (quad.right, quad.bottom),
            ];
            let vertices = corners.map(|(x, y)| {
                let (nx, ny) = self.dip_to_ndc(x, y);
                ShadowVertex {
                    position: [nx, ny],
                    _pad: [0.0; 2],
                    rect,
                    params,
                    color,
                }
            });
            // SAFETY: `vertices` is a live `#[repr(C)]` array matching the
            // shader's `ShadowVertexIn`; Metal copies the bytes during the
            // call, and the vertex count matches the array length.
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Point, ShadowLayerSpec};

    fn layer(offset_y: f32, blur: f32, spread: f32) -> ShadowLayerSpec {
        ShadowLayerSpec {
            color: Color::rgba(0.0, 0.5, 0.5, 0.1),
            offset: Point::new(0.0, offset_y),
            blur_radius: blur,
            spread,
        }
    }

    #[test]
    fn quad_applies_offset_spread_sigma_and_margin() {
        let spec = ShadowSpec {
            layers: vec![layer(4.0, 20.0, -2.0)],
            corner_radius: 20.0,
        };
        let q = shadow_quads(&spec, Bounds::new(10.0, 10.0, 110.0, 60.0));
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].rect, Bounds::new(12.0, 16.0, 108.0, 62.0));
        assert_eq!(q[0].corner_radius, 18.0);
        assert_eq!(q[0].sigma, 10.0);
        assert_eq!(q[0].margin, 24.0);
        assert_eq!(q[0].quad_bounds(), Bounds::new(-12.0, -8.0, 132.0, 86.0));
    }

    #[test]
    fn sigma_and_radius_have_floors() {
        let spec = ShadowSpec {
            layers: vec![layer(0.0, 0.0, -30.0)],
            corner_radius: 20.0,
        };
        let q = shadow_quads(&spec, Bounds::new(0.0, 0.0, 100.0, 100.0));
        assert_eq!(q[0].sigma, 0.5);
        assert_eq!(q[0].corner_radius, 0.0);
    }

    #[test]
    fn register_dedupes_identical_specs() {
        let mut store = ShadowStore::default();
        let a = ShadowSpec {
            layers: vec![layer(4.0, 20.0, -2.0)],
            corner_radius: 20.0,
        };
        let b = ShadowSpec {
            layers: vec![layer(12.0, 32.0, -4.0)],
            corner_radius: 20.0,
        };
        let id_a = store.register(&a);
        assert_eq!(store.register(&a), id_a);
        let id_b = store.register(&b);
        assert_ne!(id_a, id_b);
        assert_eq!(store.get(id_b), Some(&b));
        assert_eq!(store.get(ShadowId(99)), None);
    }

    #[test]
    fn shadow_is_darkest_near_the_shape_and_zero_outside_the_quad() {
        use crate::canvas::Canvas;
        use crate::metal::test_support::Offscreen;

        let Some(off) = Offscreen::new(
            "shadow_is_darkest_near_the_shape_and_zero_outside_the_quad",
            200,
            120,
        ) else {
            return;
        };
        let spec = ShadowSpec {
            layers: vec![ShadowLayerSpec {
                color: Color::rgba(1.0, 0.0, 0.0, 1.0),
                offset: Point::new(0.0, 0.0),
                blur_radius: 20.0,
                spread: 0.0,
            }],
            corner_radius: 8.0,
        };
        let id = off.shadows.borrow_mut().register(&spec);
        // Shape 60..140 x 40..80; quad reaches 22 DIP beyond it.
        let buf = off.render(1.0, |canvas| {
            canvas.draw_shadow(id, Bounds::new(60.0, 40.0, 140.0, 80.0));
        });
        let red = |x: usize, y: usize| off.rgb(&buf, x, y).0;
        // Inside the shape the Gaussian is near its peak.
        assert!(red(100, 60) > 200, "centre too light: {}", red(100, 60));
        // Monotonic fall-off to the right of the shape.
        let samples: Vec<u8> = [140, 146, 152, 158].iter().map(|&x| red(x, 60)).collect();
        assert!(
            samples.windows(2).all(|w| w[0] >= w[1]),
            "not monotonic: {samples:?}"
        );
        assert!(samples[0] > samples[3], "no fall-off: {samples:?}");
        // Outside the quad (x > 162) nothing is drawn.
        assert_eq!(red(170, 60), 0);
        assert_eq!(red(5, 5), 0);
    }

    #[test]
    fn unknown_shadow_id_is_a_deferred_error() {
        use crate::backend::{RenderBackend, RenderFrame};
        let Some(mut backend) =
            crate::metal::test_support::metal_backend("unknown_shadow_id_is_a_deferred_error")
        else {
            return;
        };
        backend.resize(32, 32).unwrap();
        let before = backend.present_count();
        let mut frame = backend.begin_frame(1.0).unwrap();
        frame
            .canvas()
            .draw_shadow(ShadowId(42), Bounds::new(0.0, 0.0, 8.0, 8.0));
        assert!(frame.end_frame().is_err());
        assert_eq!(
            backend.present_count(),
            before,
            "errored frame must not present"
        );
    }
}
