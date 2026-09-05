use windows::core::HSTRING;
use windows::Win32::Graphics::Direct2D::Common::D2D_POINT_2F;
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, ID2D1SolidColorBrush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteTextFormat, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_MEASURING_MODE_NATURAL,
};

use crate::device::GraphicsDevice;
use crate::RenderError;

pub struct TextEngine {
    format: IDWriteTextFormat,
    cell_width: f32,
    cell_height: f32,
}

fn hr<E: std::fmt::Display>(msg: &str, e: E) -> RenderError {
    RenderError::Hr(format!("{msg}: {e}"))
}

impl TextEngine {
    pub fn new(device: &GraphicsDevice, family: &str, size: f32) -> Result<Self, RenderError> {
        unsafe {
            let factory: &IDWriteFactory = device.dwrite_factory();
            let format = factory
                .CreateTextFormat(
                    &HSTRING::from(family),
                    None,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    &HSTRING::from("en-us"),
                )
                .map_err(|e| hr("CreateTextFormat", e))?;

            // Measure "M" as a proxy for cell width. For monospace this is stable.
            let layout = factory
                .CreateTextLayout(HSTRING::from("M").as_wide(), &format, 1000.0, 1000.0)
                .map_err(|e| hr("CreateTextLayout", e))?;
            let mut metrics = Default::default();
            layout
                .GetMetrics(&mut metrics)
                .map_err(|e| hr("GetMetrics", e))?;
            let cell_width = metrics.widthIncludingTrailingWhitespace.max(1.0);
            let cell_height = metrics.height.max(1.0);
            Ok(Self {
                format,
                cell_width,
                cell_height,
            })
        }
    }

    pub fn cell_size(&self) -> (f32, f32) {
        (self.cell_width, self.cell_height)
    }

    /// Draw one character. `cell_span` is the number of grid cells this glyph
    /// occupies (1 for regular, 2 for East-Asian Wide / Fullwidth) so the
    /// DirectWrite layout rect matches the glyph's actual advance and the
    /// character is neither clipped nor bled into the next cell.
    pub fn draw_char(
        &self,
        context: &ID2D1DeviceContext,
        ch: char,
        x: f32,
        y: f32,
        brush: &ID2D1SolidColorBrush,
        cell_span: u16,
    ) {
        let s = HSTRING::from(ch.to_string());
        let wide = s.as_wide();
        let span = cell_span.max(1) as f32;
        unsafe {
            context.DrawText(
                wide,
                &self.format,
                &windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + self.cell_width * span,
                    bottom: y + self.cell_height,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
        let _ = D2D_POINT_2F::default();
    }
}
