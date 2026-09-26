//! Paints a terminal grid into a device context it does not own.
//!
//! This is the old `Renderer` with frame ownership removed. It holds
//! only what is needed to put cells on a surface — a text engine and a
//! set of brushes — and takes the context to draw into as an argument.
//! That is what lets a caller nest a grid inside its own frame, which
//! the preview cards need and which the old shape made impossible.
//!
//! What it deliberately does NOT hold:
//! - `dpi_scale` as a geometry input: it describes how the grid is
//!   shown, not what the grid is. The caller decides it via the
//!   context's DPI. (The DPI scale is still handed in, but only as the
//!   basis for snapping glyph origins onto physical pixels — it scales
//!   nothing.)
//! - the `Clear` call: painting the whole surface is the frame's job.
//!   `background()` exposes the colour so the caller can do it.

use noriba_config::{FontConfig, RgbColor, ThemeConfig};
use noriba_terminal::{Color, CursorStyle, Row, char_cell_width, cluster_cell_width};
use std::collections::HashMap;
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
use crate::dwrite_text::TextEngine;

/// Cap on the number of unique 24-bit RGB brushes we keep cached at once.
/// Real terminal frames rarely use more than a few dozen distinct RGB
/// triples, so this is generous; if a wildly colourful frame ever blows
/// past it we simply flush the cache and start over rather than growing
/// unbounded.
const MAX_RGB_CACHE: usize = 1024;

fn hr<E: std::fmt::Display>(msg: &str, e: E) -> RenderError {
    RenderError::Hr(format!("{msg}: {e}"))
}

/// Pin the D2D context's text pipeline to ClearType + subpixel RGB +
/// `NATURAL_SYMMETRIC` rendering, keeping the per-user gamma / contrast /
/// cleartype-level values the system already carries. Called at painter
/// construction; a DPI change no longer rebuilds anything here, so it
/// does not need reapplying then.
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

/// Owns the text engine and brushes needed to paint a terminal grid, and
/// puts cells into whatever `ID2D1DeviceContext` a caller hands it.
pub struct GridPainter {
    text: TextEngine,
    /// Pre-allocated 256-colour palette (indices 0-255 fully populated).
    palette: Vec<ID2D1SolidColorBrush>,
    default_fg: ID2D1SolidColorBrush,
    default_bg: ID2D1SolidColorBrush,
    /// Cached render target used to mint additional RGB brushes on demand.
    render_target: ID2D1RenderTarget,
    /// LRU-style cache of 24-bit RGB brushes minted on the fly.
    rgb_brushes: HashMap<(u8, u8, u8), ID2D1SolidColorBrush>,
    /// Colour the caller should `Clear` with before calling `paint`.
    /// Kept in sync with `theme.default_bg` so a theme change is visible
    /// even on cells the shell hasn't touched.
    bg_clear: D2D1_COLOR_F,
    /// Fill applied to selected cells, painted after the background pass
    /// (so it can honour per-cell bg colours the shell set explicitly)
    /// and before the foreground pass (so glyphs stay legible on top).
    selection_bg: ID2D1SolidColorBrush,
    /// Dimmed foreground brush for the composition overlay `Hint` style
    /// (attr 3, ATOK inline hints like `《私》`). Half-opacity `default_fg`.
    hint_brush: ID2D1SolidColorBrush,
}

