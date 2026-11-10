//! Conversion between `noriba_terminal::Row` and the wire row, plus row diffs.

use std::sync::Arc;

use noriba_terminal::{Attributes, Cell, Color, CursorStyle, Row};

use super::wire::{WireCell, WireColor, WireRow};

fn color_to_wire(c: Color) -> WireColor {
    match c {
        Color::Default => WireColor::Default,
        Color::Indexed(i) => WireColor::Indexed(i),
        Color::Rgb(r, g, b) => WireColor::Rgb(r, g, b),
    }
}

fn color_from_wire(c: WireColor) -> Color {
    match c {
        WireColor::Default => Color::Default,
        WireColor::Indexed(i) => Color::Indexed(i),
        WireColor::Rgb(r, g, b) => Color::Rgb(r, g, b),
    }
}

fn attrs_to_wire(a: Attributes) -> u8 {
    u8::from(a.bold)
        | (u8::from(a.italic) << 1)
        | (u8::from(a.underline) << 2)
        | (u8::from(a.reverse) << 3)
}

fn attrs_from_wire(b: u8) -> Attributes {
    Attributes {
        bold: b & 1 != 0,
        italic: b & 2 != 0,
        underline: b & 4 != 0,
        reverse: b & 8 != 0,
    }
}

pub fn cursor_style_to_wire(s: CursorStyle) -> u8 {
    match s {
        CursorStyle::Block => 0,
        CursorStyle::Underscore => 1,
        CursorStyle::Bar => 2,
    }
}

/// Unknown values fall back to a block cursor.
pub fn cursor_style_from_wire(b: u8) -> CursorStyle {
    match b {
        1 => CursorStyle::Underscore,
        2 => CursorStyle::Bar,
        _ => CursorStyle::Block,
    }
}

pub fn wire_row(row: &Row) -> WireRow {
    WireRow {
        cells: row
            .cells
            .iter()
            .map(|c| WireCell {
                text: match &c.text {
                    Some(t) => t.to_string(),
                    None => c.ch.to_string(),
                },
                fg: color_to_wire(c.fg),
                bg: color_to_wire(c.bg),
                attrs: attrs_to_wire(c.attrs),
            })
            .collect(),
        wrapped: row.wrapped,
    }
}

/// Widest / tallest screen a peer may describe; a frame beyond it is refused.
pub const MAX_MIRROR_COLS: u16 = 1000;
pub const MAX_MIRROR_LINES: u16 = 1000;
/// Most cells a peer's screen may hold (cols x lines), so one frame cannot make
/// the viewer allocate a 1000 x 1000 grid.
pub const MAX_MIRROR_CELLS: usize = 250_000;
/// Longest grapheme cluster text kept for one cell.
pub const MAX_CLUSTER_CHARS: usize = 32;

/// Cell text comes from the network: control characters are dropped (no escape
/// sequence can ride a cell), the cluster is capped and an empty result is a space.
pub fn row_from_wire(w: &WireRow) -> Row {
    Row {
        cells: w
            .cells
            .iter()
            .map(|c| {
                let text: String = c
                    .text
                    .chars()
                    .filter(|ch| !ch.is_control())
                    .take(MAX_CLUSTER_CHARS)
                    .collect();
                let ch = text.chars().next().unwrap_or(' ');
                let multi = text.chars().nth(1).is_some();
                Cell {
                    ch,
                    text: multi.then(|| Arc::from(text.as_str())),
                    fg: color_from_wire(c.fg),
                    bg: color_from_wire(c.bg),
                    attrs: attrs_from_wire(c.attrs),
                    link: None,
                }
            })
            .collect(),
        wrapped: w.wrapped,
        // The wire carries no line fill; it is a reflow-only hint.
        fill_bg: Color::Default,
    }
}

/// Rows of `next` that differ from `prev`; every row when the lengths differ.
pub fn diff_rows(prev: &[Row], next: &[Row]) -> Vec<(u16, WireRow)> {
    let same_len = prev.len() == next.len();
    next.iter()
        .enumerate()
        .filter(|(i, r)| !same_len || prev[*i] != **r)
        .map(|(i, r)| (i as u16, wire_row(r)))
        .collect()
}

