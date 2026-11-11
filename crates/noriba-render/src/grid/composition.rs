//! IME preedit overlay (v0.5.0-mac.4 F1, colours v0.5.9). Pure layout
//! helpers turn a `CompositionView` into per-glyph cells, underline x
//! ranges, dotted segments and the caret column, so the clause-gap and mode
//! rules are unit-testable without a canvas. The painter
//! (`GridPainter::paint_composition_overlay`) turns the result into
//! `fill_rect` / `draw_text` ops.

use noriba_terminal::char_cell_width;

use super::{GridPainter, snap_to_pixel};
use crate::{Bounds, Canvas};

/// Composition attribute style resolved from the raw `GCS_COMPATTR` byte.
/// Duplicated as a small enum inside noriba-render (rather than importing
/// from noriba-gui) so the render crate stays free of a GUI-layer
/// dependency. The mapping mirrors `noriba_gui::composition::attr_style`
/// — keep them in sync. How a style is underlined depends on the
/// preedit's mode (`is_converting`), not on the style alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OverlayStyle {
    Input,           // attr 0 → underlined by mode (dotted / solid)
    TargetConverted, // attr 1 → filled in the scheme's blue, no underline
    Hint,            // attr 3 → dimmed foreground
    Unknown,         // underlined like Input, by mode
}

pub(super) fn overlay_style(attr: u8) -> OverlayStyle {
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

/// Everything `GridPainter::paint` needs to draw an active IME preedit.
///
/// `attrs` has one byte per UTF-16 code unit of `text` (IMM32
/// `GCS_COMPATTR` layout). `clauses` is either empty (no clause
/// information) or a `[0, …, len]` table of UTF-16 clause offsets (IMM32
/// `GCS_COMPCLAUSE` layout, already validated by the GUI layer); it only
/// places the gaps between converted clauses — the mode (`is_converting`)
/// decides the look. `(col, row)` is the anchor cell — the terminal
/// cursor — and is independent of the blink-gated cursor so the preedit
/// stays visible during the blink-off phase. `cursor_wchar` is the caret
/// inside the preedit; it is drawn as a thin line while typing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompositionView<'a> {
    pub text: &'a str,
    pub attrs: &'a [u8],
    pub clauses: &'a [u32],
    pub cursor_wchar: usize,
    pub col: u16,
    pub row: u16,
}

/// How far an underline end that touches a clause boundary is pulled
/// inward, per end. Both ends together open a ~1 DIP gap (spec §5-2);
/// `underline_x_range` snaps the result to physical pixels.
const CLAUSE_GAP_INSET_DIP: f32 = 0.5;

/// How a preedit glyph is underlined (spec §1.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum UnderlineKind {
    None,
    /// Not converted yet (typing).
    Dotted,
    /// A converted clause other than the target.
    Solid,
}

/// One preedit glyph as laid out on the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PreeditCell {
    pub ch: char,
    /// Grid column of the glyph's left edge.
    pub col: u16,
    /// Cells the glyph covers (`char_cell_width`).
    pub span: u16,
    pub style: OverlayStyle,
    pub underline: UnderlineKind,
    /// The glyph starts a clause / attr run (not at the preedit start).
    pub gap_left: bool,
    /// The glyph ends a clause / attr run (not at the preedit end).
    pub gap_right: bool,
}

/// A preedit with at least one target-clause unit is being converted;
/// otherwise the user is still typing. IMEs do not reliably mark the
/// converted non-target clauses (ATOK sends them as attr 0), so the mode
/// — not the attr byte — decides between "not converted" and "converted".
pub(super) fn is_converting(view: &CompositionView<'_>) -> bool {
    view.attrs
        .iter()
        .any(|&attr| overlay_style(attr) == OverlayStyle::TargetConverted)
}

