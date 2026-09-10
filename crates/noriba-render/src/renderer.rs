use noriba_config::{FontConfig, RgbColor, ThemeConfig};
use noriba_terminal::{Color, CursorStyle, Row, char_cell_width, cluster_cell_width};
use std::collections::HashMap;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE, ID2D1DeviceContext, ID2D1RenderTarget, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_PIXEL_GEOMETRY_RGB, DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC, IDWriteFactory,
};
use windows::core::Interface;

use crate::RenderError;
use crate::device::GraphicsDevice;
use crate::swapchain::RenderSurface;
use crate::text::TextEngine;

/// Cap on the number of unique 24-bit RGB brushes we keep cached at once.
/// Real terminal frames rarely use more than a few dozen distinct RGB
/// triples, so this is generous; if a wildly colourful frame ever blows
/// past it we simply flush the cache and start over rather than growing
/// unbounded.
const MAX_RGB_CACHE: usize = 1024;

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

/// Build a Direct2D 2D affine transform that scales by `(sx, sy)` with no
/// translation. Kept tiny and inline-friendly because both the per-frame
/// transform apply and the identity reset in `draw` route through it.
///
/// In `windows-rs =0.58.0`, `ID2D1DeviceContext::SetTransform` takes
/// `windows::Foundation::Numerics::Matrix3x2`, not a `D2D_MATRIX_3X2_F`
/// from the `Direct2D::Common` module (that type does not exist in this
/// build) — the field layout is otherwise identical: `M11=sx, M22=sy`,
/// remaining coefficients zero.
fn scale_matrix(sx: f32, sy: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: sx,
        M12: 0.0,
        M21: 0.0,
        M22: sy,
        M31: 0.0,
        M32: 0.0,
    }
}

pub struct Renderer {
    device: GraphicsDevice,
    surface: RenderSurface,
    text: TextEngine,
    /// Font family the caller originally asked for. Kept so
    /// `rebuild_text_engine_for_dpi` can rebuild `text` at a new scale
    /// without the caller having to remember what font was in use.
    font_family: String,
    /// Base font size in DIPs (matches `FontConfig::size`). The actual
    /// TextEngine is created at `font_size * dpi_scale` so a
    /// 150%-scaled monitor renders glyphs 1.5x taller physically
    /// without needing the D2D context's DPI to move.
    font_size: f32,
    /// Current DPI scale relative to 96 DPI. Starts at 1.0 and moves on
    /// WM_DPICHANGED. Multiplied into the DirectWrite font size when
    /// rebuilding `text`, so `cell_size()` reflects the physical pixel
    /// footprint after every rescale.
    dpi_scale: f32,
    /// Pre-allocated 256-colour palette (indices 0-255 fully populated).
    palette: Vec<ID2D1SolidColorBrush>,
    default_fg: ID2D1SolidColorBrush,
    default_bg: ID2D1SolidColorBrush,
    /// Cached render target used to mint additional RGB brushes on demand.
    render_target: ID2D1RenderTarget,
    /// LRU-style cache of 24-bit RGB brushes minted on the fly.
    rgb_brushes: HashMap<(u8, u8, u8), ID2D1SolidColorBrush>,
    /// Colour used by the per-frame `Clear` call before the background pass
    /// runs. Kept in sync with `theme.default_bg` so a theme change is
    /// visible even on cells the shell hasn't touched.
    bg_clear: D2D1_COLOR_F,
    /// Fill applied to selected cells, painted after the background pass
    /// (so it can honour per-cell bg colours the shell set explicitly)
    /// and before the foreground pass (so glyphs stay legible on top).
    selection_bg: ID2D1SolidColorBrush,
    /// Dimmed foreground brush for the composition overlay `Hint` style
    /// (attr 3, ATOK inline hints like `《私》`). Half-opacity `default_fg`.
    hint_brush: ID2D1SolidColorBrush,
    /// Display zoom factor applied via `ID2D1DeviceContext::SetTransform`
    /// at the start of every `draw` call. `1.0` = no scaling (identity).
    /// Does not affect `cell_size()` — callers compose zoom into window
    /// sizing themselves. Kept in the clamped `[MIN_ZOOM, MAX_ZOOM]`
    /// range so `set_zoom` can accept any incoming float.
    zoom_factor: f32,
}

