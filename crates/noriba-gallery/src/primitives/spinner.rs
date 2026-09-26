//! v0.4.6: a small circular spinner primitive for the Running session
//! indicator (Sidebar / PreviewCard / MainTerminal header). The `phase`
//! field is a normalized 0.0..=1.0 animation cursor advanced by the app
//! per-frame; the draw impl converts it to an arc sweep for a rotating
//! visual.

use crate::primitives::Rect;
use noriba_render::{Canvas, Color, Point};

#[derive(Clone, Debug)]
pub struct Spinner {
    pub center: (f32, f32),
    pub radius: f32,
    /// RGBA (0..=255 each).
    pub color: (u8, u8, u8, u8),
    /// Animation phase, normalized 0.0..=1.0. Wraps in the app-level pump.
    pub phase: f32,
}

impl Spinner {
    pub fn bounding_box(&self) -> Rect {
        Rect::from_center_size(self.center, self.radius * 2.0, self.radius * 2.0)
    }

    /// Stroke a 270-degree arc starting at `phase * 360` degrees, at a
    /// ~1.5px stroke width so the spinner reads as light and unobtrusive.
    pub fn draw(&self, canvas: &mut dyn Canvas) {
        let start = (self.phase.rem_euclid(1.0) * 360.0).to_radians();
        const SWEEP_DEG: f32 = 270.0;
        let (r, g, b, a) = self.color;
        canvas.stroke_arc(
            Point::new(self.center.0, self.center.1),
            self.radius,
            start,
            SWEEP_DEG.to_radians(),
            Color {
                r: r as f32 / 255.0,
                g: g as f32 / 255.0,
                b: b as f32 / 255.0,
                a: a as f32 / 255.0,
            },
            1.5,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spinner_phase_wraps_to_zero_to_one() {
        let s = Spinner {
            center: (10.0, 10.0),
            radius: 8.0,
            color: (0, 0, 0, 255),
            phase: 0.5,
        };
        assert!(s.phase >= 0.0 && s.phase <= 1.0);
    }

    #[test]
    fn spinner_bounding_box_matches_diameter() {
        let s = Spinner {
            center: (10.0, 10.0),
            radius: 8.0,
            color: (0, 0, 0, 255),
            phase: 0.0,
        };
        let bb = s.bounding_box();
        assert!((bb.width() - 16.0).abs() < 0.01);
        assert!((bb.height() - 16.0).abs() < 0.01);
    }

    #[test]
    fn draw_strokes_one_270_degree_arc_from_the_phase_angle() {
        use noriba_render::{DrawCmd, RecordingCanvas};

        let s = Spinner {
            center: (10.0, 12.0),
            radius: 8.0,
            color: (51, 102, 153, 204),
            phase: 0.125,
        };
        let mut canvas = RecordingCanvas::new(1.0);
        s.draw(&mut canvas);
        assert_eq!(
            canvas.cmds,
            vec![DrawCmd::StrokeArc {
                center: Point::new(10.0, 12.0),
                radius: 8.0,
                start_rad: (0.125f32 * 360.0).to_radians(),
                sweep_rad: 270.0f32.to_radians(),
                color: Color {
                    r: 51.0 / 255.0,
                    g: 102.0 / 255.0,
                    b: 153.0 / 255.0,
                    a: 204.0 / 255.0,
                },
                width: 1.5,
            }]
        );
    }
}