/// Lay the preedit out from `view.col`, stopping at the first glyph that
/// would start at or past `cols`.
///
/// Typing dots every non-Hint glyph and never gaps; converting leaves the
/// target and hints bare, underlines everything else solid, and gaps an
/// underline end at a clause boundary or where the attr style changes.
pub(super) fn layout_preedit(view: &CompositionView<'_>, cols: u16) -> Vec<PreeditCell> {
    let converting = is_converting(view);
    let total_wchar: usize = view.text.encode_utf16().count();
    let mut cells: Vec<PreeditCell> = Vec::new();
    let mut wchar_ranges: Vec<(usize, usize)> = Vec::new();
    let mut col = view.col;
    let mut wchar = 0usize;
    for ch in view.text.chars() {
        if col >= cols {
            break;
        }
        let span = char_cell_width(ch);
        let style = view
            .attrs
            .get(wchar)
            .map_or(OverlayStyle::Unknown, |&attr| overlay_style(attr));
        let underline = match style {
            OverlayStyle::TargetConverted | OverlayStyle::Hint => UnderlineKind::None,
            OverlayStyle::Input | OverlayStyle::Unknown if converting => UnderlineKind::Solid,
            OverlayStyle::Input | OverlayStyle::Unknown => UnderlineKind::Dotted,
        };
        cells.push(PreeditCell {
            ch,
            col,
            span,
            style,
            underline,
            gap_left: false,
            gap_right: false,
        });
        let end = wchar + ch.len_utf16();
        wchar_ranges.push((wchar, end));
        col = col.saturating_add(span);
        wchar = end;
    }
    if converting {
        let is_clause_boundary =
            |w: usize| w != 0 && w != total_wchar && view.clauses.iter().any(|&c| c as usize == w);
        for i in 0..cells.len() {
            let (start, end) = wchar_ranges[i];
            let style_changes_before = i > 0 && cells[i - 1].style != cells[i].style;
            let style_changes_after = i + 1 < cells.len() && cells[i + 1].style != cells[i].style;
            cells[i].gap_left = is_clause_boundary(start) || style_changes_before;
            cells[i].gap_right = is_clause_boundary(end) || style_changes_after;
        }
    }
    cells
}

/// The underline's `(left, right)` in DIPs for a glyph spanning
/// `left..right`. Ends flagged as gapped move inward by
/// `CLAUSE_GAP_INSET_DIP` and are rounded to the physical pixel grid,
/// which guarantees a visible gap of at least one physical pixel between
/// neighbouring clauses at any scale ≥ 1. Unflagged ends are returned
/// untouched, so a layout without gaps paints exactly the glyph span.
pub(super) fn underline_x_range(
    left: f32,
    right: f32,
    gap_left: bool,
    gap_right: bool,
    dpi_scale: f32,
) -> (f32, f32) {
    let dpi = dpi_scale.max(0.1);
    let l = if gap_left {
        ((left + CLAUSE_GAP_INSET_DIP) * dpi).round() / dpi
    } else {
        left
    };
    let r = if gap_right {
        ((right - CLAUSE_GAP_INSET_DIP) * dpi).round() / dpi
    } else {
        right
    };
    (l, r.max(l))
}

/// Grid column the caret line sits on while typing: the left edge of the
/// glyph `view.cursor_wchar` points at, that glyph's right edge when the
/// cursor falls inside a surrogate pair, or the right edge of the last
/// glyph at the end. `None` while converting, or when the glyph (or the
/// end) was clipped at the right edge.
pub(super) fn caret_col(view: &CompositionView<'_>, cells: &[PreeditCell]) -> Option<u16> {
    if is_converting(view) {
        return None;
    }
    let mut wchar = 0usize;
    for (i, ch) in view.text.chars().enumerate() {
        let end = wchar + ch.len_utf16();
        if view.cursor_wchar <= wchar {
            return cells.get(i).map(|c| c.col);
        }
        if view.cursor_wchar < end {
            return cells.get(i).map(|c| c.col + c.span);
        }
        wchar = end;
    }
    if cells.len() == view.text.chars().count() {
        cells.last().map(|c| c.col + c.span)
    } else {
        None
    }
}

