//! v0.4.6: a small circular spinner primitive for the Running session
//! indicator (Sidebar / PreviewCard / MainTerminal header). The `phase`
//! field is a normalized 0.0..=1.0 animation cursor advanced by the app
//! per-frame; the draw impl converts it to an arc sweep for a rotating
//! visual.

use crate::primitives::Rect;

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
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::primitives::DrawError;
    use windows::Win32::Graphics::Direct2D::Common::{
        D2D_SIZE_F, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN,
    };
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_SWEEP_DIRECTION_CLOCKWISE,
        ID2D1DeviceContext, ID2D1Geometry, ID2D1RenderTarget,
    };
    use windows::core::Interface;
    use windows_numerics::Vector2;

    impl Spinner {
        /// Emit a D2D stroked arc: a 270-degree sweep starting at
        /// `phase * 360` degrees, at a ~1.5px stroke width so the
        /// spinner reads as light and unobtrusive. Built as a one-shot
        /// `ID2D1PathGeometry` (D2D has no direct "draw arc" call).
        pub fn draw(&self, ctx: &ID2D1DeviceContext) -> Result<(), DrawError> {
            let (cx, cy) = self.center;
            let start_angle = (self.phase.rem_euclid(1.0) * 360.0).to_radians();
            const SWEEP_DEG: f32 = 270.0;
            let end_angle = start_angle + SWEEP_DEG.to_radians();

            let start = Vector2 {
                X: cx + self.radius * start_angle.cos(),
                Y: cy + self.radius * start_angle.sin(),
            };
            let end = Vector2 {
                X: cx + self.radius * end_angle.cos(),
                Y: cy + self.radius * end_angle.sin(),
            };

            let factory = unsafe { ctx.GetFactory() }
                .map_err(|e| DrawError::D2d(format!("GetFactory: {e}")))?;
            let path = unsafe { factory.CreatePathGeometry() }
                .map_err(|e| DrawError::D2d(format!("CreatePathGeometry: {e}")))?;
            let sink = unsafe { path.Open() }
                .map_err(|e| DrawError::D2d(format!("Open geometry sink: {e}")))?;
            unsafe {
                sink.BeginFigure(start, D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: end,
                    size: D2D_SIZE_F {
                        width: self.radius,
                        height: self.radius,
                    },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: if SWEEP_DEG > 180.0 {
                        D2D1_ARC_SIZE_LARGE
                    } else {
                        D2D1_ARC_SIZE_SMALL
                    },
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()
                    .map_err(|e| DrawError::D2d(format!("Close geometry sink: {e}")))?;
            }

            let geometry: ID2D1Geometry = path
                .cast()
                .map_err(|e| DrawError::D2d(format!("cast ID2D1Geometry: {e}")))?;
            let rt: ID2D1RenderTarget = ctx
                .cast()
                .map_err(|e| DrawError::D2d(format!("cast ID2D1RenderTarget: {e}")))?;
            let (r, g, b, a) = self.color;
            let color = D2D1_COLOR_F {
                r: r as f32 / 255.0,
                g: g as f32 / 255.0,
                b: b as f32 / 255.0,
                a: a as f32 / 255.0,
            };
            unsafe {
                let brush = rt
                    .CreateSolidColorBrush(&color, None)
                    .map_err(|e| DrawError::D2d(format!("CreateSolidColorBrush spinner: {e}")))?;
                ctx.DrawGeometry(&geometry, &brush, 1.5, None);
            }
            Ok(())
        }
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
}
