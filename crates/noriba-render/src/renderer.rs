use noriba_config::{FontConfig, ThemeConfig};
use noriba_terminal::{CursorStyle, Row};
use windows::Win32::Foundation::HWND;

use crate::RenderError;
use crate::device::GraphicsDevice;
use crate::grid_painter::GridPainter;
use crate::swapchain::RenderSurface;

/// Minimum and maximum zoom accepted from CLI / config. Kept generous
/// enough for presentation use but bounded to avoid ridiculous window
/// sizes or vanishingly small text.
pub const MIN_ZOOM: f32 = 0.5;
pub const MAX_ZOOM: f32 = 3.0;

/// Clamp a zoom factor into the accepted range, replacing NaN with 1.0.
/// Kept separate from `Renderer::set_zoom` so pure-logic unit tests can
/// exercise it without a Direct2D context.
pub(crate) fn clamp_zoom(factor: f32) -> f32 {
    if factor.is_nan() {
        1.0
    } else {
        factor.clamp(MIN_ZOOM, MAX_ZOOM)
    }
}

/// Owns the graphics device and swap chain and delegates the actual
/// cell-by-cell painting to `GridPainter`. Kept around (rather than
/// having callers talk to `GridPainter` directly) so `noriba-gui` sees
/// no interface change while frame ownership is split out — see
/// `docs/superpowers/plans/2026-09-12-noriba-p2.5-render-prep.md`. A
/// later task moves this ownership into the app and deletes `Renderer`.
pub struct Renderer {
    device: GraphicsDevice,
    surface: RenderSurface,
    painter: GridPainter,
    /// Current DPI scale relative to 96 DPI. Starts at 1.0 and moves on
    /// WM_DPICHANGED. Passed down into `painter` when rebuilding its text
    /// engine, so `cell_size()` reflects the physical pixel footprint
    /// after every rescale.
    dpi_scale: f32,
    /// Display zoom factor applied via `Frame::set_scale` at the start of
    /// every `draw` call. `1.0` = no scaling (identity). Does not affect
    /// `cell_size()` — callers compose zoom into window sizing
    /// themselves. Kept in the clamped `[MIN_ZOOM, MAX_ZOOM]` range so
    /// `set_zoom` can accept any incoming float.
    zoom_factor: f32,
}

impl Renderer {
    pub fn new(
        hwnd: HWND,
        width: u32,
        height: u32,
        font: &FontConfig,
        theme: &ThemeConfig,
        dpi_scale: f32,
        zoom_factor: f32,
    ) -> Result<Self, RenderError> {
        let device = GraphicsDevice::new()?;
        let surface = RenderSurface::new(&device, hwnd, width, height)?;
        let dpi_scale = dpi_scale.max(0.1);
        let painter = GridPainter::new(&device, font, theme, dpi_scale)?;

        Ok(Self {
            device,
            surface,
            painter,
            dpi_scale,
            zoom_factor: clamp_zoom(zoom_factor),
        })
    }

    pub fn cell_size(&self) -> (f32, f32) {
        self.painter.cell_size()
    }

    /// Update the display zoom factor. Takes effect on the next `draw`.
    /// Values outside `[MIN_ZOOM, MAX_ZOOM]` are clamped.
    pub fn set_zoom(&mut self, factor: f32) {
        self.zoom_factor = clamp_zoom(factor);
    }

    /// Current clamped zoom factor.
    pub fn zoom_factor(&self) -> f32 {
        self.zoom_factor
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        self.surface.resize(&self.device, width, height)
    }

    /// Current DPI scale factor (1.0 = 96 DPI). Callers use this to
    /// convert between DIP and physical-pixel space when they cannot
    /// derive it from `cell_size()` alone.
    pub fn dpi_scale(&self) -> f32 {
        self.dpi_scale
    }