/// Apply a `Screen` frame's rows to `target`, rebuilding it first when `full` or the
/// dimensions changed. Row indexes at or beyond `lines` are ignored and every applied
/// row is normalised to exactly `cols` cells. Answers `false`, leaving `target`
/// untouched, when the dimensions are zero or beyond `MAX_MIRROR_COLS` / `MAX_MIRROR_LINES`
/// / `MAX_MIRROR_CELLS`.
pub fn apply_screen(
    target: &mut Vec<Row>,
    cols: u16,
    lines: u16,
    full: bool,
    rows: &[(u16, WireRow)],
) -> bool {
    if cols == 0
        || lines == 0
        || cols > MAX_MIRROR_COLS
        || lines > MAX_MIRROR_LINES
        || cols as usize * lines as usize > MAX_MIRROR_CELLS
    {
        return false;
    }
    let lines = lines as usize;
    if full || target.len() != lines || target.iter().any(|r| r.cells.len() != cols as usize) {
        *target = (0..lines).map(|_| Row::blank(cols)).collect();
    }
    for (i, w) in rows {
        if let Some(slot) = target.get_mut(*i as usize) {
            let mut row = row_from_wire(w);
            row.cells.resize(cols as usize, Cell::default());
            *slot = row;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row_of(s: &str, cols: u16) -> Row {
        let mut r = Row::blank(cols);
        for (i, ch) in s.chars().enumerate() {
            r.cells[i] = Cell::new(ch);
        }
        r
    }

    #[test]
    fn rows_round_trip_with_clusters_wide_glyphs_colours_and_attrs() {
        let mut row = Row::blank(8);
        row.cells[0] = Cell {
            ch: '\u{1F468}',
            text: Some(Arc::from("\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}")),
            ..Cell::default()
        };
        // Wide glyph: leading cell plus a blank continuation cell.
        row.cells[1] = Cell::new('\u{5168}');
        row.cells[2] = Cell::new(' ');
        row.cells[3] = Cell {
            ch: 'x',
            fg: Color::Rgb(1, 2, 3),
            bg: Color::Indexed(9),
            attrs: Attributes {
                bold: true,
                reverse: true,
                ..Attributes::default()
            },
            ..Cell::default()
        };
        row.wrapped = true;
        let wire = wire_row(&row);
        assert_eq!(wire.cells[3].attrs, 0b1001);
        assert_eq!(row_from_wire(&wire), row);
    }

    #[test]
    fn cursor_style_helpers_round_trip_and_default_to_block() {
        for s in [
            CursorStyle::Block,
            CursorStyle::Underscore,
            CursorStyle::Bar,
        ] {
            assert_eq!(cursor_style_from_wire(cursor_style_to_wire(s)), s);
        }
        assert_eq!(cursor_style_from_wire(77), CursorStyle::Block);
    }

    #[test]
    fn diff_rows_lists_only_changed_rows_and_is_empty_when_equal() {
        let prev = vec![row_of("a", 4), row_of("b", 4), row_of("c", 4)];
        assert!(diff_rows(&prev, &prev.clone()).is_empty());
        let mut next = prev.clone();
        next[1] = row_of("z", 4);
        let d = diff_rows(&prev, &next);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].0, 1);
        assert_eq!(row_from_wire(&d[0].1), next[1]);
        assert_eq!(diff_rows(&prev[..2], &next).len(), 3);
    }

    #[test]
    fn apply_diff_replaces_everything_when_the_size_changes() {
        let mut target = vec![row_of("old", 4); 2];
        let new_row = row_of("n", 6);
        apply_screen(&mut target, 6, 3, false, &[(1, wire_row(&new_row))]);
        assert_eq!(target.len(), 3);
        assert_eq!(target[0], Row::blank(6));
        assert_eq!(target[1], new_row);
        assert_eq!(target[2], Row::blank(6));
        // `full` also rebuilds even with matching dimensions.
        apply_screen(&mut target, 6, 3, true, &[]);
        assert_eq!(target[1], Row::blank(6));
    }

    fn wire_of(n: usize) -> WireRow {
        WireRow {
            cells: (0..n)
                .map(|_| WireCell {
                    text: "x".into(),
                    fg: WireColor::Default,
                    bg: WireColor::Default,
                    attrs: 0,
                })
                .collect(),
            wrapped: false,
        }
    }

    #[test]
    fn apply_screen_refuses_absurd_dimensions() {
        let before = vec![row_of("keep", 4); 2];
        for (cols, lines) in [
            (MAX_MIRROR_COLS + 1, 2),
            (4, MAX_MIRROR_LINES + 1),
            (0, 2),
            (4, 0),
        ] {
            let mut target = before.clone();
            assert!(!apply_screen(&mut target, cols, lines, true, &[]));
            assert_eq!(target, before);
        }
        let mut target = Vec::new();
        assert!(apply_screen(&mut target, MAX_MIRROR_COLS, 1, true, &[]));
    }

    #[test]
    fn apply_screen_refuses_a_grid_over_the_cell_cap() {
        let before = vec![row_of("keep", 4); 2];
        let mut target = before.clone();
        assert!(!apply_screen(
            &mut target,
            MAX_MIRROR_COLS,
            MAX_MIRROR_LINES,
            true,
            &[]
        ));
        assert_eq!(target, before, "a refused frame leaves the screen alone");
        // 500 x 500 = 250_000 is the cap itself; one more line is over it.
        assert!(apply_screen(&mut target, 500, 500, true, &[]));
        assert_eq!(target.len(), 500);
        assert!(!apply_screen(&mut target, 500, 501, true, &[]));
        assert_eq!(target.len(), 500);
    }

    #[test]
    fn apply_screen_normalises_ragged_rows_to_cols() {
        let mut target = Vec::new();
        let rows = [(0, wire_of(3)), (1, wire_of(200))];
        assert!(apply_screen(&mut target, 10, 2, true, &rows));
        assert!(target.iter().all(|r| r.cells.len() == 10));
        assert_eq!(target[0].cells[2].ch, 'x');
        assert_eq!(target[0].cells[3], Cell::default());
    }

    #[test]
    fn cluster_text_loses_control_chars_and_is_capped() {
        let mut w = wire_of(3);
        w.cells[0].text = "a\u{1b}[31m\u{7}".into();
        w.cells[1].text = "\u{1b}\u{0}".into();
        w.cells[2].text = "e".repeat(100);
        let row = row_from_wire(&w);
        assert_eq!(row.cells[0].text.as_deref(), Some("a[31m"));
        assert_eq!(row.cells[1].ch, ' ');
        assert!(row.cells[1].text.is_none());
        assert_eq!(
            row.cells[2].text.as_deref().map(|t| t.chars().count()),
            Some(MAX_CLUSTER_CHARS)
        );
    }

    #[test]
    fn apply_ignores_rows_beyond_lines() {
        let mut target = Vec::new();
        let r = row_of("q", 3);
        apply_screen(
            &mut target,
            3,
            2,
            true,
            &[(5, wire_row(&r)), (1, wire_row(&r))],
        );
        assert_eq!(target.len(), 2);
        assert_eq!(target[0], Row::blank(3));
        assert_eq!(target[1], r);
    }
}
