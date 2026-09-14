//! One-frame RAII guard over the Direct2D device context.
//!
//! `BeginDraw` is issued by `RenderSurface::begin_frame`; `EndDraw` is
//! issued either by `Frame::present` (which then Presents the swap
//! chain) or, if the caller bailed out early with `?` or panicked, by
//! `Drop`.
//!
//! The `Drop` impl is load-bearing rather than ceremony. A context left
//! in its drawing state makes the *next* `BeginDraw` fail with
//! `D2DERR_WRONG_STATE`, and nothing recovers from that — the process
//! never paints again. Before this split the window between BeginDraw
//! and EndDraw was straight-line code inside one function; afterwards
//! it spans arbitrarily many fallible widget draws, so the guard is
//! what makes `?` safe to write there.

use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;
use windows_numerics::Matrix3x2;

use crate::RenderError;
use crate::device::GraphicsDevice;
use crate::swapchain::RenderSurface;

/// Build a Direct2D 2D affine transform that scales by `(sx, sy)` with no
/// translation.
///
/// `ID2D1DeviceContext::SetTransform` takes `windows_numerics::Matrix3x2`
/// (relocated from `windows::Foundation::Numerics` in the 0.60+ reorg,
/// now living in the separate `windows-numerics` crate). Field layout is
/// unchanged: `M11=sx, M22=sy`, remaining coefficients zero.
pub(crate) fn scale_matrix(sx: f32, sy: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: sx,
        M12: 0.0,
        M21: 0.0,
        M22: sy,
        M31: 0.0,
        M32: 0.0,
    }
}

pub struct Frame<'a> {
    device: &'a GraphicsDevice,
    surface: &'a RenderSurface,
    /// Set by `present` so the following `Drop` does not end the frame a
    /// second time. A type with a `Drop` impl cannot have fields moved
    /// out of it, so `present(self)` marks instead of consuming.
    ended: bool,
}

impl<'a> Frame<'a> {
    /// Only `RenderSurface::begin_frame` constructs a `Frame`, so the
    /// BeginDraw call and this struct cannot drift apart.
    pub(crate) fn new(device: &'a GraphicsDevice, surface: &'a RenderSurface) -> Self {
        surface.begin_draw(device);
        Self {
            device,
            surface,
            ended: false,
        }
    }

    pub fn context(&self) -> &ID2D1DeviceContext {
        self.device.d2d_context()
    }

    /// Apply a uniform scale for the rest of the frame. Exposed here so
    /// callers do not need a `windows-numerics` dependency of their own
    /// just to build a `Matrix3x2`.
    pub fn set_scale(&self, factor: f32) {
        unsafe { self.context().SetTransform(&scale_matrix(factor, factor)) };
    }

    /// Restore the identity transform. `set_scale` leaves whatever factor
    /// it was given on the context for the rest of the frame — nothing
    /// about `SetTransform` resets itself between draw calls — so a
    /// caller that scales for one thing (e.g. a preview widget) and then
    /// hands off to the next draw path without calling this would leak
    /// that scale into drawing that never asked for it. This is the
    /// standard way to leave the context in a clean, known state before
    /// the next caller — an outer widget, or the next widget in a
    /// composed frame — so it never has to guess what transform it
    /// inherited.
    pub fn reset_transform(&self) {
        unsafe { self.context().SetTransform(&scale_matrix(1.0, 1.0)) };
    }

    /// End the frame and present it. Consumes `self` so "present, then
    /// keep drawing" is not expressible.
    pub fn present(mut self) -> Result<(), RenderError> {
        self.ended = true;
        self.surface.end_draw(self.device)?;
        self.surface.present()
    }
}

impl Drop for Frame<'_> {
    fn drop(&mut self) {
        if self.ended {
            return;
        }
        // Best effort: the caller is already unwinding or bailing out,
        // so a second error has nowhere useful to go. What matters is
        // that the context leaves its drawing state.
        if let Err(e) = self.surface.end_draw(self.device) {
            tracing::warn!(error = %e, "EndDraw failed while dropping an unpresented frame");
        }
    }
}
