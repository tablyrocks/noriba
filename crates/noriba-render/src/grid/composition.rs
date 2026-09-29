//! IME preedit overlay geometry (v0.5.0-mac.4 F1). Pure: turns a
//! `CompositionView` into per-glyph cells and underline x ranges, so the
//! clause-gap rule is unit-testable without a canvas. The painter
//! (`GridPainter::paint_composition_overlay`) only turns the result into
//! `fill_rect` / `draw_text` ops.

use noriba_terminal::char_cell_width;

use super::{OverlayStyle, overlay_style};

/// Everything `GridPainter::paint` needs to draw an active IME preedit.
///
/// `attrs` has one byte per UTF-16 code unit of `text` (IMM32
/// `GCS_COMPATTR` layout). `clauses` is either empty (no clause
/// information → the pre-mac.4 look) or a `[0, …, len]` table of UTF-16
/// clause offsets (IMM32 `GCS_COMPCLAUSE` layout, already validated by
/// the GUI layer). `(col, row)` is the anchor cell — the terminal
/// cursor — and is independent of the blink-gated cursor so the preedit
/// stays visible during the blink-off phase. `cursor_wchar` is the caret
/// inside the preedit; it is carried but not drawn (a caret indicator
/// inside the preedit is still out of scope).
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

/// One preedit glyph as laid out on the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PreeditCell {
    pub ch: char,
    /// Grid column of the glyph's left edge.
    pub col: u16,
    /// Cells the glyph covers (`char_cell_width`).
    pub span: u16,
    pub style: OverlayStyle,
    pub underline: bool,
    /// The glyph starts a clause / attr run (not at the preedit start).
    pub gap_left: bool,
    /// The glyph ends a clause / attr run (not at the preedit end).
    pub gap_right: bool,
}

/// Lay the preedit out from `view.col`, stopping at the first glyph that
/// would start at or past `cols`.
///
/// Without clauses the flags reproduce the pre-mac.4 overlay exactly:
/// only Input / Unknown are underlined and nothing gaps. With clauses
/// (option A) every non-Hint glyph is underlined — the target clause
/// keeps its highlight background AND gets the same thin underline — and
/// an underline end gaps where a clause starts or the attr style changes.
pub(super) fn layout_preedit(view: &CompositionView<'_>, cols: u16) -> Vec<PreeditCell> {
    let segmented = !view.clauses.is_empty();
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
            OverlayStyle::Input | OverlayStyle::Unknown => true,
            OverlayStyle::TargetConverted => segmented,
            OverlayStyle::Hint => false,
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
    if segmented {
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

    /// `(col, span, underline, gap_left, gap_right)` per glyph.
    fn shape(cells: &[PreeditCell]) -> Vec<(u16, u16, bool, bool, bool)> {
        cells
            .iter()
            .map(|c| (c.col, c.span, c.underline, c.gap_left, c.gap_right))
            .collect()
    }

    #[test]
    fn without_clauses_only_input_and_unknown_are_underlined_and_nothing_gaps() {
        let cells = layout_preedit(&view("変換候補", &[0, 1, 2, 3], &[]), 20);
        assert_eq!(
            shape(&cells),
            vec![
                (0, 2, true, false, false),
                (2, 2, false, false, false),
                (4, 2, true, false, false),
                (6, 2, false, false, false),
            ]
        );
        assert_eq!(cells[1].style, OverlayStyle::TargetConverted);
        assert_eq!(cells[3].style, OverlayStyle::Hint);
    }

    #[test]
    fn with_clauses_the_target_is_underlined_and_boundaries_gap() {
        // MS-IME shape: target clause "変換" (attr 1), converted clause
        // "候補" (attr 2), table [0, 2, 4].
        let cells = layout_preedit(&view("変換候補", &[1, 1, 2, 2], &[0, 2, 4]), 20);
        assert_eq!(
            shape(&cells),
            vec![
                (0, 2, true, false, false),
                (2, 2, true, false, true),
                (4, 2, true, true, false),
                (6, 2, true, false, false),
            ]
        );
    }

    #[test]
    fn with_clauses_an_attr_run_change_also_gaps() {
        // One clause, but the style changes mid-way: segmentation is by
        // attr run AND clause boundary.
        let cells = layout_preedit(&view("abcd", &[0, 0, 2, 2], &[0, 4]), 20);
        assert_eq!(
            shape(&cells),
            vec![
                (0, 1, true, false, false),
                (1, 1, true, false, true),
                (2, 1, true, true, false),
                (3, 1, true, false, false),
            ]
        );
    }

    #[test]
    fn boundaries_are_in_utf16_units_across_surrogate_pairs() {
        // "𩸽" is 2 wchars; the clause boundary at 2 sits after it.
        let cells = layout_preedit(&view("𩸽定", &[0, 0, 0], &[0, 2, 3]), 20);
        assert_eq!(
            shape(&cells),
            vec![(0, 2, true, false, true), (2, 2, true, true, false)]
        );
        // A boundary inside a surrogate pair matches no glyph edge.
        let cells = layout_preedit(&view("𩸽", &[0, 0], &[0, 1, 2]), 20);
        assert_eq!(shape(&cells), vec![(0, 2, true, false, false)]);
    }

    #[test]
    fn hint_is_never_underlined_even_with_clauses() {
        // ATOK inline hint "I《私》" = [1, 3, 3, 3].
        let cells = layout_preedit(&view("I《私》", &[1, 3, 3, 3], &[0, 1, 4]), 20);
        assert!(cells[0].underline);
        assert!(cells[1..].iter().all(|c| !c.underline));
        assert_eq!(cells[1].style, OverlayStyle::Hint);
    }

    #[test]
    fn layout_starts_at_the_view_col_and_clips_at_cols() {
        let mut v = view("変換候補", &[0, 0, 0, 0], &[]);
        v.col = 8;
        let cells = layout_preedit(&v, 10);
        assert_eq!(shape(&cells), vec![(8, 2, true, false, false)]);
    }

    #[test]
    fn missing_attrs_fall_back_to_unknown() {
        let cells = layout_preedit(&view("ab", &[0], &[]), 20);
        assert_eq!(cells[1].style, OverlayStyle::Unknown);
        assert!(cells[1].underline);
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