fn hr<E: std::fmt::Display>(msg: &str, e: E) -> RenderError {
    RenderError::Hr(format!("{msg}: {e}"))
}

/// Pin the D2D context's text pipeline to ClearType + subpixel RGB +
/// `NATURAL_SYMMETRIC` rendering, keeping the per-user gamma / contrast /
/// cleartype-level values the system already carries. Called at Renderer
/// construction and again whenever we drop and rebuild the D2D context
/// (e.g. on a DPI change).
///
/// SAFETY: `ctx` and `factory` must remain valid for the duration of this
/// call. All DirectWrite / Direct2D calls it wraps are FFI and are marked
/// unsafe individually.
fn apply_text_rendering_params(
    ctx: &ID2D1DeviceContext,
    factory: &IDWriteFactory,
) -> Result<(), RenderError> {
    unsafe {
        ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
        let defaults = factory
            .CreateRenderingParams()
            .map_err(|e| hr("CreateRenderingParams", e))?;
        let custom = factory
            .CreateCustomRenderingParams(
                defaults.GetGamma(),
                defaults.GetEnhancedContrast(),
                defaults.GetClearTypeLevel(),
                DWRITE_PIXEL_GEOMETRY_RGB,
                DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
            )
            .map_err(|e| hr("CreateCustomRenderingParams", e))?;
        // ID2D1RenderTarget::SetTextRenderingParams returns void — nothing
        // to bubble up. The Result-returning variant lives on ID2D1CommandSink,
        // which we do not use.
        ctx.SetTextRenderingParams(&custom);
    }
    Ok(())
}

