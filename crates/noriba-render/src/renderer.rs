use noriba_terminal::{Color, CursorStyle, Grid};
use std::collections::HashMap;
use unicode_width::UnicodeWidthChar;
use windows::core::Interface;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{ID2D1RenderTarget, ID2D1SolidColorBrush};

use crate::device::GraphicsDevice;
use crate::swapchain::RenderSurface;
use crate::text::TextEngine;
use crate::RenderError;

/// Cap on the number of unique 24-bit RGB brushes we keep cached at once.
/// Real terminal frames rarely use more than a few dozen distinct RGB
/// triples, so this is generous; if a wildly colourful frame ever blows
/// past it we simply flush the cache and start over rather than growing
/// unbounded.
const MAX_RGB_CACHE: usize = 1024;

pub struct Renderer {
    device: GraphicsDevice,
    surface: RenderSurface,
    text: TextEngine,
    /// Pre-allocated 256-colour palette (indices 0-255 fully populated).
    palette: Vec<ID2D1SolidColorBrush>,
    default_fg: ID2D1SolidColorBrush,
    default_bg: ID2D1SolidColorBrush,
    /// Cached render target used to mint additional RGB brushes on demand.
    render_target: ID2D1RenderTarget,
    /// LRU-style cache of 24-bit RGB brushes minted on the fly.
    rgb_brushes: HashMap<(u8, u8, u8), ID2D1SolidColorBrush>,
}

fn hr<E: std::fmt::Display>(msg: &str, e: E) -> RenderError {
    RenderError::Hr(format!("{msg}: {e}"))
}