/// The dashes of a dotted underline over `left..right` (DIPs): dashes
/// `2 * thickness` long separated by equal gaps, phased from
/// `phase_origin` (the preedit's left edge) so neighbouring glyphs
/// continue one pattern. Ends are snapped to physical pixels; empty
/// pieces are dropped.
pub(super) fn dotted_segments(
    left: f32,
    right: f32,
    thickness: f32,
    phase_origin: f32,
    dpi_scale: f32,
) -> Vec<(f32, f32)> {
    let dash = thickness * 2.0;
    let period = dash * 2.0;
    let mut out = Vec::new();
    if right <= left || period <= 0.0 {
        return out;
    }
    let dpi = dpi_scale.max(0.1);
    let snap = |x: f32| (x * dpi).round() / dpi;
    let mut start = phase_origin + ((left - phase_origin) / period).floor() * period;
    while start < right {
        let (l, r) = (snap(start.max(left)), snap((start + dash).min(right)));
        if r > l {
            out.push((l, r));
        }
        start += period;
    }
    out
}

/// The caret line's width in physical pixels.
const CARET_WIDTH_PX: f32 = 2.0;

impl GridPainter {
    /// Paint the IME composition preedit at `(view.col, view.row)` on top
    /// of the already-drawn grid, with cell (0, 0) at `origin`. `cols` is
    /// the terminal grid width in cells — the overlay is clipped there
    /// (wrapping a long preedit is out of scope). Geometry comes from the
    /// pure `layout_preedit` / `underline_x_range` / `dotted_segments` /
    /// `caret_col`; colours from the theme (spec §1).
    ///
    /// Called by `paint()` inline, inside the same frame as the grid, so
    /// the overlay lands in the SAME back buffer as the fresh frame
    /// content. A separate begin/end/present pass would target the other
    /// back buffer under `DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL`
    /// (`BufferCount: 2`, see `crates/noriba-render/src/swapchain.rs`),
    /// which still holds stale N-1 frame content — the overlay would
    /// then paint on top of that stale grid, causing visual corruption.
    pub(super) fn paint_composition_overlay(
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
        let thickness = (ch * 0.08).clamp(1.0, 2.0);
        let top = origin.1 + view.row as f32 * ch;
        let bottom = top + ch;
        let preedit_left = origin.0 + view.col as f32 * cw;
        let cells = layout_preedit(view, cols);
        for cell in &cells {
            let rect = Bounds {
                left: origin.0 + cell.col as f32 * cw,
                top,
                right: origin.0 + (cell.col as f32 + cell.span as f32) * cw,
                bottom,
            };
            let (bg, fg) = match cell.style {
                OverlayStyle::TargetConverted => {
                    (self.composition_target_bg, self.composition_target_fg)
                }
                OverlayStyle::Hint => (self.default_bg, self.hint),
                OverlayStyle::Input | OverlayStyle::Unknown => (self.default_bg, self.default_fg),
            };
            canvas.fill_rect(rect, bg);
            self.draw_glyph(
                canvas,
                cell.ch.encode_utf8(&mut [0u8; 4]),
                rect.left,
                rect.top,
                fg,
                cell.span,
            );
            let underline = |left: f32, right: f32| Bounds {
                left,
                top: bottom - thickness,
                right,
                bottom,
            };
            match cell.underline {
                UnderlineKind::None => {}
                UnderlineKind::Solid => {
                    let (left, right) = underline_x_range(
                        rect.left,
                        rect.right,
                        cell.gap_left,
                        cell.gap_right,
                        self.dpi_scale,
                    );
                    canvas.fill_rect(underline(left, right), self.default_fg);
                }
                UnderlineKind::Dotted => {
                    for (left, right) in dotted_segments(
                        rect.left,
                        rect.right,
                        thickness,
                        preedit_left,
                        self.dpi_scale,
                    ) {
                        canvas.fill_rect(underline(left, right), self.default_fg);
                    }
                }
            }
        }
        if let Some(col) = caret_col(view, &cells) {
            let width = CARET_WIDTH_PX / self.dpi_scale;
            let x = origin.0 + col as f32 * cw;
            let grid_right = origin.0 + cols as f32 * cw;
            // Clamp first, then stay on whole physical pixels: the lowest
            // pixel-aligned left at or right of the grid's left edge and the
            // highest whose right end still fits inside the grid.
            let dpi = self.dpi_scale.max(0.1);
            let lo = (origin.0 * dpi).ceil() / dpi;
            let hi = (((grid_right - width) * dpi).floor() / dpi).max(lo);
            let left = snap_to_pixel(x - width / 2.0, self.dpi_scale).clamp(lo, hi);
            canvas.fill_rect(
                Bounds {
                    left,
                    top,
                    right: left + width,
                    bottom,
                },
                self.default_fg,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view<'a>(text: &'a str, attrs: &'a [u8], clauses: &'a [u32]) -> CompositionView<'a> {
        CompositionView {
            text,
            attrs,
            clauses,
            cursor_wchar: 0,
            col: 0,
            row: 0,
        }
    }

    use UnderlineKind::{Dotted, None as NoLine, Solid};

    /// `(col, span, underline, gap_left, gap_right)` per glyph.
    fn shape(cells: &[PreeditCell]) -> Vec<(u16, u16, UnderlineKind, bool, bool)> {
        cells
            .iter()
            .map(|c| (c.col, c.span, c.underline, c.gap_left, c.gap_right))
            .collect()
    }

    fn view_at<'a>(text: &'a str, attrs: &'a [u8], cursor_wchar: usize) -> CompositionView<'a> {
        CompositionView {
            cursor_wchar,
            ..view(text, attrs, &[])
        }
    }

    #[test]
    fn boundaries_are_in_utf16_units_across_surrogate_pairs() {
        // Converting (the last glyph is the target). "𩸽" is 2 wchars; the
        // clause boundary at 2 sits after it.
        let cells = layout_preedit(&view("𩸽定変", &[0, 0, 0, 1], &[0, 2, 3, 4]), 20);
        assert_eq!(
            shape(&cells),
            vec![
                (0, 2, Solid, false, true),
                (2, 2, Solid, true, true),
                (4, 2, NoLine, true, false),
            ]
        );
        // A boundary inside a surrogate pair (1) matches no glyph edge.
        let cells = layout_preedit(&view("𩸽定変", &[0, 0, 0, 1], &[0, 1, 3, 4]), 20);
        assert_eq!(
            shape(&cells),
            vec![
                (0, 2, Solid, false, false),
                (2, 2, Solid, false, true),
                (4, 2, NoLine, true, false),
            ]
        );
    }

    #[test]
    fn layout_starts_at_the_view_col_and_clips_at_cols() {
        let mut v = view("変換候補", &[0, 0, 0, 0], &[]);
        v.col = 8;
        let cells = layout_preedit(&v, 10);
        assert_eq!(shape(&cells), vec![(8, 2, Dotted, false, false)]);
    }

    #[test]
    fn input_mode_dots_every_non_hint_glyph_and_nothing_gaps() {
        // Typing (no target clause): attrs all 0, with or without clauses.
        for clauses in [&[][..], &[0, 2, 4][..]] {
            let v = view("きょうは", &[0, 0, 0, 0], clauses);
            assert!(!is_converting(&v));
            assert_eq!(
                shape(&layout_preedit(&v, 20)),
                vec![
                    (0, 2, Dotted, false, false),
                    (2, 2, Dotted, false, false),
                    (4, 2, Dotted, false, false),
                    (6, 2, Dotted, false, false),
                ]
            );
        }
    }

    #[test]
    fn converting_paints_the_target_bare_and_solid_underlines_the_rest_with_clause_gaps() {
        // ATOK shape: the converted clauses arrive as attr 0.
        let v = view("今日はいい天気", &[0, 0, 0, 1, 1, 1, 1], &[0, 3, 7]);
        assert!(is_converting(&v));
        let cells = layout_preedit(&v, 40);
        assert_eq!(
            shape(&cells),
            vec![
                (0, 2, Solid, false, false),
                (2, 2, Solid, false, false),
                (4, 2, Solid, false, true),
                (6, 2, NoLine, true, false),
                (8, 2, NoLine, false, false),
                (10, 2, NoLine, false, false),
                (12, 2, NoLine, false, false),
            ]
        );
        assert_eq!(cells[3].style, OverlayStyle::TargetConverted);
    }

    #[test]
    fn ms_ime_converted_clauses_are_solid_too() {
        // MS-IME shape: target "変換" (1), converted "候補" (2), [0, 2, 4].
        let cells = layout_preedit(&view("変換候補", &[1, 1, 2, 2], &[0, 2, 4]), 20);
        assert_eq!(
            shape(&cells),
            vec![
                (0, 2, NoLine, false, false),
                (2, 2, NoLine, false, true),
                (4, 2, Solid, true, false),
                (6, 2, Solid, false, false),
            ]
        );
    }

    #[test]
    fn converting_without_clauses_still_gaps_where_the_style_changes() {
        let cells = layout_preedit(&view("変換候補", &[0, 1, 1, 0], &[]), 20);
        assert_eq!(
            shape(&cells),
            vec![
                (0, 2, Solid, false, true),
                (2, 2, NoLine, true, false),
                (4, 2, NoLine, false, true),
                (6, 2, Solid, true, false),
            ]
        );
    }

    #[test]
    fn other_attrs_follow_the_mode() {
        // 2 / 4 / 5 are dotted while typing and solid while converting.
        let typing = layout_preedit(&view("abc", &[2, 4, 5], &[]), 20);
        assert!(typing.iter().all(|c| c.underline == Dotted));
        let converting = layout_preedit(&view("abcd", &[1, 2, 4, 5], &[]), 20);
        assert!(converting[1..].iter().all(|c| c.underline == Solid));
    }

    #[test]
    fn the_atok_hint_is_never_underlined() {
        let cells = layout_preedit(&view("I《私》", &[1, 3, 3, 3], &[0, 1, 4]), 20);
        assert!(cells.iter().all(|c| c.underline == NoLine));
        assert_eq!(cells[1].style, OverlayStyle::Hint);
    }

    #[test]
    fn missing_attrs_are_dotted_while_typing() {
        let cells = layout_preedit(&view("ab", &[0], &[]), 20);
        assert_eq!(cells[1].style, OverlayStyle::Unknown);
        assert_eq!(cells[1].underline, Dotted);
    }

    #[test]
    fn caret_sits_on_the_left_edge_of_the_glyph_it_points_at() {
        // "きょうは": each glyph is 2 cells, cursor in UTF-16 units.
        for (cursor, col) in [(0, 0), (1, 2), (2, 4), (4, 8), (9, 8)] {
            let v = view_at("きょうは", &[0, 0, 0, 0], cursor);
            let cells = layout_preedit(&v, 20);
            assert_eq!(caret_col(&v, &cells), Some(col), "cursor {cursor}");
        }
        // Anchored away from column 0.
        let mut v = view_at("ab", &[0, 0], 1);
        v.col = 5;
        assert_eq!(caret_col(&v, &layout_preedit(&v, 20)), Some(6));
    }

    #[test]
    fn a_caret_inside_a_surrogate_pair_moves_to_that_glyphs_right_edge() {
        // "𩸽定": 𩸽 is 2 UTF-16 units and 2 cells.
        let v = view_at("𩸽定", &[0, 0, 0], 1);
        assert_eq!(caret_col(&v, &layout_preedit(&v, 20)), Some(2));
        let v = view_at("𩸽定", &[0, 0, 0], 2);
        assert_eq!(caret_col(&v, &layout_preedit(&v, 20)), Some(2));
    }

    #[test]
    fn caret_is_not_drawn_while_converting() {
        let v = view_at("変換", &[1, 1], 2);
        assert_eq!(caret_col(&v, &layout_preedit(&v, 20)), None);
    }

    #[test]
    fn caret_is_hidden_when_its_glyph_was_clipped() {
        // cols 4: only the first two glyphs fit.
        let v = view_at("きょうは", &[0, 0, 0, 0], 3);
        assert_eq!(caret_col(&v, &layout_preedit(&v, 4)), None);
        let v = view_at("きょうは", &[0, 0, 0, 0], 4);
        assert_eq!(caret_col(&v, &layout_preedit(&v, 4)), None);
        // Pointing at the first clipped glyph hides it too (its left edge
        // is the grid edge, but the glyph is not shown) …
        let v = view_at("きょうは", &[0, 0, 0, 0], 2);
        assert_eq!(caret_col(&v, &layout_preedit(&v, 4)), None);
        // … while a glyph that still fits keeps its caret.
        let v = view_at("きょうは", &[0, 0, 0, 0], 1);
        assert_eq!(caret_col(&v, &layout_preedit(&v, 4)), Some(2));
    }

    #[test]
    fn dotted_segments_follow_one_phase_across_glyphs() {
        // thickness 1 → dash 2, period 4, phase from the preedit start (0).
        assert_eq!(
            dotted_segments(0.0, 12.0, 1.0, 0.0, 1.0),
            vec![(0.0, 2.0), (4.0, 6.0), (8.0, 10.0)]
        );
        assert_eq!(
            dotted_segments(12.0, 24.0, 1.0, 0.0, 1.0),
            vec![(12.0, 14.0), (16.0, 18.0), (20.0, 22.0)]
        );
        // A dash cut by the glyph edge continues in the next glyph.
        assert_eq!(
            dotted_segments(0.0, 5.0, 1.0, 0.0, 1.0),
            vec![(0.0, 2.0), (4.0, 5.0)]
        );
        assert_eq!(
            dotted_segments(5.0, 9.0, 1.0, 0.0, 1.0),
            vec![(5.0, 6.0), (8.0, 9.0)]
        );
    }

    #[test]
    fn dotted_segment_ends_sit_on_physical_pixels() {
        let segs = dotted_segments(0.3, 9.0, 1.0, 0.3, 2.0);
        assert_eq!(segs, vec![(0.5, 2.5), (4.5, 6.5), (8.5, 9.0)]);
        for (l, r) in segs {
            assert_eq!((l * 2.0).fract(), 0.0);
            assert_eq!((r * 2.0).fract(), 0.0);
        }
        assert!(dotted_segments(4.0, 4.0, 1.0, 0.0, 1.0).is_empty());
    }

    #[test]
    fn underline_range_is_untouched_without_gaps() {
        assert_eq!(
            underline_x_range(12.0, 18.0, false, false, 1.0),
            (12.0, 18.0)
        );
        assert_eq!(
            underline_x_range(12.3, 18.7, false, false, 1.5),
            (12.3, 18.7)
        );
    }

    #[test]
    fn underline_gap_ends_snap_to_physical_pixels() {
        // 1x: a boundary on a whole pixel leaves exactly one dark pixel.
        assert_eq!(
            underline_x_range(12.0, 18.0, true, false, 1.0),
            (13.0, 18.0)
        );
        assert_eq!(
            underline_x_range(12.0, 18.0, false, true, 1.0),
            (12.0, 18.0)
        );
        // 2x (Retina): both ends move one physical pixel = 1 DIP gap.
        assert_eq!(underline_x_range(12.0, 18.0, true, true, 2.0), (12.5, 17.5));
    }

    #[test]
    fn a_gap_at_a_fractional_boundary_is_at_least_one_physical_pixel() {
        for scale in [1.0f32, 1.25, 1.5, 2.0] {
            let boundary = 8.43;
            let (_, prev_right) = underline_x_range(0.0, boundary, false, true, scale);
            let (next_left, _) = underline_x_range(boundary, 20.0, true, false, scale);
            let gap_px = (next_left - prev_right) * scale;
            assert!(gap_px >= 1.0 - 1e-4, "scale {scale}: gap {gap_px}px");
            assert!(
                gap_px <= 2.0 * scale + 1e-4,
                "scale {scale}: gap {gap_px}px"
            );
        }
    }

    #[test]
    fn a_cell_narrower_than_both_insets_collapses_instead_of_inverting() {
        let (l, r) = underline_x_range(0.0, 1.0, true, true, 1.0);
        assert!(r >= l);
    }
}

/// `RecordingCanvas` + `FakeFontLoader` op-stream tests of the overlay,
/// on every target. FakeFontLoader size 10 → cell (6.0, 12.5), so the
/// underline is 1.0 DIP thick and each kanji / kana is 12 DIP wide.
#[cfg(test)]
mod paint_tests {
    use noriba_config::{FontConfig, ThemeConfig};
    use noriba_terminal::Row;