fn rgb(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

/// Full 256-colour xterm palette assembled from the user-configurable
/// 16-colour theme:
///
/// - 0..=15   : `theme.palette` (config-driven; theme = ANSI 8+8)
/// - 16..=231 : a 6x6x6 RGB cube using the standard xterm ramp
///   (0, 95, 135, 175, 215, 255)
/// - 232..=255: 24 grey levels from 8/8/8 up to 238/238/238 in steps of 10
///
/// Only the first 16 slots are theme-controlled because standard themes
/// (Solarized, Gruvbox, One Dark, …) define the base 16 and inherit the
/// xterm ramp for the rest; asking users to enumerate 240 extra colours
/// would be needless friction.
fn build_256_palette(theme_16: &[RgbColor; 16]) -> Vec<(u8, u8, u8)> {
    let mut out = Vec::with_capacity(256);
    for c in theme_16 {
        out.push((c.0, c.1, c.2));
    }
    const CUBE_LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    for &r in &CUBE_LEVELS {
        for &g in &CUBE_LEVELS {
            for &b in &CUBE_LEVELS {
                out.push((r, g, b));
            }
        }
    }
    for i in 0..24u8 {
        let v = 8 + i * 10;
        out.push((v, v, v));
    }
    out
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
        let effective_size = (font.size * dpi_scale.max(0.1)).max(1.0);
        let text = TextEngine::new(&device, &font.family, effective_size)?;

        // ID2D1DeviceContext inherits from ID2D1RenderTarget; cast once and
        // stash the render target so on-demand brush creation can reuse it.
        let render_target: ID2D1RenderTarget = device
            .d2d_context()
            .cast()
            .map_err(|e| hr("cast ID2D1RenderTarget", e))?;

        // Force ClearType even when the OS-wide "smooth edges of screen
        // fonts" toggle degrades DirectWrite's default to GRAYSCALE, and
        // pin the rendering params to NATURAL_SYMMETRIC + RGB subpixel
        // geometry so DirectWrite uses the crisp subpixel path irrespective
        // of what the user's ClearType tuner wrote to the OS. Gamma /
        // contrast / cleartype level are taken from the system defaults so
        // per-monitor calibration is still respected.
        apply_text_rendering_params(device.d2d_context(), device.dwrite_factory())?;

        let mut palette = Vec::with_capacity(256);
        for (r, g, b) in build_256_palette(&theme.palette) {
            let brush = unsafe { render_target.CreateSolidColorBrush(&rgb(r, g, b), None) }
                .map_err(|e| hr("CreateSolidColorBrush palette", e))?;
            palette.push(brush);
        }
        let default_fg = unsafe {
            render_target.CreateSolidColorBrush(
                &rgb(theme.default_fg.0, theme.default_fg.1, theme.default_fg.2),
                None,
            )
        }
        .map_err(|e| hr("CreateSolidColorBrush default_fg", e))?;
        let default_bg = unsafe {
            render_target.CreateSolidColorBrush(
                &rgb(theme.default_bg.0, theme.default_bg.1, theme.default_bg.2),
                None,
            )
        }
        .map_err(|e| hr("CreateSolidColorBrush default_bg", e))?;
        let bg_clear = rgb(theme.default_bg.0, theme.default_bg.1, theme.default_bg.2);
        let selection_bg = unsafe {
            render_target.CreateSolidColorBrush(
                &rgb(
                    theme.selection_bg.0,
                    theme.selection_bg.1,
                    theme.selection_bg.2,
                ),
                None,
            )
        }
        .map_err(|e| hr("CreateSolidColorBrush selection_bg", e))?;
        let hint_brush = unsafe {
            render_target.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: theme.default_fg.0 as f32 / 255.0,
                    g: theme.default_fg.1 as f32 / 255.0,
                    b: theme.default_fg.2 as f32 / 255.0,
                    a: 0.5,
                },
                None,
            )
        }
        .map_err(|e| hr("CreateSolidColorBrush hint_brush", e))?;

        Ok(Self {
            device,
            surface,
            text,
            font_family: font.family.clone(),
            font_size: font.size,
            dpi_scale: dpi_scale.max(0.1),
            palette,
            default_fg,
            default_bg,
            render_target,
            rgb_brushes: HashMap::new(),
            bg_clear,
            selection_bg,
            hint_brush,
            zoom_factor: clamp_zoom(zoom_factor),
        })
    }

    pub fn cell_size(&self) -> (f32, f32) {
        self.text.cell_size()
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
    ///
    /// The rendering params are reapplied on top because
    /// `SetTextRenderingParams` targets the ID2D1 render target, not the
    /// text format — recreating the text format alone would silently
    /// drop back to whatever the OS default happens to be.
    pub fn rebuild_text_engine_for_dpi(&mut self, scale: f32) -> Result<(), RenderError> {
        let clamped = scale.max(0.1);
        if (clamped - self.dpi_scale).abs() < f32::EPSILON {
            return Ok(());
        }
        let effective_size = (self.font_size * clamped).max(1.0);
        let new_text = TextEngine::new(&self.device, &self.font_family, effective_size)?;
        self.text = new_text;
        self.dpi_scale = clamped;
        apply_text_rendering_params(self.device.d2d_context(), self.device.dwrite_factory())?;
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
    /// cursor_row))` when an IME composition is active. The overlay's own
    /// `cursor_col`/`cursor_row` anchor is independent of the blink-gated
    /// `cursor` parameter so the preedit stays visible during the cursor's
    /// blink-off phase — see `App::render`. It is painted in the same
    /// begin/end/present pass as the grid (see `paint_composition_overlay`
    /// for why a separate pass would corrupt the flip-sequential
    /// swapchain).
    pub fn draw(
        &mut self,
        rows: &[&Row],
        cols: u16,
        lines: u16,
        cursor: Option<(u16, u16, CursorStyle)>,
        selection_spans: &[(u16, u16, u16)],
        composition: Option<(&str, &[u8], usize, u16, u16)>,
    ) -> Result<(), RenderError> {
        // Populate the RGB brush cache in one pre-pass so the render loop can
        // borrow &self immutably while still finding every colour it needs.
        self.ensure_rgb_brushes_for(rows, cols)?;

        let (cw, ch) = self.text.cell_size();
        self.surface.begin_draw(&self.device);
        unsafe {
            let ctx = self.device.d2d_context();

            // Apply the zoom transform for the whole frame. The Clear call
            // below still fills the full backbuffer (transform does not
            // affect Clear) so no letterbox handling is needed here — the
            // shrink case exposes the theme bg colour, the grow case simply
            // draws content past the backbuffer edge and is clipped by the
            // OS-provided render target automatically.
            ctx.SetTransform(&scale_matrix(self.zoom_factor, self.zoom_factor));

            ctx.Clear(Some(&self.bg_clear));

            // Background pass.
            for r in 0..lines {
                let row = rows[r as usize];
                for c in 0..cols {
                    let cell = &row.cells[c as usize];
                    let brush = self.brush_for_bg(&cell.bg);
                    let rect = D2D_RECT_F {
                        left: c as f32 * cw,
                        top: r as f32 * ch,
                        right: (c as f32 + 1.0) * cw,
                        bottom: (r as f32 + 1.0) * ch,
                    };
                    ctx.FillRectangle(&rect, brush);
                }
            }
            // Selection highlight pass. Runs between bg and fg so text
            // stays legible on top of the fill, and only covers the
            // spans the caller marked visible.
            for &(row, from, to) in selection_spans {
                if row >= lines {
                    continue;
                }
                let start = from.min(cols.saturating_sub(1));
                let end = to.min(cols.saturating_sub(1));
                if start > end {
                    continue;
                }
                let rect = D2D_RECT_F {
                    left: start as f32 * cw,
                    top: row as f32 * ch,
                    right: (end as f32 + 1.0) * cw,
                    bottom: (row as f32 + 1.0) * ch,
                };
                ctx.FillRectangle(&rect, &self.selection_bg);
            }
            // Foreground pass.
            for r in 0..lines {
                let row = rows[r as usize];
                for c in 0..cols {
                    let cell = &row.cells[c as usize];
                    if cell.ch == ' ' && cell.text.is_none() {
                        // Blank cell (either a genuine space or a continuation cell).
                        continue;
                    }
                    let brush = self.brush_for_fg(&cell.fg);
                    if let Some(text) = cell.text.as_deref() {
                        let span = cluster_cell_width(text);
                        self.text.draw_cluster(
                            ctx,
                            text,
                            c as f32 * cw,
                            r as f32 * ch,
                            brush,
                            span,
                        );
                    } else {
                        let span = char_cell_width(cell.ch);
                        self.text.draw_char(
                            ctx,
                            cell.ch,
                            c as f32 * cw,
                            r as f32 * ch,
                            brush,
                            span,
                        );
                    }
                }
            }
            // Cursor pass. Rendered last so it always sits on top of the
            // character it points at.
            if let Some((cursor_col, cursor_row, style)) = cursor
                && cursor_col < cols
                && cursor_row < lines
            {
                let row = rows[cursor_row as usize];
                self.draw_cursor(ctx, row, cursor_col, cursor_row, style);
            }

            // Composition overlay pass. Draws the IME preedit at the
            // cursor cell with attr-aware styling. Must stay inside this
            // same begin/end/present pass as the grid above — the
            // flip-sequential swapchain (BufferCount 2) would otherwise
            // target the stale N-1 back buffer on a second Present.
            if let Some((text, attrs, cursor_wchar, cursor_col, cursor_row)) = composition {
                let _ = cursor_wchar; // reserved for a caret indicator inside preedit
                self.paint_composition_overlay(ctx, text, attrs, cursor_col, cursor_row, cols);
            }

            // Restore identity so any subsequent draw path that skips
            // SetTransform (there are none today, but future features
            // shouldn't have to remember) starts from a clean state.
            ctx.SetTransform(&scale_matrix(1.0, 1.0));
        }
        self.surface.end_draw(&self.device)?;
        self.surface.present()?;
        Ok(())
    }

    /// Draw the terminal cursor at `(col, row)` on top of `row`. Block
    /// reverses the cell (fill in fg, re-stamp the glyph in bg) so the
    /// character remains readable; Underscore and Bar are thin fg-coloured
    /// strips at the cell's bottom / left edge and leave the underlying
    /// character alone.
    ///
    /// SAFETY: caller holds a valid `ID2D1DeviceContext` active between
    /// `begin_draw` and `end_draw`.
    unsafe fn draw_cursor(
        &self,
        ctx: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
        row: &Row,
        col: u16,
        row_idx: u16,
        style: CursorStyle,
    ) {
        unsafe {
            let (cw, ch) = self.text.cell_size();
            let left = col as f32 * cw;
            let top = row_idx as f32 * ch;
            match style {
                CursorStyle::Block => {
                    let rect = D2D_RECT_F {
                        left,
                        top,
                        right: left + cw,
                        bottom: top + ch,
                    };
                    ctx.FillRectangle(&rect, &self.default_fg);
                    // Re-stamp the underlying glyph in the background colour so
                    // the character stays legible under the reverse-video block.
                    let cell = &row.cells[col as usize];
                    if cell.ch != ' ' || cell.text.is_some() {
                        if let Some(text) = cell.text.as_deref() {
                            let span = cluster_cell_width(text);
                            self.text
                                .draw_cluster(ctx, text, left, top, &self.default_bg, span);
                        } else {
                            let span = char_cell_width(cell.ch);
                            self.text
                                .draw_char(ctx, cell.ch, left, top, &self.default_bg, span);
                        }
                    }
                }
                CursorStyle::Underscore => {
                    // Bottom 2px stripe. Falls back to 1px on absurdly small
                    // fonts so the cursor never disappears entirely.
                    let thickness = (ch * 0.1).clamp(1.0, 3.0);
                    let rect = D2D_RECT_F {
                        left,
                        top: top + ch - thickness,
                        right: left + cw,
                        bottom: top + ch,
                    };
                    ctx.FillRectangle(&rect, &self.default_fg);
                }
                CursorStyle::Bar => {
                    let thickness = (cw * 0.15).clamp(1.0, 3.0);
                    let rect = D2D_RECT_F {
                        left,
                        top,
                        right: left + thickness,
                        bottom: top + ch,
                    };
                    ctx.FillRectangle(&rect, &self.default_fg);
                }
            }
        }
    }

    /// Walk the visible rows and mint any missing RGB brushes so
    /// `brush_for_fg` / `brush_for_bg` can look them up during the render
    /// loop.
    fn ensure_rgb_brushes_for(&mut self, rows: &[&Row], cols: u16) -> Result<(), RenderError> {
        for row in rows {
            for c in 0..cols {
                let cell = &row.cells[c as usize];
                for color in [&cell.fg, &cell.bg] {
                    if let Color::Rgb(cr, cg, cb) = color {
                        let key = (*cr, *cg, *cb);
                        if self.rgb_brushes.contains_key(&key) {
                            continue;
                        }
                        if self.rgb_brushes.len() >= MAX_RGB_CACHE {
                            // Simple flush-and-restart eviction. Real content
                            // reuses a handful of colours per frame, so the
                            // next draw will re-mint only what's on screen.
                            self.rgb_brushes.clear();
                        }
                        let brush = unsafe {
                            self.render_target
                                .CreateSolidColorBrush(&rgb(key.0, key.1, key.2), None)
                        }
                        .map_err(|e| hr("CreateSolidColorBrush rgb", e))?;
                        self.rgb_brushes.insert(key, brush);
                    }
                }
            }
        }
        Ok(())
    }

    fn brush_for_fg(&self, color: &Color) -> &ID2D1SolidColorBrush {
        match color {
            Color::Default => &self.default_fg,
            Color::Indexed(i) => &self.palette[*i as usize],
            Color::Rgb(r, g, b) => self
                .rgb_brushes
                .get(&(*r, *g, *b))
                .unwrap_or(&self.default_fg),
        }
    }

    fn brush_for_bg(&self, color: &Color) -> &ID2D1SolidColorBrush {
        match color {
            Color::Default => &self.default_bg,
            Color::Indexed(i) => &self.palette[*i as usize],
            Color::Rgb(r, g, b) => self
                .rgb_brushes
                .get(&(*r, *g, *b))
                .unwrap_or(&self.default_bg),
        }
    }

    /// Paint the IME composition preedit at (cursor_col, cursor_row) on
    /// top of the already-drawn grid. `text` is the UTF-8 composition
    /// string; `attrs` has one byte per UTF-16 code unit (parallel to
    /// what IMM32 returns from `GCS_COMPATTR`). `cols` is the terminal
    /// grid width in cells — used to clip the overlay so it never
    /// extends past the right edge (wrap policy for long preedits is
    /// deferred; see spec §未確定).
    ///
    /// Called by `draw()` inline, inside the same begin/end/present pass
    /// as the grid, so the overlay lands in the SAME back buffer as the
    /// fresh frame content. A separate begin/end/present pass would
    /// target the other back buffer under `DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL`
    /// (`BufferCount: 2`, see `crates/noriba-render/src/swapchain.rs`),
    /// which still holds stale N-1 frame content — the overlay would
    /// then paint on top of that stale grid, causing visual corruption.
    ///
    /// # Safety
    /// Must be called from inside an `unsafe` block that holds a valid
    /// device context between `begin_draw` and `end_draw`, with the zoom
    /// transform already applied by the caller.
    unsafe fn paint_composition_overlay(
        &self,
        ctx: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
        text: &str,
        attrs: &[u8],
        cursor_col: u16,
        cursor_row: u16,
        cols: u16,
    ) {
        unsafe {
            if text.is_empty() {
                return;
            }
            let (cw, ch) = self.text.cell_size();

            let mut cell_col = cursor_col;
            let mut wchar_index: usize = 0;
            for grapheme in text.chars() {
                if cell_col >= cols {
                    break;
                }
                let span = char_cell_width(grapheme);
                let style = if wchar_index < attrs.len() {
                    overlay_style(attrs[wchar_index])
                } else {
                    OverlayStyle::Unknown
                };
                let rect = D2D_RECT_F {
                    left: cell_col as f32 * cw,
                    top: cursor_row as f32 * ch,
                    right: (cell_col as f32 + span as f32) * cw,
                    bottom: (cursor_row as f32 + 1.0) * ch,
                };
                // Background pass: pick color by style.
                let bg_brush = match style {
                    OverlayStyle::TargetConverted => &self.selection_bg,
                    _ => &self.default_bg,
                };
                ctx.FillRectangle(&rect, bg_brush);
                // Foreground pass.
                let fg_brush = match style {
                    OverlayStyle::Hint => &self.hint_brush,
                    _ => &self.default_fg,
                };
                self.text.draw_char(
                    ctx,
                    grapheme,
                    cell_col as f32 * cw,
                    cursor_row as f32 * ch,
                    fg_brush,
                    span,
                );
                // Underline for Input / Unknown (matches the OS's default
                // composition-window look). Skip for TargetConverted (bg
                // already carries the emphasis) and Hint (dimmed = de-emph).
                if matches!(style, OverlayStyle::Input | OverlayStyle::Unknown) {
                    let thickness = (ch * 0.08).clamp(1.0, 2.0);
                    let underline = D2D_RECT_F {
                        left: rect.left,
                        top: rect.bottom - thickness,
                        right: rect.right,
                        bottom: rect.bottom,
                    };
                    ctx.FillRectangle(&underline, &self.default_fg);
                }
                cell_col = cell_col.saturating_add(span);
                // Advance wchar index by the number of UTF-16 code units
                // this scalar takes: 1 for BMP, 2 for surrogate pair.
                wchar_index += grapheme.len_utf16();
            }
        }
    }
}

/// Composition attribute style resolved from the raw `GCS_COMPATTR` byte.
/// Duplicated as a small enum inside noriba-render (rather than importing
/// from noriba-gui) so the render crate stays free of a GUI-layer
/// dependency. The mapping mirrors `noriba_gui::composition::attr_style`
/// — keep them in sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OverlayStyle {
    Input,           // attr 0 → underline
    TargetConverted, // attr 1 → highlight background
    Hint,            // attr 3 → dimmed foreground
    Unknown,         // fall back to Input
}

fn overlay_style(attr: u8) -> OverlayStyle {
    match attr {
        0 => OverlayStyle::Input,
        1 => OverlayStyle::TargetConverted,
        3 => OverlayStyle::Hint,
        _ => OverlayStyle::Unknown,
    }
}

#[cfg(test)]
mod overlay_style_tests {
    use super::*;
    #[test]
    fn attr_zero_maps_to_input() {
        assert_eq!(overlay_style(0), OverlayStyle::Input);
    }
    #[test]
    fn attr_one_maps_to_target_converted() {
        assert_eq!(overlay_style(1), OverlayStyle::TargetConverted);
    }
    #[test]
    fn attr_three_maps_to_hint() {
        assert_eq!(overlay_style(3), OverlayStyle::Hint);
    }
    #[test]
    fn other_attrs_map_to_unknown() {
        for attr in [2, 4, 5, 255] {
            assert_eq!(overlay_style(attr), OverlayStyle::Unknown, "attr {}", attr);
        }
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
