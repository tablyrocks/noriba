use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, ID2D1DeviceContext, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_LINE_METRICS, DWRITE_LINE_SPACING_METHOD_UNIFORM, DWRITE_MEASURING_MODE_NATURAL,
    IDWriteFactory, IDWriteLocalizedStrings, IDWriteTextFormat,
};
use windows::core::{BOOL, HSTRING, w};

use crate::RenderError;
use crate::device::GraphicsDevice;

pub struct TextEngine {
    format: IDWriteTextFormat,
    cell_width: f32,
    cell_height: f32,
    /// Basis for pixel-snapping glyph origins, relative to 96 DPI
    /// (1.5 = 150%). NOT a font-size multiplier: `size` is a DIP
    /// quantity and the D2D context's DPI does the physical scaling.
    dpi_scale: f32,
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
///
/// `v` is a DIP coordinate. Before P2.5 the D2D context was pinned to
/// 96 DPI, so DIPs and physical pixels were the same thing and a bare
/// `floor()` snapped to the device grid. With DPI in the context a DIP
/// boundary at 150% sits 1.5 physical pixels apart, so flooring in DIP
/// space leaves glyph origins on half-pixels and the text blurs. Snap
/// in physical space and convert back.
pub(crate) fn snap_to_pixel(v: f32, dpi_scale: f32) -> f32 {
    let dpi = dpi_scale.max(0.1);
    (v * dpi).floor() / dpi
}

/// Encode a single `char` into UTF-16 using a stack-allocated buffer without
/// any heap allocation.
pub(crate) fn encode_char_utf16(ch: char, buf: &mut [u16; 2]) -> &[u16] {
    ch.encode_utf16(buf)
}

/// Encode a grapheme cluster string into UTF-16 using `stack_buf` when length <= 32,
/// only spilling to `heap_buf` for abnormally long clusters.
pub(crate) fn encode_cluster_utf16<'a>(
    text: &str,
    stack_buf: &'a mut [u16; 32],
    heap_buf: &'a mut Option<Vec<u16>>,
) -> &'a [u16] {
    let mut len = 0;
    for u in text.encode_utf16() {
        if len < stack_buf.len() && heap_buf.is_none() {
            stack_buf[len] = u;
            len += 1;
        } else {
            let v = heap_buf.get_or_insert_with(|| {
                let mut vec = Vec::with_capacity(text.len());
                vec.extend_from_slice(&stack_buf[..len]);
                vec
            });
            v.push(u);
        }
    }
    if let Some(h) = heap_buf.as_deref() {
        h
    } else {
        &stack_buf[..len]
    }
}

impl TextEngine {
    /// `size` is in DIPs. `dpi_scale` never touches it — it only fixes
    /// the physical pixel grid that glyph origins are snapped onto (see
    /// `snap_to_pixel`).
    pub fn new(
        device: &GraphicsDevice,
        family: &str,
        size: f32,
        dpi_scale: f32,
    ) -> Result<Self, RenderError> {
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
                .CreateTextLayout(&HSTRING::from("M"), &format, 1000.0, 1000.0)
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
                dpi_scale: dpi_scale.max(0.1),
            })
        }
    }

    pub fn cell_size(&self) -> (f32, f32) {
        (self.cell_width, self.cell_height)
    }

    pub fn dpi_scale(&self) -> f32 {
        self.dpi_scale
    }

    /// Adopt a new pixel-snapping basis after a DPI change. The font is
    /// deliberately NOT rebuilt: its size is a DIP quantity and does not
    /// move with DPI, so only the snapping grid changes.
    pub fn set_dpi(&mut self, dpi_scale: f32) {
        self.dpi_scale = dpi_scale.max(0.1);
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
        let mut buf = [0u16; 2];
        let wide = encode_char_utf16(ch, &mut buf);
        let span = cell_span.max(1) as f32;
        // Snap the glyph's origin to whole pixels. The layout rect's right
        // and bottom edges stay derived from the (possibly fractional)
        // cell metrics so the text still fills the intended cell span; only
        // the top-left anchor is snapped, which is where blur-inducing
        // subpixel drift shows up in practice.
        let left = snap_to_pixel(x, self.dpi_scale);
        let top = snap_to_pixel(y, self.dpi_scale);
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
        let mut stack_buf = [0u16; 32];
        let mut heap_buf = None;
        let wide = encode_cluster_utf16(text, &mut stack_buf, &mut heap_buf);
        let span = cell_span.max(1) as f32;
        let left = snap_to_pixel(x, self.dpi_scale);
        let top = snap_to_pixel(y, self.dpi_scale);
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
    }
}

pub fn enumerate_system_font_families(device: &GraphicsDevice) -> Result<Vec<String>, RenderError> {
    unsafe {
        let factory: &IDWriteFactory = device.dwrite_factory();
        let mut collection = None;
        factory
            .GetSystemFontCollection(&mut collection, false)
            .map_err(|e| hr("GetSystemFontCollection", e))?;
        let collection = collection.ok_or_else(|| hr("collection is None", ""))?;

        let count = collection.GetFontFamilyCount();
        let mut families = Vec::with_capacity(count as usize);

        for i in 0..count {
            let family = collection
                .GetFontFamily(i)
                .map_err(|e| hr("GetFontFamily", e))?;
            let names = family
                .GetFamilyNames()
                .map_err(|e| hr("GetFamilyNames", e))?;
            if let Some(name) = extract_localized_string(&names) {
                families.push(name);
            }
        }

        families.sort_by_key(|a| a.to_lowercase());
        families.dedup();
        Ok(families)
    }
}