    use super::*;
    use crate::grid::{GridPainter, composition_target_colors};
    use crate::{Bounds, Color, DrawCmd, FakeFontLoader, RecordingCanvas};

    fn painter(fonts: &FakeFontLoader, theme: &ThemeConfig) -> GridPainter {
        let font = FontConfig {
            family: "Fake Mono".into(),
            size: 10.0,
        };
        GridPainter::new(fonts, &font, theme, 1.0).expect("GridPainter::new")
    }

    fn rgb(c: noriba_config::RgbColor) -> Color {
        Color::from_rgb8(c.0, c.1, c.2)
    }

    fn paint(p: &mut GridPainter, cols: u16, view: CompositionView<'_>) -> RecordingCanvas {
        let row = Row::blank(cols);
        let mut c = RecordingCanvas::new(1.0);
        p.paint(
            &mut c,
            (0.0, 0.0),
            &[&row],
            cols,
            1,
            None,
            true,
            &[],
            Some(view),
            &[],
        );
        c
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

    fn texts(c: &RecordingCanvas) -> Vec<(String, Color)> {
        c.cmds
            .iter()
            .filter_map(|cmd| match cmd {
                DrawCmd::Text { text, color, .. } => Some((text.clone(), *color)),
                _ => None,
            })
            .collect()
    }

    fn v<'a>(
        text: &'a str,
        attrs: &'a [u8],
        clauses: &'a [u32],
        cursor: usize,
    ) -> CompositionView<'a> {
        CompositionView {
            text,
            attrs,
            clauses,
            cursor_wchar: cursor,
            col: 0,
            row: 0,
        }
    }

