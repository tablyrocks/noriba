use windows::core::HSTRING;
use windows::Win32::Graphics::Direct2D::Common::D2D_POINT_2F;
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, ID2D1SolidColorBrush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteTextFormat, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_LINE_METRICS, DWRITE_LINE_SPACING_METHOD_UNIFORM,
    DWRITE_MEASURING_MODE_NATURAL,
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

/// Snap a floating-point coordinate to the nearest device pixel by
/// flooring. DirectWrite uses subpixel positioning by default which,
/// when combined with our cell metrics coming out of `GetMetrics`
/// (usually not integer-valued), lets consecutive glyphs land on
/// fractional-pixel origins. That is exactly the "shimmery text"
/// symptom we want to remove — snapping origins keeps stroke
/// placement consistent from cell to cell.
pub(crate) fn snap_to_pixel(v: f32) -> f32 {
    v.floor()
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

            // Pin every glyph — primary text AND emoji / CJK / symbol
            // fallbacks — to the primary font's baseline. Without this,
            // DrawText positions each font run at its own baseline
            // computed from that font's metrics, so a mismatched fallback
            // (e.g. Segoe UI Emoji drawn alongside a composite mono font
            // like Bizin Gothic whose ascent/descent don't align with
            // MS's emoji font) drops emoji noticeably below the
            // surrounding text — a shift that grows with font size and
            // is very visible from ~18pt up. `SetLineSpacing(UNIFORM,
            // height, baseline)` tells DirectWrite "always place the
            // baseline `baseline` pixels below the layout rect's top,
            // regardless of the run's own metrics", which effectively
            // forces fallback glyphs onto the primary font's baseline.
            //
            // The baseline value comes from the primary font's
            // `GetLineMetrics` on the "M" layout above; that already
            // reflects the requested font size, so no separate scaling
            // is needed.
            let mut line_count: u32 = 0;
            let _ = layout.GetLineMetrics(None, &mut line_count);
            if line_count > 0 {
                let mut line_metrics = vec![DWRITE_LINE_METRICS::default(); line_count as usize];
                if layout
                    .GetLineMetrics(Some(&mut line_metrics), &mut line_count)
                    .is_ok()
                {
                    let baseline = line_metrics[0].baseline.max(1.0);
                    let _ = format.SetLineSpacing(
                        DWRITE_LINE_SPACING_METHOD_UNIFORM,
                        cell_height,
                        baseline,
                    );
                }
            }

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
        // Snap the glyph's origin to whole pixels. The layout rect's right
        // and bottom edges stay derived from the (possibly fractional)
        // cell metrics so the text still fills the intended cell span; only
        // the top-left anchor is snapped, which is where blur-inducing
        // subpixel drift shows up in practice.
        let left = snap_to_pixel(x);
        let top = snap_to_pixel(y);
        unsafe {
            context.DrawText(
                wide,
                &self.format,
                &windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
                    left,
                    top,
                    right: left + self.cell_width * span,
                    bottom: top + self.cell_height,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
        let _ = D2D_POINT_2F::default();
    }

    /// Draw a full grapheme cluster into the layout rect defined by
    /// `(x, y)` and `cell_span * cell_width`. Mirrors `draw_char` but
    /// takes a `&str` so multi-scalar clusters (VS16/VS15, ZWJ
    /// sequences, skin-tone modifiers, regional-indicator pairs) reach
    /// DirectWrite's shaper as one run and get shaped as a single glyph
    /// where the font supports it.
    ///
    /// `cell_span` is the number of grid cells this cluster occupies (as
    /// judged by `cluster_cell_width` on the terminal side); DirectWrite
    /// uses that to size the layout rect so the glyph gets the right
    /// amount of horizontal room without spilling into the next cell.
    pub fn draw_cluster(
        &self,
        context: &ID2D1DeviceContext,
        text: &str,
        x: f32,
        y: f32,
        brush: &ID2D1SolidColorBrush,
        cell_span: u16,
    ) {
        let s = HSTRING::from(text);
        let wide = s.as_wide();
        let span = cell_span.max(1) as f32;
        let left = snap_to_pixel(x);
        let top = snap_to_pixel(y);
        unsafe {
            context.DrawText(
                wide,
                &self.format,
                &windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
                    left,
                    top,
                    right: left + self.cell_width * span,
                    bottom: top + self.cell_height,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
        let _ = D2D_POINT_2F::default();
    }
}

#[cfg(test)]
mod tests {
    use super::snap_to_pixel;

    #[test]
    fn snap_leaves_whole_numbers_alone() {
        assert_eq!(snap_to_pixel(0.0), 0.0);
        assert_eq!(snap_to_pixel(12.0), 12.0);
    }

    #[test]
    fn snap_floors_fractional_values() {
        assert_eq!(snap_to_pixel(8.6), 8.0);
        assert_eq!(snap_to_pixel(17.999), 17.0);
    }

    #[test]
    fn snap_handles_negative_values_by_flooring() {
        // Flooring pushes negatives further from zero, but the renderer
        // never asks about negative pixel origins in practice — this test
        // just pins the behaviour so it can't drift silently.
        assert_eq!(snap_to_pixel(-0.5), -1.0);
    }
}
