//! The sidebar's list pane (#298): one terminal's list under a heading, in
//! the lower part of the panel slot, with its own vertical scroll. Each row
//! is a label (wrapped to at most three lines, elided in the middle) and an
//! insert button; the heading carries a close button.
//!
//! The pane draws no card; the enclosing `Sidebar` does. It is the single
//! source of truth for the geometry of its heading, rows and buttons.

use crate::primitives::{IconName, InteractionState, Rect, RoundedRect, Text, TruncateMode};
use crate::target_wrap::MONO_CELL_EM;
use crate::tokens::{Palette, Radius, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::{IconButton, IconButtonSize};
use noriba_render::{Bounds, Canvas, ClipShape};
use noriba_terminal::char_cell_width;

/// Most lines a row's label is shown on.
pub const MAX_LABEL_LINES: usize = 3;

/// The lines of `label` for a row `max_cells` wide. Lines break at the cell
/// limit (a wide character is two cells; no word-boundary search). A label
/// that needs more than `MAX_LABEL_LINES` lines keeps its head and its tail
/// around one `…`: line 1 is filled from the head, line 3 from the tail,
/// line 2 is the head's continuation, `…`, and the text just before line 3.
pub fn wrap_label(label: &str, max_cells: usize) -> Vec<String> {
    let limit = max_cells.max(2);
    if label.is_empty() {
        return vec![String::new()];
    }

    let chars: Vec<(char, usize)> = label
        .chars()
        .map(|c| (c, char_cell_width(c) as usize))
        .collect();
    let mut lines: Vec<(usize, usize)> = Vec::new();
    let mut start = 0;
    let mut cells = 0;
    let mut overflow = false;
    for (i, &(_, w)) in chars.iter().enumerate() {
        if cells + w > limit && i > start {
            lines.push((start, i));
            if lines.len() == MAX_LABEL_LINES {
                overflow = true;
                break;
            }
            start = i;
            cells = w;
        } else {
            cells += w;
        }
    }
    if !overflow && start < chars.len() {
        lines.push((start, chars.len()));
    }

    if !overflow {
        return lines
            .into_iter()
            .map(|(s, e)| chars[s..e].iter().map(|&(c, _)| c).collect())
            .collect();
    }

    // Line 1: greedy first line.
    let (l1_s, l1_e) = lines[0];
    let line1: String = chars[l1_s..l1_e].iter().map(|&(c, _)| c).collect();

    // Line 3: longest suffix from the end that fits `limit`.
    let mut l3_s = chars.len();
    let mut l3_cells = 0;
    while l3_s > l1_e {
        let w = chars[l3_s - 1].1;
        if l3_cells + w > limit {
            break;
        }
        l3_s -= 1;
        l3_cells += w;
    }
    let line3: String = chars[l3_s..].iter().map(|&(c, _)| c).collect();

    // Line 2: `<left>…<right>` from `chars[l1_e..l3_s]`.
    let mid_budget = limit.saturating_sub(1);
    let left_budget = mid_budget.div_ceil(2);
    let mut left_end = l1_e;
    let mut left_cells = 0;
    while left_end < l3_s {
        let w = chars[left_end].1;
        if left_cells + w > left_budget {
            break;
        }
        left_end += 1;
        left_cells += w;
    }

    let right_budget = mid_budget.saturating_sub(left_cells);
    let mut right_start = l3_s;
    let mut right_cells = 0;
    while right_start > left_end {
        let w = chars[right_start - 1].1;
        if right_cells + w > right_budget {
            break;
        }
        right_start -= 1;
        right_cells += w;
    }

    let mut line2: String = chars[l1_e..left_end].iter().map(|&(c, _)| c).collect();
    line2.push('…');
    for &(c, _) in &chars[right_start..l3_s] {
        line2.push(c);
    }

    vec![line1, line2, line3]
}

/// Counts how many lines `wrap_label(label, max_cells)` produces (`1..=MAX_LABEL_LINES`)
/// without allocating any strings.
pub fn wrap_line_count(label: &str, max_cells: usize) -> usize {
    let limit = max_cells.max(2);
    if label.is_empty() {
        return 1;
    }
    let mut lines = 1;
    let mut cells = 0;
    let mut has_chars_on_line = false;
    for c in label.chars() {
        let w = char_cell_width(c) as usize;
        if cells + w > limit && has_chars_on_line {
            lines += 1;
            if lines == MAX_LABEL_LINES {
                return MAX_LABEL_LINES;
            }
            cells = w;
        } else {
            cells += w;
            has_chars_on_line = true;
        }
    }
    lines
}

/// One row as the pane shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ListPaneRow {
    pub label: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarListHit {
    /// The body of row `n`.
    Row(usize),
    /// The insert button of row `n`.
    Insert(usize),
    /// The heading's close button.
    Close,
}

#[derive(Debug, Clone)]
pub struct SidebarListPane {
    pub rect: Rect,
    pub heading: String,
    pub rows: Vec<ListPaneRow>,
    pub scroll_y: f32,
    /// `false` draws the insert buttons disabled (the terminal has exited).
    pub insert_enabled: bool,
}

impl SidebarListPane {
    /// The line between the panel above and this pane.
    pub const DIVIDER_PX: f32 = 1.0;
    /// Pad above the heading, below the last row and left / right of rows.
    pub const PAD_PX: f32 = 8.0;
    pub const HEADING_PX: f32 = 28.0;
    pub const ROW_GAP_PX: f32 = 2.0;
    /// The insert and close buttons (`IconButtonSize::Sm`).
    pub const BUTTON_PX: f32 = 28.0;
    /// Left pad of a row's label inside the row.
    pub const LABEL_PAD_X: f32 = 12.0;
    /// Top and bottom pad of a row's label inside the row.
    pub const ROW_PAD_Y: f32 = 6.0;
    pub const LABEL_STYLE: TextStyle = TextStyle::LabelMd;
    pub const INSERT_LABEL: &'static str = "Insert into terminal";
    pub const CLOSE_LABEL: &'static str = "Close list";

    pub fn new(rect: Rect, heading: impl Into<String>, labels: Vec<String>) -> Self {
        let cells = Self::cells_for_width(rect.width);
        let rows = labels
            .into_iter()
            .map(|label| {
                let lines = wrap_label(&label, cells);
                ListPaneRow { label, lines }
            })
            .collect();
        Self {
            rect,
            heading: heading.into(),
            rows,
            scroll_y: 0.0,
            insert_enabled: true,
        }
    }

    /// Constructs a pane without wrapping labels; must be placed by
    /// `Sidebar::with_list` or `placed()` before any geometry is read.
    /// `with_scroll_y` defers its upper-bound clamp until placement.
    pub fn unplaced(heading: impl Into<String>, labels: Vec<String>) -> Self {
        let rows = labels
            .into_iter()
            .map(|label| ListPaneRow {
                label,
                lines: Vec::new(),
            })
            .collect();
        Self {
            rect: Rect::default(),
            heading: heading.into(),
            rows,
            scroll_y: 0.0,
            insert_enabled: true,
        }
    }

    /// Re-wraps rows for `width` without changing `rect` or `scroll_y`.
    pub(crate) fn rewrap_for_width(&mut self, width: f32) {
        let cells = Self::cells_for_width(width);
        for row in &mut self.rows {
            row.lines = wrap_label(&row.label, cells);
        }
    }

    /// Moves the pane to `rect`, re-wraps its rows for the new width, and
    /// clamps `scroll_y`.
    pub fn placed(mut self, rect: Rect) -> Self {
        self.rewrap_for_width(rect.width);
        self.rect = rect;
        let scroll_y = self.scroll_y;
        self.with_scroll_y(scroll_y)
    }

    /// Clamps to `0..=max_scroll()`; NaN becomes 0. When the pane has
    /// unwrapped rows (from `unplaced`), only normalizes NaN and negatives so
    /// `placed()` / `Sidebar::with_list()` can clamp after wrapping.
    pub fn with_scroll_y(mut self, scroll_y: f32) -> Self {
        let unwrapped = self.rows.first().is_some_and(|r| r.lines.is_empty());
        self.scroll_y = if scroll_y.is_nan() {
            0.0
        } else if unwrapped {
            scroll_y.max(0.0)
        } else {
            scroll_y.clamp(0.0, self.max_scroll())
        };
        self
    }

    pub fn with_insert_enabled(mut self, on: bool) -> Self {
        self.insert_enabled = on;
        self
    }

    pub fn row_height(lines: usize) -> f32 {
        let n = lines.clamp(1, MAX_LABEL_LINES) as f32;
        Self::BUTTON_PX.max(2.0 * Self::ROW_PAD_Y + n * Self::LABEL_STYLE.line_height_px())
    }

    pub fn cells_for_width(pane_width: f32) -> usize {
        let area = (pane_width - 2.0 * Self::PAD_PX - Self::LABEL_PAD_X - Self::BUTTON_PX).max(0.0);
        let cell =
            Self::LABEL_STYLE.size_px() * (MONO_CELL_EM + Self::LABEL_STYLE.letter_spacing_em());
        let fit = (area / cell).floor() as usize;
        fit.saturating_sub(1).max(2)
    }

    /// Height of a pane that shows all `labels` without scrolling at `pane_width`.
    pub fn content_height(labels: &[String], pane_width: f32) -> f32 {
        let cells = Self::cells_for_width(pane_width);
        let rows_h = if labels.is_empty() {
            0.0
        } else {
            let sum: f32 = labels
                .iter()
                .map(|l| Self::row_height(wrap_line_count(l, cells)))
                .sum();
            sum + (labels.len() - 1) as f32 * Self::ROW_GAP_PX
        };
        Self::DIVIDER_PX + Self::PAD_PX + Self::HEADING_PX + rows_h + Self::PAD_PX
    }

    /// The pane's height in a panel slot `panel_height` tall: its content,
    /// at most half the slot (#298 D7). Returns 0 for NaN or non-positive `panel_height`.
    pub fn height_for(labels: &[String], pane_width: f32, panel_height: f32) -> f32 {
        if panel_height.is_nan() || panel_height <= 0.0 {
            return 0.0;
        }
        Self::content_height(labels, pane_width)
            .min((panel_height / 2.0).floor())
            .max(0.0)
    }

    /// Height for already-wrapped rows in a panel slot `panel_height` tall.
    pub(crate) fn height_for_wrapped(&self, panel_height: f32) -> f32 {
        if panel_height.is_nan() || panel_height <= 0.0 {
            return 0.0;
        }
        let content_h = Self::DIVIDER_PX
            + Self::PAD_PX
            + Self::HEADING_PX
            + self.total_rows_height()
            + Self::PAD_PX;
        content_h.min((panel_height / 2.0).floor()).max(0.0)
    }

    pub fn divider_rect(&self) -> Rect {
        Rect::new(self.rect.x, self.rect.y, self.rect.width, Self::DIVIDER_PX)
    }

    fn inner_width(&self) -> f32 {
        (self.rect.width - Self::PAD_PX * 2.0).max(0.0)
    }

    /// The heading band; it does not scroll.
    pub fn heading_rect(&self) -> Rect {
        Rect::new(
            self.rect.x + Self::PAD_PX,
            self.rect.y + Self::DIVIDER_PX + Self::PAD_PX,
            self.inner_width(),
            Self::HEADING_PX,
        )
    }

    pub fn close_rect(&self) -> Rect {
        let h = self.heading_rect();
        let w = Self::BUTTON_PX.min(h.width);
        Rect::new(h.right() - w, h.y, w, Self::BUTTON_PX)
    }

    /// Where rows are visible: below the heading, down to the pane's bottom.
    pub fn rows_view(&self) -> Rect {
        let top = self.heading_rect().bottom();
        Rect::new(
            self.rect.x,
            top,
            self.rect.width,
            (self.rect.bottom() - top).max(0.0),
        )
    }

    fn total_rows_height(&self) -> f32 {
        if self.rows.is_empty() {
            return 0.0;
        }
        let sum: f32 = self
            .rows
            .iter()
            .map(|r| Self::row_height(r.lines.len()))
            .sum();
        sum + (self.rows.len() - 1) as f32 * Self::ROW_GAP_PX
    }

    pub fn max_scroll(&self) -> f32 {
        (self.total_rows_height() + Self::PAD_PX - self.rows_view().height).max(0.0)
    }

    /// Yields `(index, row_rect, insert_rect)` in a single O(N) pass with a running `y` cursor.
    pub fn row_rects(&self) -> impl Iterator<Item = (usize, Rect, Rect)> + '_ {
        let x = self.rect.x + Self::PAD_PX;
        let inner_w = self.inner_width();
        let mut y = self.rows_view().y - self.scroll_y;
        self.rows.iter().enumerate().map(move |(i, row)| {
            let (row_r, insert_r) = row_and_insert_rect(x, y, inner_w, row.lines.len());
            y = row_r.bottom() + Self::ROW_GAP_PX;
            (i, row_r, insert_r)
        })
    }

    /// A row's rect with the scroll applied; rows outside `rows_view` are
    /// still listed and are clipped by `draw`.
    pub fn row_rect(&self, index: usize) -> Option<Rect> {
        let row = self.rows.get(index)?;
        let y_offset: f32 = self.rows[..index]
            .iter()
            .map(|r| Self::row_height(r.lines.len()) + Self::ROW_GAP_PX)
            .sum();
        let (row_r, _) = row_and_insert_rect(
            self.rect.x + Self::PAD_PX,
            self.rows_view().y + y_offset - self.scroll_y,
            self.inner_width(),
            row.lines.len(),
        );
        Some(row_r)
    }

    pub fn insert_rect(&self, index: usize) -> Option<Rect> {
        let row = self.row_rect(index)?;
        let w = Self::BUTTON_PX.min(row.width);
        Some(Rect::new(row.right() - w, row.y, w, Self::BUTTON_PX))
    }

    /// The close button, then each visible row's button before its body.
    /// The heading text, gaps and anything outside the pane miss.
    pub fn hit_test(&self, point: (f32, f32)) -> Option<SidebarListHit> {
        if !contains(self.rect, point) {
            return None;
        }
        if contains(self.close_rect(), point) {
            return Some(SidebarListHit::Close);
        }
        if !contains(self.rows_view(), point) {
            return None;
        }
        for (i, row_r, insert_r) in self.row_rects() {
            if row_r.y > point.1 {
                break;
            }
            if row_r.bottom() <= point.1 {
                continue;
            }
            if contains(insert_r, point) {
                return Some(SidebarListHit::Insert(i));
            }
            if contains(row_r, point) {
                return Some(SidebarListHit::Row(i));
            }
        }
        None
    }

    /// Divider, heading, close button, then the rows clipped to
    /// `rows_view`. Draws no card and no hover (the caller overlays it).
    pub fn draw(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
        if !self.rect.width.is_finite()
            || !self.rect.height.is_finite()
            || self.rect.width <= 0.0
            || self.rect.height <= 0.0
        {
            return;
        }

        canvas.push_clip(ClipShape::Rect {
            bounds: Bounds::from(self.rect),
            antialiased: true,
        });

        // Radius::Full on a 1px-tall rect is a plain line.
        RoundedRect {
            rect: self.divider_rect(),
            radius: Radius::Full,
            fill: Some((palette.outline_variant, 1.0)),
            stroke: None,
        }
        .draw(canvas);

        let h = self.heading_rect();
        let style = TextStyle::LabelSm;
        let lh = style.line_height_px();
        Text::new(
            Rect::new(
                h.x,
                h.y + (h.height - lh) / 2.0,
                (h.width - Self::BUTTON_PX).max(0.0),
                lh,
            ),
            self.heading.clone(),
            style,
            palette.on_surface_variant,
        )
        .with_truncate(TruncateMode::End)
        .draw(canvas, fonts);

        let close = self.close_rect();
        if close.width > 0.0 {
            IconButton::new(close, IconName::Close)
                .with_size(IconButtonSize::Sm)
                .draw(canvas, fonts, palette);
        }

        let view = self.rows_view();
        if view.width > 0.0 && view.height > 0.0 {
            canvas.push_clip(ClipShape::Rect {
                bounds: Bounds::from(view),
                antialiased: true,
            });
            let lh = Self::LABEL_STYLE.line_height_px();
            let button_state = if self.insert_enabled {
                InteractionState::Idle
            } else {
                InteractionState::Disabled
            };
            for (i, rect, button) in self.row_rects() {
                if rect.y >= view.bottom() {
                    break;
                }
                if rect.bottom() <= view.y {
                    continue;
                }
                let row = &self.rows[i];
                let label_width = (rect.width - Self::LABEL_PAD_X - Self::BUTTON_PX).max(0.0);
                let text_h = row.lines.len() as f32 * lh;
                let base_y = if rect.height > text_h + 2.0 * Self::ROW_PAD_Y {
                    rect.y + (rect.height - text_h) / 2.0
                } else {
                    rect.y + Self::ROW_PAD_Y
                };
                for (line_idx, line) in row.lines.iter().enumerate() {
                    Text::new(
                        Rect::new(
                            rect.x + Self::LABEL_PAD_X,
                            base_y + line_idx as f32 * lh,
                            label_width,
                            lh,
                        ),
                        line.clone(),
                        Self::LABEL_STYLE,
                        palette.on_surface,
                    )
                    .with_truncate(TruncateMode::None)
                    .draw(canvas, fonts);
                }
                if button.width > 0.0 {
                    IconButton::new(button, IconName::Terminal)
                        .with_size(IconButtonSize::Sm)
                        .with_state(button_state)
                        .draw(canvas, fonts, palette);
                }
            }
            canvas.pop_clip();
        }

        canvas.pop_clip();
    }
}