    /// Rebuild the DirectWrite text pipeline at a new DPI scale.
    /// `scale` is relative to 96 DPI (1.5 = 150%, 2.0 = 200%). Called
    /// from `App::rescale` after WM_DPICHANGED arrives; the caller
    /// (`Runner::on_dpi_changed`) follows up by re-deriving the target
    /// client size from the new `cell_size()` (via
    /// `App::desired_client_size`) and pushing it through
    /// `Window::set_client_size`. The old behavior of recomputing cols/
    /// rows from WM_SIZE no longer applies — the fixed-grid model
    /// treats cols/rows as user-authoritative.
    pub fn rebuild_text_engine_for_dpi(&mut self, scale: f32) -> Result<(), RenderError> {
        let clamped = scale.max(0.1);
        if (clamped - self.dpi_scale).abs() < f32::EPSILON {
            return Ok(());
        }
        self.painter
            .rebuild_text_engine_for_dpi(&self.device, clamped)?;
        self.dpi_scale = clamped;
        Ok(())
    }

    /// Draw the `rows` visible in the current viewport, optionally drawing
    /// the terminal cursor at `(col, row)` in the given style. `cursor` is
    /// `None` when the caller wants no cursor at all — either the blink is
    /// in its off phase or the user has scrolled into history and the
    /// cursor should stay hidden.
    ///
    /// `rows.len()` should equal `lines`; the caller (`App::render`) builds
    /// this snapshot from `Session::visible_rows()` so scrollback and the
    /// live grid can share the same draw path.
    ///
    /// `selection_spans` is a list of `(screen_row, col_start,
    /// col_end_inclusive)` triples the caller pre-translated from
    /// buffer to viewport coords; anything outside the visible rectangle
    /// is expected to be filtered out already. Empty means no highlight.
    ///
    /// `composition` is `Some((text, attrs, cursor_wchar, cursor_col,
    /// cursor_row))` when an IME composition is active — see
    /// `GridPainter::paint` for the full contract.
    pub fn draw(
        &mut self,
        rows: &[&Row],
        cols: u16,
        lines: u16,
        cursor: Option<(u16, u16, CursorStyle)>,
        selection_spans: &[(u16, u16, u16)],
        composition: Option<(&str, &[u8], usize, u16, u16)>,
    ) -> Result<(), RenderError> {
        let frame = self.surface.begin_frame(&self.device);
        let ctx = frame.context();

        // Apply the zoom transform for the whole frame. The Clear call
        // below still fills the full backbuffer (transform does not
        // affect Clear) so no letterbox handling is needed here — the
        // shrink case exposes the theme bg colour, the grow case simply
        // draws content past the backbuffer edge and is clipped by the
        // OS-provided render target automatically.
        frame.set_scale(self.zoom_factor);

        unsafe { ctx.Clear(Some(&self.painter.background())) };

        self.painter.paint(
            ctx,
            (0.0, 0.0),
            rows,
            cols,
            lines,
            cursor,
            selection_spans,
            composition,
        )?;

        // Restore identity so any subsequent draw path that skips
        // set_scale (there are none today, but future features
        // shouldn't have to remember) starts from a clean state.
        frame.reset_transform();
        frame.present()
    }
}

#[cfg(test)]
mod zoom_tests {
    // Zoom clamping is a pure computation; test it via a small helper
    // that doesn't need Direct2D. `Renderer::set_zoom` should route
    // through this helper.
    use super::clamp_zoom;

    #[test]
    fn clamp_zoom_leaves_reasonable_values_alone() {
        assert_eq!(clamp_zoom(1.0), 1.0);
        assert_eq!(clamp_zoom(1.5), 1.5);
        assert_eq!(clamp_zoom(2.0), 2.0);
    }

    #[test]
    fn clamp_zoom_clamps_below_min_and_above_max() {
        assert_eq!(clamp_zoom(0.1), 0.5);
        assert_eq!(clamp_zoom(5.0), 3.0);
        assert!(!clamp_zoom(f32::NAN).is_nan());
    }
}
