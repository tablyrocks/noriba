//! Focus ring primitive (spec §3.1 #5, §6.5 Focused row).
//!
//! Layer 1: 4px halo, teal-soft #99F6E4 at alpha 0.45 — draws OUTSIDE
//! the widget's rect so it doesn't overlap content.
//! Layer 2: 1.5px teal border on the widget's rect — the crisp inner
//! outline that gives focus its "clicked-in" feel.

use crate::primitives::Rect;
use crate::tokens::Radius;

pub struct FocusRing {
    pub rect: Rect,
    pub radius: Radius,
}

impl FocusRing {
    pub fn new(rect: Rect, radius: Radius) -> Self {
        Self { rect, radius }
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::primitives::DrawError;
    use crate::tokens::Palette;
    use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ROUNDED_RECT, ID2D1DeviceContext, ID2D1RenderTarget,
    };
    use windows::core::Interface;

    impl FocusRing {
        pub fn draw(&self, ctx: &ID2D1DeviceContext, palette: &Palette) -> Result<(), DrawError> {
            let rt: ID2D1RenderTarget = ctx
                .cast()
                .map_err(|e| DrawError::D2d(format!("cast ID2D1RenderTarget: {e}")))?;

            // Halo: expand rect by 4px outward, stroke it 4px wide at
            // 0.45 alpha of primary_teal_soft.
            let halo_rect = D2D_RECT_F {
                left: self.rect.x - 2.0,
                top: self.rect.y - 2.0,
                right: self.rect.right() + 2.0,
                bottom: self.rect.bottom() + 2.0,
            };
            let halo_radius = self.radius.px(self.rect.height + 4.0);
            let halo_rounded = D2D1_ROUNDED_RECT {
                rect: halo_rect,
                radiusX: halo_radius,
                radiusY: halo_radius,
            };
            let [hr, hg, hb, _] = palette.primary_teal_soft.to_rgba_f32(1.0);
            let halo_brush = unsafe {
                rt.CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: hr,
                        g: hg,
                        b: hb,
                        a: 0.45,
                    },
                    None,
                )
                .map_err(|e| DrawError::D2d(format!("halo brush: {e}")))?
            };
            unsafe {
                ctx.DrawRoundedRectangle(&halo_rounded, &halo_brush, 4.0, None);
            }

            // Inner border: 1.5px teal on the widget rect itself.
            let inner_radius = self.radius.px(self.rect.height);
            let inner_rounded = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: self.rect.x,
                    top: self.rect.y,
                    right: self.rect.right(),
                    bottom: self.rect.bottom(),
                },
                radiusX: inner_radius,
                radiusY: inner_radius,
            };
            let [ir, ig, ib, ia] = palette.primary_teal.to_rgba_f32(1.0);
            let inner_brush = unsafe {
                rt.CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: ir,
                        g: ig,
                        b: ib,
                        a: ia,
                    },
                    None,
                )
                .map_err(|e| DrawError::D2d(format!("inner brush: {e}")))?
            };
            unsafe {
                ctx.DrawRoundedRectangle(&inner_rounded, &inner_brush, 1.5, None);
            }
            Ok(())
        }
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
}