unsafe fn extract_localized_string(strings: &IDWriteLocalizedStrings) -> Option<String> {
    unsafe {
        let mut index = 0u32;
        let mut exists = BOOL::default();
        let hr_find = strings.FindLocaleName(w!("en-us"), &mut index, &mut exists);
        if hr_find.is_err() || !exists.as_bool() {
            index = 0;
        }

        let len = strings.GetStringLength(index).unwrap_or(0);
        if len == 0 {
            return None;
        }

        let mut buf = vec![0u16; (len + 1) as usize];
        if strings.GetString(index, &mut buf).is_err() {
            return None;
        }

        if buf.last() == Some(&0) {
            buf.pop();
        }

        String::from_utf16(&buf).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::{encode_char_utf16, encode_cluster_utf16, snap_to_pixel};

    #[test]
    fn encode_char_utf16_handles_bmp_and_astral_scalars() {
        let mut buf = [0u16; 2];
        // BMP character: 1 code unit
        let res = encode_char_utf16('A', &mut buf);
        assert_eq!(res, &[0x0041]);

        // Japanese Kanji (BMP): 1 code unit
        let res = encode_char_utf16('漢', &mut buf);
        assert_eq!(res, &[0x6F22]);

        // Emoji (Astral, surrogate pair): 2 code units
        let res = encode_char_utf16('🦀', &mut buf);
        assert_eq!(res, &[0xD83E, 0xDD80]);
    }

    #[test]
    fn encode_cluster_utf16_stack_and_fallback() {
        let mut stack_buf = [0u16; 32];
        let mut heap_buf = None;

        // Standard emoji cluster (e.g. 🎉)
        let s = encode_cluster_utf16("🎉", &mut stack_buf, &mut heap_buf);
        assert_eq!(s, &[0xD83C, 0xDF89]);
        assert!(heap_buf.is_none());

        // ZWJ family sequence (👨‍👩‍👧‍👦 = 7 chars, 11 UTF-16 code units)
        let s = encode_cluster_utf16("👨‍👩‍👧‍👦", &mut stack_buf, &mut heap_buf);
        assert_eq!(s.len(), 11);
        assert!(heap_buf.is_none());

        // Extremely long cluster (> 32 code units) triggers heap fallback
        let long_cluster = "a".repeat(35);
        let s = encode_cluster_utf16(&long_cluster, &mut stack_buf, &mut heap_buf);
        assert_eq!(s.len(), 35);
        assert!(heap_buf.is_some());
    }

    #[test]
    fn snap_leaves_whole_numbers_alone() {
        assert_eq!(snap_to_pixel(0.0, 1.0), 0.0);
        assert_eq!(snap_to_pixel(12.0, 1.0), 12.0);
    }

    #[test]
    fn snap_floors_fractional_values() {
        assert_eq!(snap_to_pixel(8.6, 1.0), 8.0);
        assert_eq!(snap_to_pixel(17.999, 1.0), 17.0);
    }

    #[test]
    fn snap_handles_negative_values_by_flooring() {
        // Flooring pushes negatives further from zero, but the renderer
        // never asks about negative pixel origins in practice — this test
        // just pins the behaviour so it can't drift silently.
        assert_eq!(snap_to_pixel(-0.5, 1.0), -1.0);
    }

    #[test]
    fn snap_at_dpi_one_matches_a_plain_floor() {
        assert_eq!(snap_to_pixel(10.0, 1.0), 10.0);
        assert_eq!(snap_to_pixel(10.7, 1.0), 10.0);
        assert_eq!(snap_to_pixel(-0.3, 1.0), -1.0);
    }

    #[test]
    fn snap_at_dpi_one_point_five_lands_on_physical_pixels() {
        // A DIP boundary at 150% is 1.5 physical pixels, so snapping to
        // DIPs would leave glyph origins on half-pixels. Snapping in
        // physical space and converting back gives 1/1.5 DIP steps.
        //
        // 11.7 is chosen so a plain `floor()` cannot pass: it gives 11.0,
        // which sits at 16.5 physical pixels — half a pixel off. (10.7
        // would floor to 10.0 = 15.0 physical, a whole pixel by accident,
        // and pin nothing.)
        let snapped = snap_to_pixel(11.7, 1.5);
        let physical = snapped * 1.5;
        assert!(
            (physical - physical.round()).abs() < 1e-4,
            "snapped {snapped} DIPs is {physical} physical pixels, not a whole pixel"
        );
        assert!(snapped <= 11.7);
    }

    #[test]
    fn snap_never_rounds_up() {
        for dpi in [1.0_f32, 1.25, 1.5, 2.0] {
            for v in [0.0_f32, 0.4, 7.9, 100.1] {
                assert!(snap_to_pixel(v, dpi) <= v + 1e-4, "v={v} dpi={dpi}");
            }
        }
    }
}
