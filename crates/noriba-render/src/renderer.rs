use noriba_terminal::{Color, Grid};
use unicode_width::UnicodeWidthChar;
use windows::core::Interface;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{ID2D1RenderTarget, ID2D1SolidColorBrush};

use crate::device::GraphicsDevice;
use crate::swapchain::RenderSurface;
use crate::text::TextEngine;
use crate::RenderError;

pub struct Renderer {
    device: GraphicsDevice,
    surface: RenderSurface,
    text: TextEngine,
    palette: Vec<ID2D1SolidColorBrush>,
    default_fg: ID2D1SolidColorBrush,
    default_bg: ID2D1SolidColorBrush,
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

        // ID2D1DeviceContext inherits from ID2D1RenderTarget; cast to invoke
        // the parent's CreateSolidColorBrush.
        let rt: ID2D1RenderTarget = device
            .d2d_context()
            .cast()
            .map_err(|e| hr("cast ID2D1RenderTarget", e))?;

        let mut palette = Vec::with_capacity(16);
        for (r, g, b) in ansi_16_palette() {
            let brush = unsafe { rt.CreateSolidColorBrush(&rgb(r, g, b), None) }
                .map_err(|e| hr("CreateSolidColorBrush palette", e))?;
            palette.push(brush);
        }
        let default_fg = unsafe { rt.CreateSolidColorBrush(&rgb(220, 220, 220), None) }
            .map_err(|e| hr("CreateSolidColorBrush default_fg", e))?;
        let default_bg = unsafe { rt.CreateSolidColorBrush(&rgb(24, 24, 24), None) }
            .map_err(|e| hr("CreateSolidColorBrush default_bg", e))?;

        Ok(Self {
            device,
            surface,
            text,
            palette,
            default_fg,
            default_bg,
        })
    }

    pub fn cell_size(&self) -> (f32, f32) {
        self.text.cell_size()
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        self.surface.resize(&self.device, width, height)
    }

    pub fn draw_grid(&mut self, grid: &Grid) -> Result<(), RenderError> {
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
        }
        self.surface.end_draw(&self.device)?;
        self.surface.present()?;
        Ok(())
    }

    fn brush_for_fg(&self, color: &Color) -> &ID2D1SolidColorBrush {
        match color {
            Color::Default => &self.default_fg,
            Color::Indexed(i) => &self.palette[(*i as usize) & 0x0f],
            Color::Rgb(_, _, _) => &self.default_fg, // v0.0.2 will support truecolor
        }
    }

    fn brush_for_bg(&self, color: &Color) -> &ID2D1SolidColorBrush {
        match color {
            Color::Default => &self.default_bg,
            Color::Indexed(i) => &self.palette[(*i as usize) & 0x0f],
            Color::Rgb(_, _, _) => &self.default_bg,
        }
    }
}