    const T: f32 = 1.0; // (12.5 * 0.08).clamp(1.0, 2.0)

    #[test]
    fn typing_dots_the_preedit_and_draws_the_caret() {
        let fonts = FakeFontLoader::new();
        let theme = ThemeConfig::default();
        let mut p = painter(&fonts, &theme);
        let c = paint(&mut p, 10, v("かな", &[0, 0], &[], 1));
        let (bg, fg) = (rgb(theme.default_bg), rgb(theme.default_fg));
        let ul = |l: f32, r: f32| (Bounds::new(l, 12.5 - T, r, 12.5), fg);
        assert_eq!(
            fills(&c),
            vec![
                (Bounds::new(0.0, 0.0, 60.0, 12.5), bg),
                (Bounds::new(0.0, 0.0, 12.0, 12.5), bg),
                ul(0.0, 2.0),
                ul(4.0, 6.0),
                ul(8.0, 10.0),
                (Bounds::new(12.0, 0.0, 24.0, 12.5), bg),
                ul(12.0, 14.0),
                ul(16.0, 18.0),
                ul(20.0, 22.0),
                // Caret: 2 physical px centred on x = 12.
                (Bounds::new(11.0, 0.0, 13.0, 12.5), fg),
            ]
        );
        assert!(texts(&c).iter().all(|(_, color)| *color == fg));
    }

