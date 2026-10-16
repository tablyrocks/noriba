//! Paints a terminal grid onto any `Canvas` (spec §5.4).
//!
//! Backend-neutral: the painter holds a resolved terminal `FontHandle`,
//! its cell metrics and a set of plain `Color`s, and emits `fill_rect` /
//! `stroke_rect` / `draw_text` ops against whatever `Canvas` a caller
//! hands it. That is what lets a caller nest a grid inside its own frame
//! (the preview cards) and what lets the same painter run on the Direct2D
//! backend today and a Metal/CoreText backend later.
//!
//! What it deliberately does NOT hold:
//! - `dpi_scale` as a geometry input: it describes how the grid is
//!   shown, not what the grid is. The caller decides it via the canvas's
//!   DPI. (The DPI scale is still handed in, but only as the basis for
//!   snapping glyph origins onto physical pixels — it scales nothing.)
//! - the `Clear` call: painting the whole surface is the frame's job.
//!   `background()` exposes the colour so the caller can do it.
//! - text rendering params (ClearType etc.): the backend owns them.

mod composition;
mod contrast;
mod cursor;
mod palette;

pub use composition::CompositionView;
pub use contrast::{
    MIN_TEXT_CONTRAST, composition_target_colors, contrast_ratio, selection_fallback_text,
    selection_text,
};
pub use cursor::hollow_cursor_inset_rect;
pub(crate) use cursor::snap_to_pixel;

use noriba_config::{FontConfig, ThemeConfig};
use noriba_terminal::{Color as TermColor, CursorStyle, Row, char_cell_width, cluster_cell_width};

use crate::text_api::{FontHandle, FontLoader, HAlign, TextRun, VAlign};
use crate::{Affine, Bounds, Canvas, Color, RenderError};
use palette::build_256_palette;

/// Holds the terminal font, its cell metrics and the resolved theme
/// colours, and puts cells onto whatever `Canvas` a caller hands it.
pub struct GridPainter {
    font: FontHandle,
    /// Cell metrics in DIPs: `(cell_width, cell_height)` of the resolved
    /// terminal font.
    cell: (f32, f32),
    /// Basis for pixel-snapping glyph origins, relative to 96 DPI
    /// (1.5 = 150%). NOT a font-size multiplier.
    dpi_scale: f32,
    /// 256-colour palette (indices 0-255 fully populated).
    palette: Vec<Color>,
    default_fg: Color,
    default_bg: Color,
    /// Fill applied to selected cells, painted after the background pass
    /// (so it can honour per-cell bg colours the shell set explicitly)
    /// and before the foreground pass (so glyphs stay legible on top).
    selection_bg: Color,
    /// Dimmed foreground for the composition overlay `Hint` style
    /// (attr 3, ATOK inline hints like `《私》`). Half-opacity `default_fg`.
    hint: Color,
    /// Colour the caller should `Clear` with before calling `paint`.
    /// Kept in sync with `theme.default_bg` so a theme change is visible
    /// even on cells the shell hasn't touched.
    bg_clear: Color,
}

/// Theme-derived colours, resolved once per `new` / `update_appearance`.
struct ThemeColors {
    palette: Vec<Color>,
    default_fg: Color,
    default_bg: Color,
    selection_bg: Color,
    hint: Color,
    bg_clear: Color,
}

impl ThemeColors {
    fn from_theme(theme: &ThemeConfig) -> Self {
        let palette = build_256_palette(&theme.palette)
            .into_iter()
            .map(|(r, g, b)| Color::from_rgb8(r, g, b))
            .collect();
        Self {
            palette,
            default_fg: Color::from_rgb8(
                theme.default_fg.0,
                theme.default_fg.1,
                theme.default_fg.2,
            ),
            default_bg: Color::from_rgb8(
                theme.default_bg.0,
                theme.default_bg.1,
                theme.default_bg.2,
            ),
            selection_bg: Color::from_rgb8(
                theme.selection_bg.0,
                theme.selection_bg.1,
                theme.selection_bg.2,
            ),
            hint: Color {
                r: theme.default_fg.0 as f32 / 255.0,
                g: theme.default_fg.1 as f32 / 255.0,
                b: theme.default_fg.2 as f32 / 255.0,
                a: 0.5,
            },
            bg_clear: Color::from_rgb8(theme.default_bg.0, theme.default_bg.1, theme.default_bg.2),
        }
    }
}

