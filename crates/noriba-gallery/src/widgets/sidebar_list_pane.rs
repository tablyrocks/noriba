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

/// One row as the pane shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ListPaneRow {
    pub label: String,
    pub lines: Vec<String>,
    /// `false` for a row that opens nothing (plain text): its label is drawn
    /// in the dimmer token, except in a display-only pane (#318), where every
    /// row is drawn in the normal token. Geometry never depends on it.
    pub openable: bool,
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
    /// Meaningless in a display-only pane, which has no insert buttons.
    pub insert_enabled: bool,
    /// #318: no insert button, labels wrapped over the full row width and
    /// every row drawn in the normal token.
    pub display_only: bool,
    /// #446 prototype: `Some(collapsed)` makes this the pins pane: a check
    /// button on each row and a fold button in the heading.
    pub pins: Option<bool>,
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

    /// The one constructor: a pane without wrapped labels. It must be placed
    /// by `Sidebar::with_list` or `placed()` before any geometry is read.
    /// `with_scroll_y` defers its upper-bound clamp until placement.
    pub fn unplaced(heading: impl Into<String>, labels: Vec<String>) -> Self {
        let rows = labels
            .into_iter()
            .map(|label| ListPaneRow {
                label,
                lines: Vec::new(),
                openable: true,
            })
            .collect();
        Self {
            rect: Rect::default(),
            heading: heading.into(),
            rows,
            scroll_y: 0.0,
            insert_enabled: true,
            display_only: false,
            pins: None,
        }
    }

    /// Re-wraps rows for `width` without changing `rect` or `scroll_y`.
    pub(crate) fn rewrap_for_width(&mut self, width: f32) {
        let cells = if self.display_only {
            Self::cells_for_width_without_button(width)
        } else {
            Self::cells_for_width(width)
        };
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

    /// Clamps to `0..=max_scroll()`; NaN becomes 0. A pane whose rows are not
    /// wrapped yet (straight from `unplaced`) only normalizes NaN and
    /// negatives, because its height is unknown; `placed()` and
    /// `Sidebar::with_list()` wrap the rows and then clamp.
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

    /// Marks which rows open something; a missing flag means openable and
    /// extra flags are ignored.
    pub fn with_openable(mut self, flags: &[bool]) -> Self {
        for (row, &flag) in self.rows.iter_mut().zip(flags) {
            row.openable = flag;
        }
        self
    }

    pub fn with_insert_enabled(mut self, on: bool) -> Self {
        self.insert_enabled = on;
        self
    }

    /// Makes the pane display-only (#318). Call it before
    /// `Sidebar::with_list` / `placed()`, because labels are wrapped there.
    pub fn with_display_only(mut self, on: bool) -> Self {
        self.display_only = on;
        self
    }

    /// #446 prototype: see `pins`.
    pub fn with_pins(mut self, collapsed: Option<bool>) -> Self {
        self.pins = collapsed;
        self
    }

    pub fn row_height(lines: usize) -> f32 {
        let n = lines.clamp(1, MAX_LABEL_LINES) as f32;
        Self::BUTTON_PX.max(2.0 * Self::ROW_PAD_Y + n * Self::LABEL_STYLE.line_height_px())
    }

    pub fn cells_for_width(pane_width: f32) -> usize {
        Self::cells_in(pane_width - 2.0 * Self::PAD_PX - Self::LABEL_PAD_X - Self::BUTTON_PX)
    }

    /// The cells a display-only row's label gets: `cells_for_width` without
    /// the insert button's width (#318).
    pub fn cells_for_width_without_button(pane_width: f32) -> usize {
        Self::cells_in(pane_width - 2.0 * Self::PAD_PX - Self::LABEL_PAD_X)
    }

    fn cells_in(area: f32) -> usize {
        let area = area.max(0.0);
        let cell =
            Self::LABEL_STYLE.size_px() * (MONO_CELL_EM + Self::LABEL_STYLE.letter_spacing_em());
        let fit = (area / cell).floor() as usize;
        fit.saturating_sub(1).max(2)
    }

    /// The pane's height for its wrapped rows in a panel slot `panel_height`
    /// tall: its content, at most half the slot (#298 D7). Returns 0 for NaN
    /// or non-positive `panel_height`.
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
    /// A display-only pane has no insert button: its `insert_rect` is zero-width at the row's
    /// right edge, so it never hits (#318).
    /// The scroll is applied; rows outside `rows_view` are still listed and are clipped by `draw`.
    pub fn row_rects(&self) -> impl Iterator<Item = (usize, Rect, Rect)> + '_ {
        let x = self.rect.x + Self::PAD_PX;
        let inner_w = self.inner_width();
        let mut y = self.rows_view().y - self.scroll_y;
        let display_only = self.display_only;
        self.rows.iter().enumerate().map(move |(i, row)| {
            let (row_r, insert_r) = if display_only {
                let row_r = Rect::new(x, y, inner_w, Self::row_height(row.lines.len()));
                (
                    row_r,
                    Rect::new(row_r.right(), row_r.y, 0.0, Self::BUTTON_PX),
                )
            } else {
                row_and_insert_rect(x, y, inner_w, row.lines.len())
            };
            y = row_r.bottom() + Self::ROW_GAP_PX;
            (i, row_r, insert_r)
        })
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

        let close_icon = match self.pins {
            None => IconName::Close,
            Some(true) => IconName::ChevronRight,
            Some(false) => IconName::ChevronDown,
        };
        let row_icon = if self.pins.is_some() {
            IconName::Check
        } else {
            IconName::Terminal
        };
        let close = self.close_rect();
        if close.width > 0.0 {
            IconButton::new(close, close_icon)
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
                let label_width = if self.display_only {
                    (rect.width - Self::LABEL_PAD_X).max(0.0)
                } else {
                    (rect.width - Self::LABEL_PAD_X - Self::BUTTON_PX).max(0.0)
                };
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
                        if row.openable || self.display_only {
                            palette.on_surface
                        } else {
                            palette.on_surface_variant
                        },
                    )
                    .with_truncate(TruncateMode::None)
                    .draw(canvas, fonts);
                }
                // A display-only pane's button is zero-width, so this guard also skips it.
                if button.width > 0.0 {
                    IconButton::new(button, row_icon)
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
#[path = "sidebar_list_pane_tests.rs"]
mod tests;
