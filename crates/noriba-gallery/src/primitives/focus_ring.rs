//! Focus ring primitive (spec §3.1 #5, §6.5 Focused row).
//!
//! Layer 1: 4px halo, `primary_soft` at alpha 0.45 — draws OUTSIDE
//! the widget's rect so it doesn't overlap content.
//! Layer 2: 1.5px `primary` border on the widget's rect — the crisp
//! inner outline that gives focus its "clicked-in" feel.

use crate::primitives::Rect;
use crate::tokens::{Palette, Radius};
use noriba_render::{Bounds, Canvas, Color};

pub struct FocusRing {
    pub rect: Rect,
    pub radius: Radius,
}

impl FocusRing {
    pub fn new(rect: Rect, radius: Radius) -> Self {
        Self { rect, radius }
    }
}

impl FocusRing {
    pub fn draw(&self, canvas: &mut dyn Canvas, palette: &Palette) {
        // Halo: expand rect by 4px outward, stroke it 4px wide at
        // 0.45 alpha of primary_soft.
        let halo = Bounds {
            left: self.rect.x - 2.0,
            top: self.rect.y - 2.0,
            right: self.rect.right() + 2.0,
            bottom: self.rect.bottom() + 2.0,
        };
        let halo_radius = self.radius.px(self.rect.height + 4.0);
        let [hr, hg, hb, _] = palette.primary_soft.to_rgba_f32(1.0);
        canvas.stroke_rounded_rect(
            halo,
            halo_radius,
            Color {
                r: hr,
                g: hg,
                b: hb,
                a: 0.45,
            },
            4.0,
        );

        // Inner border: 1.5px `primary` on the widget rect itself.
        let inner_radius = self.radius.px(self.rect.height);
        let [ir, ig, ib, ia] = palette.primary.to_rgba_f32(1.0);
        canvas.stroke_rounded_rect(
            Bounds::from(self.rect),
            inner_radius,
            Color {
                r: ir,
                g: ig,
                b: ib,
                a: ia,
            },
            1.5,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_stores_inputs() {
        let f = FocusRing::new(Rect::new(0.0, 0.0, 100.0, 40.0), Radius::Full);
        assert_eq!(f.rect.width, 100.0);
        assert_eq!(f.radius, Radius::Full);
    }

    #[test]
    fn draw_strokes_the_halo_then_the_inner_border() {
        use noriba_render::{DrawCmd, RecordingCanvas};

        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        let rect = Rect::new(10.0, 10.0, 100.0, 40.0);
        let mut canvas = RecordingCanvas::new(1.0);
        FocusRing::new(rect, Radius::Full).draw(&mut canvas, &palette);

        let [hr, hg, hb, _] = palette.primary_soft.to_rgba_f32(1.0);
        let [ir, ig, ib, ia] = palette.primary.to_rgba_f32(1.0);
        assert_eq!(
            canvas.cmds,
            vec![
                DrawCmd::StrokeRoundedRect {
                    bounds: Bounds {
                        left: 8.0,
                        top: 8.0,
                        right: 112.0,
                        bottom: 52.0
                    },
                    radius: 22.0,
                    color: Color {
                        r: hr,
                        g: hg,
                        b: hb,
                        a: 0.45
                    },
                    width: 4.0,
                },
                DrawCmd::StrokeRoundedRect {
                    bounds: Bounds::from(rect),
                    radius: 20.0,
                    color: Color {
                        r: ir,
                        g: ig,
                        b: ib,
                        a: ia
                    },
                    width: 1.5,
                },
            ]
        );
    }
}
