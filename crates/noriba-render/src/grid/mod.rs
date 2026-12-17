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
mod link_underline;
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
use crate::{Affine, Bounds, Canvas, ClipShape, Color, RenderError};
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
    /// IME target clause fill and text (v0.5.9), derived from the scheme
    /// by `contrast::composition_target_colors`.
    composition_target_bg: Color,
    composition_target_fg: Color,
    /// What a selected glyph is drawn in when its own colour is unreadable
    /// on `selection_bg` (`contrast::selection_fallback_text`).
    selection_fallback_fg: Color,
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
    composition_target_bg: Color,
    composition_target_fg: Color,
    selection_fallback_fg: Color,
    bg_clear: Color,
}

impl ThemeColors {
    fn from_theme(theme: &ThemeConfig) -> Self {
        let palette = build_256_palette(&theme.palette)
            .into_iter()
            .map(|(r, g, b)| Color::from_rgb8(r, g, b))
            .collect();
        let (composition_target_bg, composition_target_fg) = composition_target_colors(theme);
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
            composition_target_bg,
            composition_target_fg,
            selection_fallback_fg: selection_fallback_text(theme),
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
            composition_target_bg: colors.composition_target_bg,
            composition_target_fg: colors.composition_target_fg,
            selection_fallback_fg: colors.selection_fallback_fg,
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

    /// The pixel-snapping DPI scale in use (tests).
    #[doc(hidden)]
    pub fn test_dpi_scale(&self) -> f32 {
        self.dpi_scale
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
        self.composition_target_bg = colors.composition_target_bg;
        self.composition_target_fg = colors.composition_target_fg;
        self.selection_fallback_fg = colors.selection_fallback_fg;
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
    /// `link_underline` is the hovered link's spans (same triples as
    /// `selection_spans`), underlined after the glyphs; empty draws nothing.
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
        link_underline: &[(u16, u16, u16)],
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
        canvas.push_clip(ClipShape::Rect {
            bounds: grid_rect,
            antialiased: true,
        });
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
        // Inclusive column ranges the selection pass fills, per screen
        // row; the fg pass swaps a glyph colour that is unreadable on the
        // fill (spec §1.4). Empty when nothing is selected.
        let mut selected_cols: Vec<Vec<(u16, u16)>> = Vec::new();
        if !selection_spans.is_empty() {
            selected_cols.resize(lines as usize, Vec::new());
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
            selected_cols[row as usize].push((start, end));
            canvas.fill_rect(rect, self.selection_bg);
        }
        // Foreground pass. The selected-text swap is decided once per
        // colour (spec §2.3): a one-entry memo of `(fg, swapped)` keeps
        // runs of one colour from re-running the contrast maths per cell.
        let mut swap_memo: Option<(Color, Color)> = None;
        for r in 0..lines {
            let row = rows[r as usize];
            for c in 0..cols {
                let cell = &row.cells[c as usize];
                if cell.ch == ' ' && cell.text.is_none() {
                    // Blank cell (either a genuine space or a continuation cell).
                    continue;
                }
                let mut color = self.color_for_fg(&cell.fg);
                if selected_cols
                    .get(r as usize)
                    .is_some_and(|spans| spans.iter().any(|&(s, e)| (s..=e).contains(&c)))
                {
                    color = match swap_memo {
                        Some((fg, swapped)) if fg == color => swapped,
                        _ => {
                            let swapped = self.selected_text_color(color);
                            swap_memo = Some((color, swapped));
                            swapped
                        }
                    };
                }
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
        self.paint_link_underline(
            canvas,
            origin,
            (rows, cols, lines),
            link_underline,
            selection_spans,
        );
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
        canvas.pop_clip();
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

        canvas.draw_grid_glyph(&TextRun {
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

#[cfg(test)]
mod glyph_route_tests;

/// `RecordingCanvas` + `FakeFontLoader` tests: pin the op stream the
/// painter emits, on every target (spec §6.2).
#[cfg(test)]
mod recording_tests;
