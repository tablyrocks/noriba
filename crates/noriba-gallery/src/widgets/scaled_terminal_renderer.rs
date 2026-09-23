//! Widget #9 — a real terminal grid, drawn small.
//!
//! This is the only widget that reaches into `noriba-render`. Everything
//! else in the gallery composes P1 primitives; this one nests an actual
//! `GridPainter` inside the gallery's frame, which is exactly what
//! P2.5's frame-ownership split made possible and what `TerminalBackdrop`
//! was standing in for until now.
//!
//! It is also the only place in the gallery that calls `SetTransform`.
//! P2's rule was "no SetTransform anywhere", and this breaks it on
//! purpose: how glyphs degrade under a scale transform IS the question
//! ("is a 0.45x preview readable"), so avoiding the transform would
//! remove the thing being measured. P3's preview cards shrink the same
//! way, so what is judged here is what ships.

use crate::primitives::Rect;

#[derive(Debug, Clone, Copy)]
pub struct ScaledTerminalRenderer {
    pub rect: Rect,
    /// 0.4 .. 0.6 in practice. Applied as a D2D scale transform.
    pub scale: f32,
}

impl ScaledTerminalRenderer {
    pub fn new(rect: Rect, scale: f32) -> Self {
        Self { rect, scale }
    }

    /// How many (cols, rows) of a `cell_w` x `cell_h` DIP grid fit in
    /// `rect` once scaled by `scale`. Pure arithmetic so it is testable
    /// on any target.
    ///
    /// An estimate offered to callers sizing a rect — **not** something
    /// `draw` consults. The draw path always paints every row it is
    /// handed and lets the clip trim the overflow, because a preview is
    /// judged on what it shows, not on a count agreeing with it.
    pub fn visible_cells(rect: Rect, scale: f32, cell_w: f32, cell_h: f32) -> (u16, u16) {
        let s = scale.max(0.01);
        let cols = (rect.width / (cell_w.max(0.01) * s)).floor().max(0.0);
        let rows = (rect.height / (cell_h.max(0.01) * s)).floor().max(0.0);
        (
            cols.min(u16::MAX as f32) as u16,
            rows.min(u16::MAX as f32) as u16,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_smaller_scale_fits_more_cells_in_the_same_rect() {
        let rect = Rect::new(0.0, 0.0, 200.0, 100.0);
        let coarse = ScaledTerminalRenderer::visible_cells(rect, 1.0, 10.0, 20.0);
        let fine = ScaledTerminalRenderer::visible_cells(rect, 0.45, 10.0, 20.0);
        assert!(fine.0 > coarse.0 && fine.1 > coarse.1);
    }

    #[test]
    fn a_degenerate_rect_shows_nothing() {
        let rect = Rect::new(0.0, 0.0, 0.0, 0.0);
        assert_eq!(
            ScaledTerminalRenderer::visible_cells(rect, 0.45, 10.0, 20.0),
            (0, 0)
        );
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::primitives::DrawError;
    use noriba_render::GridPainter;
    use noriba_terminal::Row;
    use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, ID2D1DeviceContext,
    };
    use windows_numerics::Matrix3x2;

    /// Scale by `s`, then translate by `(tx, ty)`. Multiplication order
    /// matters: the translation must NOT be scaled, so it is applied
    /// after — which in D2D's row-vector convention means putting it in
    /// M31/M32 of the combined matrix while M11/M22 carry the scale.
    fn scale_then_translate(s: f32, tx: f32, ty: f32) -> Matrix3x2 {
        Matrix3x2 {
            M11: s,
            M12: 0.0,
            M21: 0.0,
            M22: s,
            M31: tx,
            M32: ty,
        }
    }

    impl ScaledTerminalRenderer {
        /// Paint `rows` through the real `GridPainter`, shrunk by
        /// `self.scale` and placed at `self.rect`'s top-left.
        ///
        /// `ctx` must belong to the same `GraphicsDevice` that built
        /// `painter` — `GridPainter`'s brushes are device-bound and a
        /// foreign context fails at the draw call, not at compile time.
        /// The `Viewer` owns exactly one device, so its painter and its
        /// frame context always match.
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            painter: &mut GridPainter,
            rows: &[&Row],
            cols: u16,
            lines: u16,
        ) -> Result<(), DrawError> {
            let clip = D2D_RECT_F {
                left: self.rect.x,
                top: self.rect.y,
                right: self.rect.right(),
                bottom: self.rect.bottom(),
            };
            // Clip first so an oversized grid cannot bleed into the
            // neighbouring showcase section. The clip rect is evaluated
            // against the transform in force at push time, which is why
            // the push comes before `SetTransform`: it is a page-space
            // rectangle, not a grid-space one.
            //
            // The paint result is collected rather than `?`-ed out — a
            // clip (or a transform) left stacked on the shared device
            // context would corrupt the rest of the frame. Same idiom as
            // `TerminalBackdrop::draw` and `draw_clipped_header_band`.
            unsafe {
                ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                ctx.SetTransform(&scale_then_translate(self.scale, self.rect.x, self.rect.y));
            }
            // Origin stays at (0, 0): the matrix already does the
            // placement. Passing `self.rect`'s corner here as well would
            // put the offset inside the scaled space and land every card
            // in the wrong place.
            // `cursor` is always `None` here — preview cards never draw a
            // cursor — so `focused` is inert; `true` keeps the call site
            // reading as the "normal" default.
            let result = painter
                .paint(ctx, (0.0, 0.0), rows, cols, lines, None, true, &[], None)
                .map_err(|e| DrawError::D2d(format!("grid paint: {e}")));
            unsafe {
                ctx.SetTransform(&scale_then_translate(1.0, 0.0, 0.0));
                ctx.PopAxisAlignedClip();
            }
            result
        }
    }
}