    #[test]
    fn the_caret_stays_on_the_pixel_grid_and_inside_a_fractional_grid() {
        let fonts = FakeFontLoader::new();
        let theme = ThemeConfig::default();
        let mut p = painter(&fonts, &theme);
        let dpi = 1.5_f32;
        p.set_dpi(dpi);
        let origin = (0.3_f32, 0.0_f32);
        let fg = rgb(theme.default_fg);
        let cols = 2u16;
        let grid_right = origin.0 + cols as f32 * 6.0;
        // Caret at column 0 (cursor before "あ") and at the grid's right
        // edge (cursor after it, column 2 == cols).
        for cursor in [0usize, 1] {
            let row = Row::blank(cols);
            let mut c = RecordingCanvas::new(dpi);
            p.paint(
                &mut c,
                origin,
                &[&row],
                cols,
                1,
                None,
                true,
                &[],
                Some(v("あ", &[0], &[], cursor)),
                &[],
            );
            let (caret, color) = *fills(&c).last().expect("a caret fill");
            assert_eq!(color, fg);
            let left_px = caret.left * dpi;
            assert!(
                (left_px - left_px.round()).abs() < 1e-3,
                "cursor {cursor}: caret left {} is {left_px} px, off the pixel grid",
                caret.left
            );
            assert!(
                caret.left >= origin.0 - 1e-4,
                "cursor {cursor}: left of the grid"
            );
            assert!(
                caret.right <= grid_right + 1e-4,
                "cursor {cursor}: right of the grid"
            );
        }
    }