fn rgb(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

/// The classic xterm 8+8 palette (indices 0-15). Kept as an anchor for the
/// 256-colour build-out below.
fn ansi_16_palette() -> [(u8, u8, u8); 16] {
    [
        (0, 0, 0),       // 0 black
        (170, 0, 0),     // 1 red
        (0, 170, 0),     // 2 green
        (170, 85, 0),    // 3 yellow (VGA brownish)
        (0, 0, 170),     // 4 blue
        (170, 0, 170),   // 5 magenta
        (0, 170, 170),   // 6 cyan
        (170, 170, 170), // 7 white
        (85, 85, 85),    // 8 bright black
        (255, 85, 85),   // 9 bright red
        (85, 255, 85),   // 10 bright green
        (255, 255, 85),  // 11 bright yellow
        (85, 85, 255),   // 12 bright blue
        (255, 85, 255),  // 13 bright magenta
        (85, 255, 255),  // 14 bright cyan
        (255, 255, 255), // 15 bright white
    ]
}

/// Full 256-colour xterm palette:
///
/// - 0..=15   : the ANSI 8+8 above
/// - 16..=231 : a 6x6x6 RGB cube using the standard xterm ramp
///              (0, 95, 135, 175, 215, 255)
/// - 232..=255: 24 grey levels from 8/8/8 up to 238/238/238 in steps of 10
fn ansi_256_palette() -> Vec<(u8, u8, u8)> {
    let mut out = Vec::with_capacity(256);
    for c in ansi_16_palette() {
        out.push(c);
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
        font: &str,
        size: f32,
    ) -> Result<Self, RenderError> {
        let device = GraphicsDevice::new()?;
        let surface = RenderSurface::new(&device, hwnd, width, height)?;
        let text = TextEngine::new(&device, font, size)?;

        // ID2D1DeviceContext inherits from ID2D1RenderTarget; cast once and
        // stash the render target so on-demand brush creation can reuse it.
        let render_target: ID2D1RenderTarget = device
            .d2d_context()
            .cast()
            .map_err(|e| hr("cast ID2D1RenderTarget", e))?;

        let mut palette = Vec::with_capacity(256);
        for (r, g, b) in ansi_256_palette() {
            let brush = unsafe { render_target.CreateSolidColorBrush(&rgb(r, g, b), None) }
                .map_err(|e| hr("CreateSolidColorBrush palette", e))?;
            palette.push(brush);
        }
        let default_fg = unsafe { render_target.CreateSolidColorBrush(&rgb(220, 220, 220), None) }
            .map_err(|e| hr("CreateSolidColorBrush default_fg", e))?;
        let default_bg = unsafe { render_target.CreateSolidColorBrush(&rgb(24, 24, 24), None) }
            .map_err(|e| hr("CreateSolidColorBrush default_bg", e))?;

        Ok(Self {
            device,
            surface,
            text,
            palette,
            default_fg,
            default_bg,
            render_target,
            rgb_brushes: HashMap::new(),
        })
    }

    pub fn cell_size(&self) -> (f32, f32) {
        self.text.cell_size()
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        self.surface.resize(&self.device, width, height)
    }

    /// Draw the grid, optionally drawing the terminal cursor over the cell
    /// pointed at by `grid.cursor()`. Pass `None` for `cursor` to skip cursor
    /// rendering entirely — callers use that for the "off" phase of a
    /// blinking cursor.
    pub fn draw_grid(
        &mut self,
        grid: &Grid,
        cursor: Option<CursorStyle>,
    ) -> Result<(), RenderError> {
        // Populate the RGB brush cache in one pre-pass so the render loop can
        // borrow &self immutably while still finding every colour it needs.
        self.ensure_rgb_brushes_for(grid)?;

        let (cw, ch) = self.text.cell_size();
        let (cols, lines) = grid.dims();
        self.surface.begin_draw(&self.device);
        unsafe {
            let ctx = self.device.d2d_context();
            ctx.Clear(Some(&rgb(24, 24, 24)));

            // Background pass.
            for r in 0..lines {
                for c in 0..cols {
                    let cell = grid.cell(c, r);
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
            // Foreground pass.
            for r in 0..lines {
                for c in 0..cols {
                    let cell = grid.cell(c, r);
                    if cell.ch == ' ' {
                        continue;
                    }
                    let brush = self.brush_for_fg(&cell.fg);
                    let span = UnicodeWidthChar::width(cell.ch).unwrap_or(1).max(1) as u16;
                    self.text
                        .draw_char(ctx, cell.ch, c as f32 * cw, r as f32 * ch, brush, span);
                }
            }
            // Cursor pass. Rendered last so it always sits on top of the
            // character it points at.
            if let Some(style) = cursor {
                self.draw_cursor(ctx, grid, style, cw, ch);
            }
        }
        self.surface.end_draw(&self.device)?;
        self.surface.present()?;
        Ok(())
    }

    /// Draw the terminal cursor at `grid.cursor()`. Block reverses the cell
    /// (fill in fg, re-stamp the glyph in bg) so the character remains
    /// readable; Underscore and Bar are thin fg-coloured strips at the cell's
    /// bottom / left edge and leave the underlying character alone.
    ///
    /// SAFETY: caller holds a valid `ID2D1DeviceContext` active between
    /// `begin_draw` and `end_draw`.
    unsafe fn draw_cursor(
        &self,
        ctx: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
        grid: &Grid,
        style: CursorStyle,
        cw: f32,
        ch: f32,
    ) {
        let cur = grid.cursor();
        let (cols, lines) = grid.dims();
        // Guard against a stale cursor after a resize: clamp before drawing so
        // we never issue a D2D call with an off-surface rectangle.
        if cur.col >= cols || cur.row >= lines {
            return;
        }
        let left = cur.col as f32 * cw;
        let top = cur.row as f32 * ch;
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
                let cell = grid.cell(cur.col, cur.row);
                if cell.ch != ' ' {
                    let span = UnicodeWidthChar::width(cell.ch).unwrap_or(1).max(1) as u16;
                    self.text
                        .draw_char(ctx, cell.ch, left, top, &self.default_bg, span);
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

    /// Walk the grid and mint any missing RGB brushes so `brush_for_fg` /
    /// `brush_for_bg` can look them up during the render loop.
    fn ensure_rgb_brushes_for(&mut self, grid: &Grid) -> Result<(), RenderError> {
        let (cols, lines) = grid.dims();
        for r in 0..lines {
            for c in 0..cols {
                let cell = grid.cell(c, r);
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
}