/// Resolves the terminal font for `font` and returns it with its cell
/// metrics.
fn resolve_font(
    fonts: &dyn FontLoader,
    font: &FontConfig,
) -> Result<(FontHandle, (f32, f32)), RenderError> {
    let handle = fonts
        .terminal_font(&font.family, font.size.max(1.0))
        .map_err(|e| RenderError::Init(format!("terminal font: {e}")))?;
    let metrics = fonts.metrics(handle);
    Ok((handle, (metrics.cell_width, metrics.cell_height)))
}

impl GridPainter {
    /// `dpi_scale` does not scale the font — the font size is a DIP
    /// quantity and the canvas's DPI does the physical scaling. It is
    /// still needed so glyph rects can be snapped to physical pixel
    /// boundaries (see `snap_to_pixel`).
    pub fn new(
        fonts: &dyn FontLoader,
        font: &FontConfig,
        theme: &ThemeConfig,
        dpi_scale: f32,
    ) -> Result<Self, RenderError> {
        let (font, cell) = resolve_font(fonts, font)?;
        let colors = ThemeColors::from_theme(theme);
        Ok(Self {
            font,
            cell,
            dpi_scale: dpi_scale.max(0.1),
            palette: colors.palette,
            default_fg: colors.default_fg,
            default_bg: colors.default_bg,
            selection_bg: colors.selection_bg,
            hint: colors.hint,
            bg_clear: colors.bg_clear,
        })
    }

    /// Cell metrics in DIPs. Independent of DPI — the caller composes
    /// it when converting to physical pixels (`noriba_gui::App::present_scale`
    /// is the one place that does).
    pub fn cell_size(&self) -> (f32, f32) {
        self.cell
    }

    /// The colour the caller should `Clear` the frame with before
    /// calling `paint`.
    pub fn background(&self) -> Color {
        self.bg_clear
    }

    /// Adopt a new DPI scale. This does NOT re-resolve the font: the
    /// font size is in DIPs and does not move with DPI. Only the
    /// pixel-snapping basis changes.
    pub fn set_dpi(&mut self, dpi_scale: f32) {
        self.dpi_scale = dpi_scale.max(0.1);
    }

    /// Update font and theme settings in place.
    pub fn update_appearance(
        &mut self,
        fonts: &dyn FontLoader,
        font: &FontConfig,
        theme: &ThemeConfig,
    ) -> Result<(), RenderError> {
        let (handle, cell) = resolve_font(fonts, font)?;
        self.font = handle;
        self.cell = cell;
        let colors = ThemeColors::from_theme(theme);
        self.palette = colors.palette;
        self.default_fg = colors.default_fg;
        self.default_bg = colors.default_bg;
        self.selection_bg = colors.selection_bg;
        self.hint = colors.hint;
        self.bg_clear = colors.bg_clear;
        Ok(())
    }