    #[test]
    fn converting_fills_the_target_blue_and_solid_underlines_the_rest() {
        let fonts = FakeFontLoader::new();
        let theme = ThemeConfig::default();
        let mut p = painter(&fonts, &theme);
        // MS-IME shape: target "変換", converted "候補", clauses [0, 2, 4].
        let c = paint(&mut p, 10, v("変換候補", &[1, 1, 2, 2], &[0, 2, 4], 2));
        let (bg, fg) = (rgb(theme.default_bg), rgb(theme.default_fg));
        let (fill, text) = composition_target_colors(&theme);
        assert_eq!(
            fills(&c),
            vec![
                (Bounds::new(0.0, 0.0, 60.0, 12.5), bg),
                (Bounds::new(0.0, 0.0, 12.0, 12.5), fill),
                (Bounds::new(12.0, 0.0, 24.0, 12.5), fill),
                (Bounds::new(24.0, 0.0, 36.0, 12.5), bg),
                // The next clause starts one physical pixel late: gap [24, 25).
                (Bounds::new(25.0, 12.5 - T, 36.0, 12.5), fg),
                (Bounds::new(36.0, 0.0, 48.0, 12.5), bg),
                (Bounds::new(36.0, 12.5 - T, 48.0, 12.5), fg),
            ]
        );
        assert_eq!(
            texts(&c),
            vec![
                ("変".into(), text),
                ("換".into(), text),
                ("候".into(), fg),
                ("補".into(), fg),
            ]
        );
    }