fn row_and_insert_rect(x: f32, y: f32, inner_width: f32, lines: usize) -> (Rect, Rect) {
    let row_r = Rect::new(x, y, inner_width, SidebarListPane::row_height(lines));
    let w = SidebarListPane::BUTTON_PX.min(row_r.width);
    let insert_r = Rect::new(row_r.right() - w, row_r.y, w, SidebarListPane::BUTTON_PX);
    (row_r, insert_r)
}

fn contains(r: Rect, (x, y): (f32, f32)) -> bool {
    x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("row {i}")).collect()
    }

    fn pane(n: usize, height: f32) -> SidebarListPane {
        SidebarListPane::new(Rect::new(49.0, 300.0, 239.0, height), "LIST · 3", labels(n))
    }

    #[test]
    fn wrap_label_keeps_one_to_three_lines_unchanged() {
        assert_eq!(wrap_label("", 10), vec![""]);
        assert_eq!(wrap_label("hello", 10), vec!["hello"]);
        assert_eq!(
            wrap_label("abcdefghij1234567890xyz", 10),
            vec!["abcdefghij", "1234567890", "xyz"]
        );
        // Exactly 3 lines: no ellipsis.
        let exact = "a".repeat(30);
        let wrapped = wrap_label(&exact, 10);
        assert_eq!(wrapped.len(), 3);
        assert_eq!(wrapped.concat(), exact);
        assert!(!wrapped.concat().contains('…'));
    }

    #[test]
    fn wrap_label_elides_four_or_more_lines_in_the_middle() {
        // 3 lines + 1 char -> elided.
        let over = "0123456789abcdefghijABCDEFGHIJX";
        let wrapped = wrap_label(over, 10);
        assert_eq!(wrapped.len(), 3);
        assert_eq!(wrapped[0], "0123456789");
        assert_eq!(wrapped[2], "BCDEFGHIJX");
        assert!(wrapped[1].contains('…'));
        assert!(wrapped[1].starts_with("abcde"));
        assert!(wrapped[1].ends_with('A'));
        for line in &wrapped {
            assert!(
                line.chars()
                    .map(|c| char_cell_width(c) as usize)
                    .sum::<usize>()
                    <= 10
            );
        }
    }

    #[test]
    fn wrap_label_handles_wide_chars_and_tiny_max_cells() {
        // Japanese wide chars (2 cells each).
        let jp = "あいうえおかきくけこ"; // 20 cells
        let wrapped = wrap_label(jp, 5); // 2 chars (4 cells) per line -> 5 lines -> elided to 3
        assert_eq!(wrapped.len(), 3);
        assert_eq!(wrapped[0], "あい");
        assert_eq!(wrapped[2], "けこ");
        assert!(wrapped[1].contains('…'));
        for line in &wrapped {
            assert!(
                line.chars()
                    .map(|c| char_cell_width(c) as usize)
                    .sum::<usize>()
                    <= 5
            );
        }

        // Mixed ASCII + wide char straddling line end.
        let mixed = "aあbいc"; // 1+2+1+2+1 = 7 cells
        let w2 = wrap_label(mixed, 2);
        for line in &w2 {
            assert!(
                line.chars()
                    .map(|c| char_cell_width(c) as usize)
                    .sum::<usize>()
                    <= 2
            );
        }

        // max_cells 0 or 1 treated as 2.
        assert_eq!(wrap_label("あいう", 0), wrap_label("あいう", 2));
        assert_eq!(wrap_label("あいう", 1), wrap_label("あいう", 2));
    }

    #[test]
    fn the_height_follows_the_rows_up_to_half_the_panel() {
        let l3 = labels(3);
        let expected_3 = SidebarListPane::DIVIDER_PX
            + SidebarListPane::PAD_PX
            + SidebarListPane::HEADING_PX
            + 3.0 * SidebarListPane::row_height(1)
            + 2.0 * SidebarListPane::ROW_GAP_PX
            + SidebarListPane::PAD_PX;
        assert_eq!(SidebarListPane::content_height(&l3, 239.0), expected_3);
        assert_eq!(SidebarListPane::height_for(&l3, 239.0, 600.0), expected_3);
        let l50 = labels(50);
        assert_eq!(SidebarListPane::height_for(&l50, 239.0, 600.0), 300.0);
        assert_eq!(SidebarListPane::height_for(&l50, 239.0, 601.0), 300.0);
        assert_eq!(SidebarListPane::height_for(&l3, 239.0, -4.0), 0.0);
        assert_eq!(SidebarListPane::height_for(&l3, 239.0, f32::NAN), 0.0);
    }

    #[test]
    fn the_heading_the_close_button_and_the_rows_have_fixed_places() {
        let h1 = SidebarListPane::row_height(1);
        let p = pane(3, 133.0);
        assert_eq!(p.divider_rect(), Rect::new(49.0, 300.0, 239.0, 1.0));
        assert_eq!(p.heading_rect(), Rect::new(57.0, 309.0, 223.0, 28.0));
        assert_eq!(
            p.close_rect(),
            Rect::new(57.0 + 223.0 - 28.0, 309.0, 28.0, 28.0)
        );
        assert_eq!(p.rows_view(), Rect::new(49.0, 337.0, 239.0, 96.0));
        assert_eq!(p.row_rect(0), Some(Rect::new(57.0, 337.0, 223.0, h1)));
        assert_eq!(
            p.row_rect(1).unwrap().y,
            337.0 + h1 + SidebarListPane::ROW_GAP_PX
        );
        assert_eq!(
            p.insert_rect(2),
            Some(Rect::new(
                252.0,
                337.0 + 2.0 * (h1 + SidebarListPane::ROW_GAP_PX),
                28.0,
                28.0
            ))
        );
        assert_eq!(p.row_rect(3), None);
        assert_eq!(p.max_scroll(), 0.0);
    }

    #[test]
    fn variable_height_rows_stack_and_placed_rewraps() {
        let cells_wide = SidebarListPane::cells_for_width(300.0);
        let one = "a".repeat(cells_wide.min(5));
        let two = "b".repeat(cells_wide + 2);
        let three = "c".repeat(cells_wide * 2 + 2);
        let wide = SidebarListPane::new(
            Rect::new(0.0, 0.0, 300.0, 300.0),
            "LIST · 3",
            vec![one, two, three],
        );
        assert_eq!(wide.rows[0].lines.len(), 1);
        assert_eq!(wide.rows[1].lines.len(), 2);
        assert_eq!(wide.rows[2].lines.len(), 3);

        let r0 = wide.row_rect(0).unwrap();
        let r1 = wide.row_rect(1).unwrap();
        let r2 = wide.row_rect(2).unwrap();
        assert_eq!(r0.height, SidebarListPane::row_height(1));
        assert_eq!(r1.height, SidebarListPane::row_height(2));
        assert_eq!(r2.height, SidebarListPane::row_height(3));
        assert_eq!(r1.y, r0.bottom() + SidebarListPane::ROW_GAP_PX);
        assert_eq!(r2.y, r1.bottom() + SidebarListPane::ROW_GAP_PX);

        let narrow = wide.clone().placed(Rect::new(0.0, 0.0, 140.0, 300.0));
        assert!(narrow.rows[1].lines.len() > wide.rows[1].lines.len());
        assert_eq!(narrow.rows[1].lines.len(), 3);
        let nr1 = narrow.row_rect(1).unwrap();
        let nr2 = narrow.row_rect(2).unwrap();
        assert_eq!(nr1.height, SidebarListPane::row_height(3));
        assert_eq!(nr2.y, nr1.bottom() + SidebarListPane::ROW_GAP_PX);
    }

    #[test]
    fn a_capped_pane_scrolls_its_rows_and_clamps() {
        let p = pane(50, 300.0);
        let view = p.rows_view().height;
        assert_eq!(
            p.max_scroll(),
            50.0 * SidebarListPane::row_height(1) + 49.0 * 2.0 + 8.0 - view
        );
        assert_eq!(p.clone().with_scroll_y(1e9).scroll_y, p.max_scroll());
        assert_eq!(p.clone().with_scroll_y(f32::NAN).scroll_y, 0.0);
        assert_eq!(p.clone().with_scroll_y(-3.0).scroll_y, 0.0);
        let scrolled = p.with_scroll_y(60.0);
        assert_eq!(scrolled.row_rect(2).unwrap().y, scrolled.rows_view().y);
        assert_eq!(scrolled.heading_rect().y, 309.0);
    }

    #[test]
    fn hit_test_tells_the_button_from_the_row_and_misses_what_is_scrolled_out() {
        let p = pane(50, 300.0).with_scroll_y(60.0);
        let centre = |r: Rect| (r.x + r.width / 2.0, r.y + r.height / 2.0);
        assert_eq!(
            p.hit_test(centre(p.insert_rect(3).unwrap())),
            Some(SidebarListHit::Insert(3))
        );
        let row = p.row_rect(3).unwrap();
        assert_eq!(
            p.hit_test((row.x + 10.0, row.y + 14.0)),
            Some(SidebarListHit::Row(3))
        );
        assert_eq!(
            p.hit_test(centre(p.close_rect())),
            Some(SidebarListHit::Close)
        );
        let hidden = p.row_rect(0).unwrap();
        assert!(hidden.bottom() <= p.rows_view().y);
        assert_eq!(p.hit_test((hidden.x + 10.0, hidden.y + 14.0)), None);
        let h = p.heading_rect();
        assert_eq!(p.hit_test((h.x + 10.0, h.y + 14.0)), None);
        assert_eq!(p.hit_test((row.x + 10.0, row.bottom() + 1.0)), None);
        assert_eq!(p.hit_test((10.0, 10.0)), None);
    }

    #[test]
    fn hit_test_handles_short_and_narrow_panes() {
        // Shorter than heading: visible top of close button hits, below rect.bottom() misses,
        // and zero-height rows_view misses all rows.
        let short = pane(3, 20.0);
        assert_eq!(short.hit_test((260.0, 315.0)), Some(SidebarListHit::Close));
        assert_eq!(short.hit_test((60.0, 325.0)), None);
        assert_eq!(short.hit_test((260.0, 325.0)), None);

        // Narrow (16 < width < 44): buttons clamp inside heading/row, left padding misses,
        // and inside the clamped button hits.
        let mid = SidebarListPane::new(Rect::new(0.0, 0.0, 30.0, 200.0), "L", labels(1));
        assert_eq!(mid.close_rect().x, mid.heading_rect().x);
        assert_eq!(mid.close_rect().width, 14.0);
        assert_eq!(mid.hit_test((2.0, 15.0)), None);
        assert_eq!(mid.hit_test((12.0, 15.0)), Some(SidebarListHit::Close));
        assert_eq!(mid.hit_test((12.0, 45.0)), Some(SidebarListHit::Insert(0)));

        // Very narrow (<= 16): no hit in left padding or on zero-width rows.
        let narrow = SidebarListPane::new(Rect::new(0.0, 0.0, 10.0, 200.0), "L", labels(1));
        assert_eq!(narrow.close_rect().width, 0.0);
        assert_eq!(narrow.insert_rect(0).unwrap().width, 0.0);
        assert_eq!(narrow.hit_test((2.0, 15.0)), None);
        assert_eq!(narrow.hit_test((2.0, 45.0)), None);
    }

    #[test]
    fn draw_emits_nothing_for_zero_size_and_clips_to_pane_rect() {
        use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
        use std::rc::Rc;
        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).unwrap();
        let palette = Palette::cool_dark();

        for bad_rect in [
            Rect::new(0.0, 0.0, 200.0, 0.0),
            Rect::new(0.0, 0.0, 0.0, 200.0),
            Rect::new(0.0, 0.0, -10.0, 200.0),
            Rect::new(0.0, 0.0, f32::NAN, 200.0),
        ] {
            let mut bad = RecordingCanvas::new(1.0);
            SidebarListPane::new(bad_rect, "L", labels(2)).draw(&mut bad, &fonts, &palette);
            assert!(bad.cmds.is_empty(), "expected no cmds for {bad_rect:?}");
        }

        for p in [pane(2, 20.0), pane(2, 133.0)] {
            let mut rec = RecordingCanvas::new(1.0);
            p.draw(&mut rec, &fonts, &palette);
            assert!(
                matches!(
                    rec.cmds.first(),
                    Some(DrawCmd::PushClip(ClipShape::Rect { bounds, .. }))
                        if *bounds == Bounds::from(p.rect)
                ),
                "first cmd must clip to pane rect"
            );
            assert!(matches!(rec.cmds.last(), Some(DrawCmd::PopClip)));
            let pushes = rec
                .cmds
                .iter()
                .filter(|c| matches!(c, DrawCmd::PushClip(_)))
                .count();
            let pops = rec
                .cmds
                .iter()
                .filter(|c| matches!(c, DrawCmd::PopClip))
                .count();
            assert_eq!(pushes, pops);
        }
    }

    #[test]
    fn wrap_line_count_matches_wrap_label_len() {
        let cases = [
            "",
            "a",
            "hello world",
            "abcdefghij1234567890xyz",
            "0123456789abcdefghijABCDEFGHIJX",
            "あいうえおかきくけこ",
            "aあbいc",
            "日本語とASCIIが混在する長いラベル文字列のテスト",
        ];
        for label in cases {
            for width in [0, 1, 2, 3, 5, 10, 24, 60] {
                assert_eq!(
                    wrap_line_count(label, width),
                    wrap_label(label, width).len(),
                    "mismatch for label={label:?}, width={width}"
                );
            }
        }
    }

    #[test]
    fn row_rects_agrees_with_row_rect_and_insert_rect_and_200_row_hit_test() {
        let mixed: Vec<String> = (0..200)
            .map(|i| match i % 3 {
                0 => format!("short {i}"),
                1 => format!("medium row {i} — {}", "x".repeat(25)),
                _ => format!("long row {i} — {}", "y".repeat(70)),
            })
            .collect();
        let base = SidebarListPane::new(Rect::new(49.0, 300.0, 239.0, 300.0), "LIST · 200", mixed);

        for pane in [
            base.clone().with_scroll_y(base.max_scroll() / 2.0),
            base.with_scroll_y(1e9),
        ] {
            let collected: Vec<_> = pane.row_rects().collect();
            assert_eq!(collected.len(), 200);
            for (i, r, ins) in collected {
                assert_eq!(Some(r), pane.row_rect(i));
                assert_eq!(Some(ins), pane.insert_rect(i));
                if r.y >= pane.rows_view().y && r.bottom() <= pane.rows_view().bottom() {
                    assert_eq!(
                        pane.hit_test((r.x + 10.0, r.y + 10.0)),
                        Some(SidebarListHit::Row(i))
                    );
                    assert_eq!(
                        pane.hit_test((ins.x + ins.width / 2.0, ins.y + ins.height / 2.0)),
                        Some(SidebarListHit::Insert(i))
                    );
                }
            }
        }
    }

    #[test]
    fn unplaced_placed_by_with_list_matches_new() {
        let labels = vec![
            "short.md".to_string(),
            "very/long/path/that/wraps/across/multiple/lines/in/the/sidebar/list/pane/example.rs"
                .to_string(),
        ];
        let card_rect = Rect::new(0.0, 0.0, 288.0, 600.0);
        let a = crate::widgets::Sidebar::new(card_rect, false).with_list(SidebarListPane::new(
            Rect::default(),
            "LIST",
            labels.clone(),
        ));
        let b = crate::widgets::Sidebar::new(card_rect, false)
            .with_list(SidebarListPane::unplaced("LIST", labels));
        let pa = a.list.expect("placed from new");
        let pb = b.list.expect("placed from unplaced");
        assert_eq!(pa.rect, pb.rect);
        assert_eq!(pa.rows, pb.rows);
    }

    #[test]
    fn unplaced_with_scroll_y_defers_clamp_until_with_list() {
        let long_label = "very/long/path/that/wraps/across/multiple/lines/in/the/sidebar/list/pane/example_file_name.rs";
        let labels = vec![long_label.to_string(); 20];
        let card_rect = Rect::new(0.0, 0.0, 288.0, 600.0);

        let placed_from_new = crate::widgets::Sidebar::new(card_rect, false)
            .with_list(
                SidebarListPane::new(Rect::default(), "LIST", labels.clone()).with_scroll_y(1e9),
            )
            .list
            .expect("placed from new");
        let placed_from_unplaced = crate::widgets::Sidebar::new(card_rect, false)
            .with_list(SidebarListPane::unplaced("LIST", labels.clone()).with_scroll_y(1e9))
            .list
            .expect("placed from unplaced");

        assert_eq!(
            placed_from_unplaced.scroll_y,
            placed_from_unplaced.max_scroll()
        );
        assert_eq!(placed_from_unplaced.rect, placed_from_new.rect);
        assert_eq!(placed_from_unplaced.rows, placed_from_new.rows);
        assert_eq!(placed_from_unplaced.scroll_y, placed_from_new.scroll_y);

        let nan_pane = crate::widgets::Sidebar::new(card_rect, false)
            .with_list(SidebarListPane::unplaced("LIST", labels.clone()).with_scroll_y(f32::NAN))
            .list
            .expect("nan pane");
        assert_eq!(nan_pane.scroll_y, 0.0);

        let neg_pane = crate::widgets::Sidebar::new(card_rect, false)
            .with_list(SidebarListPane::unplaced("LIST", labels).with_scroll_y(-5.0))
            .list
            .expect("neg pane");
        assert_eq!(neg_pane.scroll_y, 0.0);
    }
}