    /// Paint `rows` onto `canvas`, with cell (0, 0) at `origin` (DIPs).
    ///
    /// The caller owns the frame and is responsible for `clear`ing with
    /// `background()` before this runs. `origin` exists because a nested
    /// grid — a preview card — does not start at the surface's top-left;
    /// the main terminal passes its grid-area corner.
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
    /// `composition` is `Some(view)` when an IME composition is active
    /// (see `CompositionView`). The overlay's own `view.col`/`view.row`
    /// anchor is independent of the blink-gated `cursor` parameter so the
    /// preedit stays visible during the cursor's blink-off phase — see
    /// `App::render`. It is painted in the same pass as the grid (see
    /// `paint_composition_overlay` for why a separate pass would corrupt
    /// the flip-sequential swapchain).
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        canvas: &mut dyn Canvas,
        origin: (f32, f32),
        rows: &[&Row],
        cols: u16,
        lines: u16,
        cursor: Option<(u16, u16, CursorStyle)>,
        focused: bool,
        selection_spans: &[(u16, u16, u16)],
        composition: Option<CompositionView<'_>>,
    ) {
        let (cw, ch) = self.cell;
        // Background pass.
        // 1. Fill entire grid with default background in a single draw call.
        let grid_rect = Bounds {
            left: origin.0,
            top: origin.1,
            right: origin.0 + cols as f32 * cw,
            bottom: origin.1 + lines as f32 * ch,
        };
        canvas.fill_rect(grid_rect, self.default_bg);

        // 2. Only paint spans with non-default background colors. Contiguous
        // cells with the same color on the same line are coalesced into a
        // single fill_rect call.
        for r in 0..lines {
            let row = rows[r as usize];
            for_each_non_default_bg_span(row, cols, |start_c, end_c, bg| {
                let color = self.color_for_bg(bg);
                let rect = Bounds {
                    left: origin.0 + start_c as f32 * cw,
                    top: origin.1 + r as f32 * ch,
                    right: origin.0 + end_c as f32 * cw,
                    bottom: origin.1 + (r as f32 + 1.0) * ch,
                };
                canvas.fill_rect(rect, color);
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
            let rect = Bounds {
                left: origin.0 + start as f32 * cw,
                top: origin.1 + row as f32 * ch,
                right: origin.0 + (end as f32 + 1.0) * cw,
                bottom: origin.1 + (row as f32 + 1.0) * ch,
            };
            canvas.fill_rect(rect, self.selection_bg);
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
                let color = self.color_for_fg(&cell.fg);
                if let Some(text) = cell.text.as_deref() {
                    let span = cluster_cell_width(text);
                    self.draw_glyph(
                        canvas,
                        text,
                        origin.0 + c as f32 * cw,
                        origin.1 + r as f32 * ch,
                        color,
                        span,
                    );
                } else {
                    let span = char_cell_width(cell.ch);
                    self.draw_glyph(
                        canvas,
                        cell.ch.encode_utf8(&mut [0u8; 4]),
                        origin.0 + c as f32 * cw,
                        origin.1 + r as f32 * ch,
                        color,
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
            self.draw_cursor(canvas, origin, row, cursor_col, cursor_row, style, focused);
        }

        // Composition overlay pass. Draws the IME preedit at the
        // cursor cell with attr-aware styling. Must stay inside this
        // same frame as the grid above — the flip-sequential swapchain
        // (BufferCount 2) would otherwise target the stale N-1 back
        // buffer on a second Present.
        if let Some(view) = composition {
            self.paint_composition_overlay(canvas, origin, &view, cols);
        }
    }

    /// Draw one glyph (a scalar or a full grapheme cluster) into the
    /// layout rect defined by `(x, y)` and `span * cell_width`.
    ///
    /// `span` is the number of grid cells the glyph occupies (1 for
    /// regular, 2 for East-Asian Wide / Fullwidth, as judged on the
    /// terminal side) so the layout rect matches the glyph's actual
    /// advance and it is neither clipped nor bled into the next cell.
    ///
    /// Only the top-left anchor is snapped to whole physical pixels,
    /// which is where blur-inducing subpixel drift shows up in practice;
    /// the right and bottom edges stay derived from the (possibly
    /// fractional) cell metrics so the text still fills the intended
    /// span. `wrap: false` prevents word-wrapping or vertical pushing
    /// when rendering individual glyphs within their allocated cell span.
    fn draw_glyph(
        &self,
        canvas: &mut dyn Canvas,
        text: &str,
        x: f32,
        y: f32,
        color: Color,
        span: u16,
    ) {
        let span = span.max(1) as f32;
        let left = snap_to_pixel(x, self.dpi_scale);
        let top = snap_to_pixel(y, self.dpi_scale);

        // When a single cell (span == 1) contains an ambiguous-width character
        // (such as circled digits ①..⑳ or ❶..➓), terminal applications expect
        // it to occupy only 1 cell. However, East Asian fallback fonts (like
        // Meiryo) render them at full-width (~2 cells).
        // To prevent overflowing into the adjacent cell (which causes collisions
        // and cursor erasure), we compress the glyph horizontally by 0.5x so it
        // fits precisely within the 1-cell boundary.
        let is_ambiguous = span == 1.0
            && text
                .chars()
                .next()
                .is_some_and(noriba_terminal::is_ambiguous_wide_char);

        let orig_transform = canvas.transform();
        if is_ambiguous {
            let scale_t = Affine::horizontal_scale_around(0.5, left);
            canvas.set_transform(scale_t.then(&orig_transform));
        }

        canvas.draw_text(&TextRun {
            text,
            font: self.font,
            bounds: Bounds {
                left,
                top,
                right: if is_ambiguous {
                    left + self.cell.0 * 2.0
                } else {
                    left + self.cell.0 * span
                },
                bottom: top + self.cell.1,
            },
            color,
            h_align: HAlign::Leading,
            v_align: VAlign::Top,
            wrap: false,
            clip: is_ambiguous,
            color_glyphs: true,
        });

        if is_ambiguous {
            canvas.set_transform(orig_transform);
        }
    }

    /// Draw the terminal cursor at `(col, row)` on top of `row`, with
    /// cell (0, 0) at `origin`. Block reverses the cell (fill in fg,
    /// re-stamp the glyph in bg) so the character remains readable;
    /// Underscore and Bar are thin fg-coloured strips at the cell's
    /// bottom / left edge and leave the underlying character alone.
    #[allow(clippy::too_many_arguments)]
    fn draw_cursor(
        &self,
        canvas: &mut dyn Canvas,
        origin: (f32, f32),
        row: &Row,
        col: u16,
        row_idx: u16,
        style: CursorStyle,
        focused: bool,
    ) {
        let (cw, ch) = self.cell;
        let (start_col, span) = row.cursor_span_at(col);
        let left = origin.0 + start_col as f32 * cw;
        let width = span as f32 * cw;
        let top = origin.1 + row_idx as f32 * ch;

        match style {
            CursorStyle::Block => {
                let rect = Bounds {
                    left,
                    top,
                    right: left + width,
                    bottom: top + ch,
                };
                if focused {
                    canvas.fill_rect(rect, self.default_fg);

                    // Re-stamp the underlying glyph in the background colour so
                    // the character stays legible under the reverse-video block.
                    let cell = &row.cells[start_col as usize];
                    if cell.ch != ' ' || cell.text.is_some() {
                        if let Some(text) = cell.text.as_deref() {
                            self.draw_glyph(canvas, text, left, top, self.default_bg, span);
                        } else {
                            self.draw_glyph(
                                canvas,
                                cell.ch.encode_utf8(&mut [0u8; 4]),
                                left,
                                top,
                                self.default_bg,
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
                    let stroke_width_px = 1.0 * self.dpi_scale;
                    let inset = hollow_cursor_inset_rect(rect, stroke_width_px);
                    canvas.stroke_rect(inset, self.default_fg, stroke_width_px);
                }
            }
            CursorStyle::Underscore => {
                let thickness = (ch * 0.1).clamp(1.0, 3.0);
                let rect = Bounds {
                    left,
                    top: top + ch - thickness,
                    right: left + width,
                    bottom: top + ch,
                };
                canvas.fill_rect(rect, self.default_fg);
            }
            CursorStyle::Bar => {
                let thickness = (cw * 0.15).clamp(1.0, 3.0);
                let rect = Bounds {
                    left,
                    top,
                    right: left + thickness,
                    bottom: top + ch,
                };
                canvas.fill_rect(rect, self.default_fg);
            }
        }
    }

    /// Exact colour for every cell: `Rgb` no longer goes through a
    /// bounded brush cache, so it can never fall back to the default.
    fn color_for_fg(&self, color: &TermColor) -> Color {
        match color {
            TermColor::Default => self.default_fg,
            TermColor::Indexed(i) => self.palette[*i as usize],
            TermColor::Rgb(r, g, b) => Color::from_rgb8(*r, *g, *b),
        }
    }

    fn color_for_bg(&self, color: &TermColor) -> Color {
        match color {
            TermColor::Default => self.default_bg,
            TermColor::Indexed(i) => self.palette[*i as usize],
            TermColor::Rgb(r, g, b) => Color::from_rgb8(*r, *g, *b),
        }
    }

    /// Paint the IME composition preedit at `(view.col, view.row)` on top
    /// of the already-drawn grid, with cell (0, 0) at `origin`. `cols` is
    /// the terminal grid width in cells — used to clip the overlay so it
    /// never extends past the right edge (wrap policy for long preedits
    /// is deferred; see the spec's "undecided" section). Geometry comes
    /// from the pure `composition::layout_preedit` /
    /// `composition::underline_x_range`; with no clauses the op stream is
    /// identical to the pre-mac.4 overlay.
    ///
    /// Called by `paint()` inline, inside the same frame as the grid, so
    /// the overlay lands in the SAME back buffer as the fresh frame
    /// content. A separate begin/end/present pass would target the other
    /// back buffer under `DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL`
    /// (`BufferCount: 2`, see `crates/noriba-render/src/swapchain.rs`),
    /// which still holds stale N-1 frame content — the overlay would
    /// then paint on top of that stale grid, causing visual corruption.
    fn paint_composition_overlay(
        &self,
        canvas: &mut dyn Canvas,
        origin: (f32, f32),
        view: &CompositionView<'_>,
        cols: u16,
    ) {
        if view.text.is_empty() {
            return;
        }
        let (cw, ch) = self.cell;
        for cell in composition::layout_preedit(view, cols) {
            let rect = Bounds {
                left: origin.0 + cell.col as f32 * cw,
                top: origin.1 + view.row as f32 * ch,
                right: origin.0 + (cell.col as f32 + cell.span as f32) * cw,
                bottom: origin.1 + (view.row as f32 + 1.0) * ch,
            };
            // Background pass: the target clause carries the highlight.
            let bg = match cell.style {
                OverlayStyle::TargetConverted => self.selection_bg,
                _ => self.default_bg,
            };
            canvas.fill_rect(rect, bg);
            // Foreground pass.
            let fg = match cell.style {
                OverlayStyle::Hint => self.hint,
                _ => self.default_fg,
            };
            self.draw_glyph(
                canvas,
                cell.ch.encode_utf8(&mut [0u8; 4]),
                rect.left,
                rect.top,
                fg,
                cell.span,
            );
            // One thin underline weight for every underlined style
            // (option A: the target is never thickened). Clause / attr-run
            // boundaries pull the touching ends inward to open a gap.
            if cell.underline {
                let thickness = (ch * 0.08).clamp(1.0, 2.0);
                let (left, right) = composition::underline_x_range(
                    rect.left,
                    rect.right,
                    cell.gap_left,
                    cell.gap_right,
                    self.dpi_scale,
                );
                canvas.fill_rect(
                    Bounds {
                        left,
                        top: rect.bottom - thickness,
                        right,
                        bottom: rect.bottom,
                    },
                    self.default_fg,
                );
            }
        }
    }
}

/// Composition attribute style resolved from the raw `GCS_COMPATTR` byte.
/// Duplicated as a small enum inside noriba-render (rather than importing
/// from noriba-gui) so the render crate stays free of a GUI-layer
/// dependency. The mapping mirrors `noriba_gui::composition::attr_style`
/// — keep them in sync. Attr 2 (converted, non-target clause) maps to
/// `Unknown` and is underlined like `Input`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OverlayStyle {
    Input,           // attr 0 → underline
    TargetConverted, // attr 1 → highlight background
    Hint,            // attr 3 → dimmed foreground
    Unknown,         // fall back to Input
}

/// Scan `row` up to `cols` and invoke `f(start_col, end_col_exclusive, color)`
/// for each contiguous span of non-default background color. Cells with
/// `Color::Default` are skipped because the caller already clears the entire
/// grid background in one shot.
pub(crate) fn for_each_non_default_bg_span(
    row: &Row,
    cols: u16,
    mut f: impl FnMut(u16, u16, &TermColor),
) {
    let mut c = 0;
    let limit = (cols as usize).min(row.cells.len());
    while c < limit {
        let cell = &row.cells[c];
        if cell.bg == TermColor::Default {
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

/// `RecordingCanvas` + `FakeFontLoader` tests: pin the op stream the
/// painter emits, on every target (spec §6.2).
#[cfg(test)]
mod recording_tests {
    use super::*;
    use crate::{DrawCmd, FakeFontLoader, RecordingCanvas};

    /// FakeFontLoader size 10 → cell (6.0, 12.5).
    fn painter(fonts: &FakeFontLoader, dpi: f32) -> GridPainter {
        let font = FontConfig {
            family: "Fake Mono".into(),
            size: 10.0,
        };
        GridPainter::new(fonts, &font, &ThemeConfig::default(), dpi).expect("GridPainter::new")
    }

    fn theme_rgb(c: noriba_config::RgbColor) -> Color {
        Color::from_rgb8(c.0, c.1, c.2)
    }

    #[test]
    fn a_new_painter_reports_fake_metrics_and_theme_background() {
        let fonts = FakeFontLoader::new();
        let p = painter(&fonts, 1.0);
        assert_eq!(p.cell_size(), (6.0, 12.5));
        assert_eq!(p.background(), theme_rgb(ThemeConfig::default().default_bg));
    }

    #[test]
    fn a_bg_span_coalesces_into_one_fill_rect_per_same_colour_run() {
        let fonts = FakeFontLoader::new();
        let mut p = painter(&fonts, 1.0);
        let mut row = Row::blank(6);
        row.cells[1].bg = TermColor::Rgb(10, 20, 30);
        row.cells[2].bg = TermColor::Rgb(10, 20, 30);
        row.cells[3].bg = TermColor::Rgb(10, 20, 30);
        row.cells[4].bg = TermColor::Indexed(2);
        let mut c = RecordingCanvas::new(1.0);
        p.paint(&mut c, (1.0, 2.0), &[&row], 6, 1, None, true, &[], None);
        let fills: Vec<_> = c
            .cmds
            .iter()
            .filter_map(|cmd| match cmd {
                DrawCmd::FillRect { bounds, color } => Some((*bounds, *color)),
                _ => None,
            })
            .collect();
        let palette = build_256_palette(&ThemeConfig::default().palette);
        let (r2, g2, b2) = palette[2];
        assert_eq!(
            fills,
            vec![
                // Whole-grid default background first.
                (
                    Bounds::new(1.0, 2.0, 1.0 + 6.0 * 6.0, 2.0 + 12.5),
                    theme_rgb(ThemeConfig::default().default_bg)
                ),
                // Cols 1..4 as a single run in the exact RGB colour.
                (
                    Bounds::new(1.0 + 6.0, 2.0, 1.0 + 4.0 * 6.0, 2.0 + 12.5),
                    Color::from_rgb8(10, 20, 30)
                ),
                // Col 4 in palette[2].
                (
                    Bounds::new(1.0 + 4.0 * 6.0, 2.0, 1.0 + 5.0 * 6.0, 2.0 + 12.5),
                    Color::from_rgb8(r2, g2, b2)
                ),
            ]
        );
        // Blank row: no glyphs.
        assert!(!c.cmds.iter().any(|cmd| matches!(cmd, DrawCmd::Text { .. })));
    }

    #[test]
    fn b_focused_block_cursor_fills_then_restamps_the_glyph_in_default_bg() {
        let fonts = FakeFontLoader::new();
        let mut p = painter(&fonts, 1.0);
        let mut row = Row::blank(4);
        row.cells[2].ch = 'x';
        let mut c = RecordingCanvas::new(1.0);
        p.paint(
            &mut c,
            (0.0, 0.0),
            &[&row],
            4,
            1,
            Some((2, 0, CursorStyle::Block)),
            true,
            &[],
            None,
        );
        let theme = ThemeConfig::default();
        let n = c.cmds.len();
        assert!(n >= 2);
        assert_eq!(
            c.cmds[n - 2],
            DrawCmd::FillRect {
                bounds: Bounds::new(12.0, 0.0, 18.0, 12.5),
                color: theme_rgb(theme.default_fg),
            }
        );
        match &c.cmds[n - 1] {
            DrawCmd::Text {
                text,
                color,
                bounds,
                ..
            } => {
                assert_eq!(text, "x");
                assert_eq!(*color, theme_rgb(theme.default_bg));
                assert_eq!(*bounds, Bounds::new(12.0, 0.0, 18.0, 12.5));
            }
            other => panic!("expected the re-stamped glyph, got {other:?}"),
        }
    }

    #[test]
    fn c_unfocused_block_cursor_strokes_the_hollow_inset_rect() {
        let fonts = FakeFontLoader::new();
        let mut p = painter(&fonts, 1.5);
        let row = Row::blank(4);
        let mut c = RecordingCanvas::new(1.5);
        p.paint(
            &mut c,
            (0.0, 0.0),
            &[&row],
            4,
            1,
            Some((1, 0, CursorStyle::Block)),
            false,
            &[],
            None,
        );
        let strokes: Vec<_> = c
            .cmds
            .iter()
            .filter(|cmd| matches!(cmd, DrawCmd::StrokeRect { .. }))
            .collect();
        assert_eq!(
            strokes,
            vec![&DrawCmd::StrokeRect {
                bounds: hollow_cursor_inset_rect(Bounds::new(6.0, 0.0, 12.0, 12.5), 1.5),
                color: theme_rgb(ThemeConfig::default().default_fg),
                width: 1.5,
            }]
        );
        // No reverse-video fill for the unfocused cursor: only the grid bg.
        let fills = c
            .cmds
            .iter()
            .filter(|cmd| matches!(cmd, DrawCmd::FillRect { .. }))
            .count();
        assert_eq!(fills, 1);
    }

    #[test]
    fn d_glyph_text_runs_no_wrap_do_not_clip_and_enable_colour_glyphs() {
        let fonts = FakeFontLoader::new();
        // 1.5 so the snapped origin differs from the raw one.
        let mut p = painter(&fonts, 1.5);
        let mut row = Row::blank(4);
        row.cells[1].ch = 'a';
        row.cells[2].text = Some("👍🏽".into());
        row.cells[2].ch = '👍';
        let mut c = RecordingCanvas::new(1.5);
        p.paint(&mut c, (0.3, 0.7), &[&row], 4, 1, None, true, &[], None);
        let texts: Vec<_> = c
            .cmds
            .iter()
            .filter(|cmd| matches!(cmd, DrawCmd::Text { .. }))
            .collect();
        assert_eq!(texts.len(), 2);
        for t in &texts {
            let DrawCmd::Text {
                wrap,
                clip,
                color_glyphs,
                h_align,
                v_align,
                ..
            } = t
            else {
                unreachable!()
            };
            assert!(!*wrap);
            assert!(!*clip);
            assert!(*color_glyphs);
            assert_eq!(*h_align, HAlign::Leading);
            assert_eq!(*v_align, VAlign::Top);
        }
        let DrawCmd::Text { text, bounds, .. } = texts[0] else {
            unreachable!()
        };
        assert_eq!(text, "a");
        let left = snap_to_pixel(0.3 + 6.0, 1.5);
        let top = snap_to_pixel(0.7, 1.5);
        assert_eq!(*bounds, Bounds::new(left, top, left + 6.0, top + 12.5));
        let DrawCmd::Text { text, bounds, .. } = texts[1] else {
            unreachable!()
        };
        assert_eq!(text, "👍🏽");
        let left = snap_to_pixel(0.3 + 2.0 * 6.0, 1.5);
        let span = cluster_cell_width("👍🏽").max(1) as f32;
        assert_eq!(bounds.right, left + 6.0 * span);
    }

    #[test]
    fn e_ime_hint_style_draws_the_glyph_at_half_alpha_without_underline() {
        let fonts = FakeFontLoader::new();
        let mut p = painter(&fonts, 1.0);
        let row = Row::blank(6);
        let mut c = RecordingCanvas::new(1.0);
        // "私" with attr 3 (Hint).
        p.paint(
            &mut c,
            (0.0, 0.0),
            &[&row],
            6,
            1,
            None,
            true,
            &[],
            Some(CompositionView {
                text: "私",
                attrs: &[3],
                clauses: &[],
                cursor_wchar: 0,
                col: 1,
                row: 0,
            }),
        );
        let fg = ThemeConfig::default().default_fg;
        let hint = Color {
            r: fg.0 as f32 / 255.0,
            g: fg.1 as f32 / 255.0,
            b: fg.2 as f32 / 255.0,
            a: 0.5,
        };
        let n = c.cmds.len();
        // Overlay = bg fill + glyph, no underline for Hint.
        assert_eq!(
            c.cmds[n - 2],
            DrawCmd::FillRect {
                bounds: Bounds::new(6.0, 0.0, 18.0, 12.5),
                color: theme_rgb(ThemeConfig::default().default_bg),
            }
        );
        match &c.cmds[n - 1] {
            DrawCmd::Text { text, color, .. } => {
                assert_eq!(text, "私");
                assert_eq!(*color, hint);
                assert_eq!(color.a, 0.5);
            }
            other => panic!("expected the hint glyph, got {other:?}"),
        }
    }

    fn fills(c: &RecordingCanvas) -> Vec<(Bounds, Color)> {
        c.cmds
            .iter()
            .filter_map(|cmd| match cmd {
                DrawCmd::FillRect { bounds, color } => Some((*bounds, *color)),
                _ => None,
            })
            .collect()
    }

    /// Same expression as `paint_composition_overlay` (FakeFontLoader
    /// cell height 12.5 → 1.0 DIP).
    fn underline_thickness() -> f32 {
        (12.5f32 * 0.08).clamp(1.0, 2.0)
    }

    #[test]
    fn f_ime_overlay_without_clauses_keeps_the_legacy_fill_stream() {
        let fonts = FakeFontLoader::new();
        let mut p = painter(&fonts, 1.0);
        let row = Row::blank(10);
        let mut c = RecordingCanvas::new(1.0);
        // Input, Target, Target, Hint — each kanji is 2 cells (12 DIP).
        p.paint(
            &mut c,
            (0.0, 0.0),
            &[&row],
            10,
            1,
            None,
            true,
            &[],
            Some(CompositionView {
                text: "変換候補",
                attrs: &[0, 1, 1, 3],
                clauses: &[],
                cursor_wchar: 2,
                col: 0,
                row: 0,
            }),
        );
        let theme = ThemeConfig::default();
        let (bg, fg, sel) = (
            theme_rgb(theme.default_bg),
            theme_rgb(theme.default_fg),
            theme_rgb(theme.selection_bg),
        );
        let t = underline_thickness();
        assert_eq!(
            fills(&c),
            vec![
                (Bounds::new(0.0, 0.0, 60.0, 12.5), bg),
                (Bounds::new(0.0, 0.0, 12.0, 12.5), bg),
                (Bounds::new(0.0, 12.5 - t, 12.0, 12.5), fg),
                (Bounds::new(12.0, 0.0, 24.0, 12.5), sel),
                (Bounds::new(24.0, 0.0, 36.0, 12.5), sel),
                (Bounds::new(36.0, 0.0, 48.0, 12.5), bg),
            ]
        );
    }

    #[test]
    fn g_ime_clauses_underline_the_target_and_gap_at_the_boundary() {
        let fonts = FakeFontLoader::new();
        let mut p = painter(&fonts, 1.0);
        let row = Row::blank(10);
        let mut c = RecordingCanvas::new(1.0);
        p.paint(
            &mut c,
            (0.0, 0.0),
            &[&row],
            10,
            1,
            None,
            true,
            &[],
            Some(CompositionView {
                text: "変換候補",
                attrs: &[1, 1, 2, 2],
                clauses: &[0, 2, 4],
                cursor_wchar: 2,
                col: 0,
                row: 0,
            }),
        );
        let theme = ThemeConfig::default();
        let (bg, fg, sel) = (
            theme_rgb(theme.default_bg),
            theme_rgb(theme.default_fg),
            theme_rgb(theme.selection_bg),
        );
        let t = underline_thickness();
        assert_eq!(
            fills(&c),
            vec![
                (Bounds::new(0.0, 0.0, 60.0, 12.5), bg),
                // Target clause: highlight + the same thin underline.
                (Bounds::new(0.0, 0.0, 12.0, 12.5), sel),
                (Bounds::new(0.0, 12.5 - t, 12.0, 12.5), fg),
                (Bounds::new(12.0, 0.0, 24.0, 12.5), sel),
                (Bounds::new(12.0, 12.5 - t, 24.0, 12.5), fg),
                // Next clause starts one physical pixel late: gap [24, 25).
                (Bounds::new(24.0, 0.0, 36.0, 12.5), bg),
                (Bounds::new(25.0, 12.5 - t, 36.0, 12.5), fg),
                (Bounds::new(36.0, 0.0, 48.0, 12.5), bg),
                (Bounds::new(36.0, 12.5 - t, 48.0, 12.5), fg),
            ]
        );
    }

    #[test]
    fn h_ime_atok_hint_with_clauses_stays_dimmed_and_un_underlined() {
        let fonts = FakeFontLoader::new();
        let mut p = painter(&fonts, 1.0);
        let row = Row::blank(10);
        let mut c = RecordingCanvas::new(1.0);
        p.paint(
            &mut c,
            (0.0, 0.0),
            &[&row],
            10,
            1,
            None,
            true,
            &[],
            Some(CompositionView {
                text: "I《私》",
                attrs: &[1, 3, 3, 3],
                clauses: &[0, 1, 4],
                cursor_wchar: 0,
                col: 0,
                row: 0,
            }),
        );
        let fg = theme_rgb(ThemeConfig::default().default_fg);
        let underlines: Vec<_> = fills(&c)
            .into_iter()
            .filter(|(_, color)| *color == fg)
            .collect();
        // Only "I" (the target) is underlined; round(6 - 0.5) = 6 keeps its
        // right end on the cell edge at 1x.
        let t = underline_thickness();
        assert_eq!(
            underlines,
            vec![(Bounds::new(0.0, 12.5 - t, 6.0, 12.5), fg)]
        );
        let hint_glyphs = c
            .cmds
            .iter()
            .filter(|cmd| matches!(cmd, DrawCmd::Text { color, .. } if color.a == 0.5))
            .count();
        assert_eq!(hint_glyphs, 3, "《 私 》 stay dimmed");
    }
}