impl GridPainter {
    /// `dpi_scale` no longer scales the font — the font size is a DIP
    /// quantity and the context's DPI does the physical scaling. It is
    /// still needed so glyph rects can be snapped to physical pixel
    /// boundaries (see `snap_to_pixel`).
    pub fn new(
        device: &GraphicsDevice,
        font: &FontConfig,
        theme: &ThemeConfig,
        dpi_scale: f32,
    ) -> Result<Self, RenderError> {
        let text = TextEngine::new(device, &font.family, font.size.max(1.0), dpi_scale)?;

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
            text,
            palette,
            default_fg,
            default_bg,
            render_target,
            rgb_brushes: HashMap::new(),
            bg_clear,
            selection_bg,
            hint_brush,
        })
    }

    /// Cell metrics in DIPs. Independent of DPI — the caller composes
    /// it when converting to physical pixels (`noriba_gui::App::present_scale`
    /// is the one place that does).
    pub fn cell_size(&self) -> (f32, f32) {
        self.text.cell_size()
    }

    /// The colour the caller should `Clear` the frame with before
    /// calling `paint`.
    pub fn background(&self) -> D2D1_COLOR_F {
        self.bg_clear
    }

    /// Adopt a new DPI scale. Unlike before P2.5 this does NOT rebuild
    /// the text engine: the font size is in DIPs and does not move with
    /// DPI. Only the pixel-snapping basis changes.
    pub fn set_dpi(&mut self, dpi_scale: f32) {
        self.text.set_dpi(dpi_scale);
    }

    /// Update font and theme settings without touching D2D device context or swapchain.
    pub fn update_appearance(
        &mut self,
        device: &GraphicsDevice,
        font: &FontConfig,
        theme: &ThemeConfig,
    ) -> Result<(), RenderError> {
        self.text = TextEngine::new(
            device,
            &font.family,
            font.size.max(1.0),
            self.text.dpi_scale(),
        )?;
        self.rebuild_theme_brushes(device, theme)?;
        Ok(())
    }

    fn rebuild_theme_brushes(
        &mut self,
        _device: &GraphicsDevice,
        theme: &ThemeConfig,
    ) -> Result<(), RenderError> {
        self.palette.clear();
        for (r, g, b) in build_256_palette(&theme.palette) {
            let brush = unsafe {
                self.render_target
                    .CreateSolidColorBrush(&rgb(r, g, b), None)
            }
            .map_err(|e| hr("CreateSolidColorBrush palette", e))?;
            self.palette.push(brush);
        }
        self.default_fg = unsafe {
            self.render_target.CreateSolidColorBrush(
                &rgb(theme.default_fg.0, theme.default_fg.1, theme.default_fg.2),
                None,
            )
        }
        .map_err(|e| hr("CreateSolidColorBrush default_fg", e))?;
        self.default_bg = unsafe {
            self.render_target.CreateSolidColorBrush(
                &rgb(theme.default_bg.0, theme.default_bg.1, theme.default_bg.2),
                None,
            )
        }
        .map_err(|e| hr("CreateSolidColorBrush default_bg", e))?;
        self.bg_clear = rgb(theme.default_bg.0, theme.default_bg.1, theme.default_bg.2);
        self.selection_bg = unsafe {
            self.render_target.CreateSolidColorBrush(
                &rgb(
                    theme.selection_bg.0,
                    theme.selection_bg.1,
                    theme.selection_bg.2,
                ),
                None,
            )
        }
        .map_err(|e| hr("CreateSolidColorBrush selection_bg", e))?;
        self.hint_brush = unsafe {
            self.render_target.CreateSolidColorBrush(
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
        self.rgb_brushes.clear();
        Ok(())
    }

    /// Paint `rows` into `ctx`, with cell (0, 0) at `origin` (DIPs).
    ///
    /// `ctx` must belong to the same `GraphicsDevice` that was passed to
    /// `new`. Every brush this painter uses was created against that
    /// device's cached `render_target`, and Direct2D brushes are
    /// device-bound — a context from a different device fails at the
    /// `FillRectangle`/`DrawText` call, not at compile time.
    ///
    /// The caller owns the frame: it must have called `BeginDraw` (via
    /// `RenderSurface::begin_frame`) and is responsible for `Clear`ing
    /// with `background()` before this runs. `origin` exists because a
    /// nested grid — a preview card — does not start at the surface's
    /// top-left; the main terminal passes `(0.0, 0.0)`.
    ///
    /// `rows.len()` should equal `lines`; the caller (`App::render`) builds
    /// this snapshot from `Session::visible_rows()` so scrollback and the
    /// live grid can share the same draw path.
    ///
    /// `focused` gates the cursor's visual style: `true` paints the
    /// existing filled Block / reverse-glyph look, `false` paints a 1-DIP
    /// hollow rectangle for `CursorStyle::Block` (Underscore and Bar are
    /// unaffected either way — see `draw_cursor`).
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
    /// blink-off phase — see `App::render`. It is painted in the same pass
    /// as the grid (see `paint_composition_overlay` for why a separate
    /// pass would corrupt the flip-sequential swapchain).
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        ctx: &ID2D1DeviceContext,
        origin: (f32, f32),
        rows: &[&Row],
        cols: u16,
        lines: u16,
        cursor: Option<(u16, u16, CursorStyle)>,
        focused: bool,
        selection_spans: &[(u16, u16, u16)],
        composition: Option<(&str, &[u8], usize, u16, u16)>,
    ) -> Result<(), RenderError> {
        // Populate the RGB brush cache in one pre-pass so the render loop can
        // borrow &self immutably while still finding every colour it needs.
        self.ensure_rgb_brushes_for(rows, cols)?;

        let (cw, ch) = self.text.cell_size();
        unsafe {
            // Background pass.
            // 1. Fill entire grid with default background in a single draw call.
            let grid_rect = D2D_RECT_F {
                left: origin.0,
                top: origin.1,
                right: origin.0 + cols as f32 * cw,
                bottom: origin.1 + lines as f32 * ch,
            };
            ctx.FillRectangle(&grid_rect, &self.default_bg);

            // 2. Only paint spans with non-default background colors. Contiguous
            // cells with the same color on the same line are coalesced into a
            // single FillRectangle call.
            for r in 0..lines {
                let row = rows[r as usize];
                for_each_non_default_bg_span(row, cols, |start_c, end_c, bg| {
                    let brush = self.brush_for_bg(bg);
                    let rect = D2D_RECT_F {
                        left: origin.0 + start_c as f32 * cw,
                        top: origin.1 + r as f32 * ch,
                        right: origin.0 + end_c as f32 * cw,
                        bottom: origin.1 + (r as f32 + 1.0) * ch,
                    };
                    ctx.FillRectangle(&rect, brush);
                });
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
                    left: origin.0 + start as f32 * cw,
                    top: origin.1 + row as f32 * ch,
                    right: origin.0 + (end as f32 + 1.0) * cw,
                    bottom: origin.1 + (row as f32 + 1.0) * ch,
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
                            origin.0 + c as f32 * cw,
                            origin.1 + r as f32 * ch,
                            brush,
                            span,
                        );
                    } else {
                        let span = char_cell_width(cell.ch);
                        self.text.draw_char(
                            ctx,
                            cell.ch,
                            origin.0 + c as f32 * cw,
                            origin.1 + r as f32 * ch,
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
                self.draw_cursor(ctx, origin, row, cursor_col, cursor_row, style, focused);
            }

            // Composition overlay pass. Draws the IME preedit at the
            // cursor cell with attr-aware styling. Must stay inside this
            // same begin/end/present pass as the grid above — the
            // flip-sequential swapchain (BufferCount 2) would otherwise
            // target the stale N-1 back buffer on a second Present.
            if let Some((text, attrs, cursor_wchar, cursor_col, cursor_row)) = composition {
                let _ = cursor_wchar; // reserved for a caret indicator inside preedit
                self.paint_composition_overlay(
                    ctx, origin, text, attrs, cursor_col, cursor_row, cols,
                );
            }
        }
        Ok(())
    }

    /// Draw the terminal cursor at `(col, row)` on top of `row`, with
    /// cell (0, 0) at `origin`. Block reverses the cell (fill in fg,
    /// re-stamp the glyph in bg) so the character remains readable;
    /// Underscore and Bar are thin fg-coloured strips at the cell's
    /// bottom / left edge and leave the underlying character alone.
    ///
    /// SAFETY: caller holds a valid `ID2D1DeviceContext` active between
    /// `begin_draw` and `end_draw`.
    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_cursor(
        &self,
        ctx: &ID2D1DeviceContext,
        origin: (f32, f32),
        row: &Row,
        col: u16,
        row_idx: u16,
        style: CursorStyle,
        focused: bool,
    ) {
        unsafe {
            let (cw, ch) = self.text.cell_size();
            let (start_col, span) = row.cursor_span_at(col);
            let left = origin.0 + start_col as f32 * cw;
            let width = span as f32 * cw;
            let top = origin.1 + row_idx as f32 * ch;

            match style {
                CursorStyle::Block => {
                    let rect = D2D_RECT_F {
                        left,
                        top,
                        right: left + width,
                        bottom: top + ch,
                    };
                    if focused {
                        ctx.FillRectangle(&rect, &self.default_fg);

                        // Re-stamp the underlying glyph in the background colour so
                        // the character stays legible under the reverse-video block.
                        let cell = &row.cells[start_col as usize];
                        if cell.ch != ' ' || cell.text.is_some() {
                            if let Some(text) = cell.text.as_deref() {
                                self.text.draw_cluster(
                                    ctx,
                                    text,
                                    left,
                                    top,
                                    &self.default_bg,
                                    span,
                                );
                            } else {
                                self.text.draw_char(
                                    ctx,
                                    cell.ch,
                                    left,
                                    top,
                                    &self.default_bg,
                                    span,
                                );
                            }
                        }
                    } else {
                        // v0.4.7: unfocused window shows a hollow rectangle
                        // border instead of a filled block (Windows Terminal /
                        // iTerm2 convention). No glyph re-stamp: the glyph was
                        // already drawn in fg colour by the text pass, and it
                        // stays legible as-is inside the hollow border.
                        let stroke_width_px = 1.0 * self.text.dpi_scale();
                        let inset = hollow_cursor_inset_rect(rect, stroke_width_px);
                        ctx.DrawRectangle(&inset, &self.default_fg, stroke_width_px, None);
                    }
                }
                CursorStyle::Underscore => {
                    let thickness = (ch * 0.1).clamp(1.0, 3.0);
                    let rect = D2D_RECT_F {
                        left,
                        top: top + ch - thickness,
                        right: left + width,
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
    /// top of the already-drawn grid, with cell (0, 0) at `origin`.
    /// `text` is the UTF-8 composition string; `attrs` has one byte per
    /// UTF-16 code unit (parallel to what IMM32 returns from
    /// `GCS_COMPATTR`). `cols` is the terminal grid width in cells — used
    /// to clip the overlay so it never extends past the right edge (wrap
    /// policy for long preedits is deferred; see the spec's "undecided"
    /// section).
    ///
    /// Called by `paint()` inline, inside the same begin/end/present pass
    /// as the grid, so the overlay lands in the SAME back buffer as the
    /// fresh frame content. A separate begin/end/present pass would
    /// target the other back buffer under `DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL`
    /// (`BufferCount: 2`, see `crates/noriba-render/src/swapchain.rs`),
    /// which still holds stale N-1 frame content — the overlay would
    /// then paint on top of that stale grid, causing visual corruption.
    ///
    /// # Safety
    /// Must be called from inside an `unsafe` block that holds a valid
    /// device context between `begin_draw` and `end_draw`, with any
    /// caller-specific transform already applied.
    #[allow(clippy::too_many_arguments)]
    unsafe fn paint_composition_overlay(
        &self,
        ctx: &ID2D1DeviceContext,
        origin: (f32, f32),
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
                    left: origin.0 + cell_col as f32 * cw,
                    top: origin.1 + cursor_row as f32 * ch,
                    right: origin.0 + (cell_col as f32 + span as f32) * cw,
                    bottom: origin.1 + (cursor_row as f32 + 1.0) * ch,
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
                    origin.0 + cell_col as f32 * cw,
                    origin.1 + cursor_row as f32 * ch,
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

/// v0.4.7: geometry helper for the non-focused hollow cursor rectangle.
/// Returns the inner rect whose stroke of `stroke_width_px` centred on it
/// paints a border that fully lies inside `outer`. Clamped so an
/// exaggerated stroke width on a tiny cell never produces an inverted
/// (right < left) rect — the stroke visually collapses to the cell
/// centre-line but the rect stays coherent.
pub fn hollow_cursor_inset_rect(outer: D2D_RECT_F, stroke_width_px: f32) -> D2D_RECT_F {
    let half = stroke_width_px * 0.5;
    let mid_x = (outer.left + outer.right) * 0.5;
    let mid_y = (outer.top + outer.bottom) * 0.5;
    D2D_RECT_F {
        left: (outer.left + half).min(mid_x),
        top: (outer.top + half).min(mid_y),
        right: (outer.right - half).max(mid_x),
        bottom: (outer.bottom - half).max(mid_y),
    }
}

/// Scan `row` up to `cols` and invoke `f(start_col, end_col_exclusive, color)`
/// for each contiguous span of non-default background color. Cells with
/// `Color::Default` are skipped because the caller already clears the entire
/// grid background in one shot.
pub(crate) fn for_each_non_default_bg_span(
    row: &Row,
    cols: u16,
    mut f: impl FnMut(u16, u16, &Color),
) {
    let mut c = 0;
    let limit = (cols as usize).min(row.cells.len());
    while c < limit {
        let cell = &row.cells[c];
        if cell.bg == Color::Default {
            c += 1;
            continue;
        }
        let span_bg = &cell.bg;
        let start_c = c as u16;
        c += 1;
        while c < limit && &row.cells[c].bg == span_bg {
            c += 1;
        }
        f(start_c, c as u16, span_bg);
    }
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
mod v0_4_7_hollow_tests {
    use super::*;

    #[test]
    fn hollow_stroke_inset_at_100_dpi() {
        // 1-DIP stroke width means the inset rect is offset by 0.5 DIP.
        let outer = D2D_RECT_F {
            left: 10.0,
            top: 20.0,
            right: 30.0,
            bottom: 40.0,
        };
        let inset = hollow_cursor_inset_rect(outer, 1.0);
        assert!((inset.left - 10.5).abs() < 1e-4);
        assert!((inset.top - 20.5).abs() < 1e-4);
        assert!((inset.right - 29.5).abs() < 1e-4);
        assert!((inset.bottom - 39.5).abs() < 1e-4);
    }

    #[test]
    fn hollow_stroke_inset_at_150_dpi() {
        // 1.5-px physical stroke → 0.75 DIP inset each side.
        let outer = D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: 20.0,
            bottom: 20.0,
        };
        let inset = hollow_cursor_inset_rect(outer, 1.5);
        assert!((inset.left - 0.75).abs() < 1e-4);
        assert!((inset.right - 19.25).abs() < 1e-4);
    }

    #[test]
    fn hollow_stroke_inset_never_produces_inverted_rect() {
        // A 2×2 cell at 200% DPI with 1-DIP stroke would need inset > half-side.
        // Guard against negative-extent output.
        let outer = D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: 2.0,
            bottom: 2.0,
        };
        let inset = hollow_cursor_inset_rect(outer, 4.0);
        assert!(inset.right >= inset.left);
        assert!(inset.bottom >= inset.top);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bg_spans_skips_default_bg_and_merges_contiguous_colors() {
        use noriba_terminal::{Color, Row};
        let mut row = Row::blank(8);
        // cells: [Default, Default, Red, Red, Red, Blue, Default, Blue]
        row.cells[2].bg = Color::Indexed(1);
        row.cells[3].bg = Color::Indexed(1);
        row.cells[4].bg = Color::Indexed(1);
        row.cells[5].bg = Color::Indexed(4);
        row.cells[7].bg = Color::Indexed(4);

        let mut spans = Vec::new();
        for_each_non_default_bg_span(&row, 8, |start, end, color| {
            spans.push((start, end, *color));
        });

        assert_eq!(
            spans,
            vec![
                (2, 5, Color::Indexed(1)),
                (5, 6, Color::Indexed(4)),
                (7, 8, Color::Indexed(4)),
            ]
        );
    }

    #[test]
    fn bg_spans_empty_when_all_default() {
        use noriba_terminal::Row;
        let row = Row::blank(10);
        let mut count = 0;
        for_each_non_default_bg_span(&row, 10, |_, _, _| count += 1);
        assert_eq!(count, 0);
    }
}