    #[test]
    fn the_atok_hint_stays_dimmed_and_nothing_is_underlined() {
        let fonts = FakeFontLoader::new();
        let theme = ThemeConfig::default();
        let mut p = painter(&fonts, &theme);
        let c = paint(&mut p, 10, v("I《私》", &[1, 3, 3, 3], &[0, 1, 4], 0));
        let fg = rgb(theme.default_fg);
        assert!(
            fills(&c).iter().all(|(_, color)| *color != fg),
            "no underline and no caret while converting"
        );
        let hint_glyphs = texts(&c).iter().filter(|(_, color)| color.a == 0.5).count();
        assert_eq!(hint_glyphs, 3, "《 私 》 stay dimmed");
    }

    #[test]
    fn caret_at_the_right_edge_stays_inside_the_grid() {
        let fonts = FakeFontLoader::new();
        let theme = ThemeConfig::default();
        let mut p = painter(&fonts, &theme);
        // 2 cols, "か" fills them, cursor at the end → x = 12 = grid edge.
        let c = paint(&mut p, 2, v("か", &[0], &[], 1));
        let fg = rgb(theme.default_fg);
        assert_eq!(
            fills(&c).last(),
            Some(&(Bounds::new(10.0, 0.0, 12.0, 12.5), fg))
        );
    }

    #[test]
    fn a_scheme_change_recomputes_the_target_clause_colours() {
        let fonts = FakeFontLoader::new();
        let mut p = painter(&fonts, &ThemeConfig::default());
        let campbell = noriba_config::find_color_scheme("campbell")
            .expect("campbell")
            .to_theme_config();
        let font = FontConfig {
            family: "Fake Mono".into(),
            size: 10.0,
        };
        p.update_appearance(&fonts, &font, &campbell)
            .expect("update_appearance");
        let c = paint(&mut p, 10, v("変換", &[1, 1], &[], 2));
        assert_eq!(
            fills(&c)[1],
            (
                Bounds::new(0.0, 0.0, 12.0, 12.5),
                Color::from_rgb8(40, 96, 230)
            )
        );
        assert_eq!(texts(&c)[0].1, Color::from_rgb8(255, 255, 255));
    }
}
