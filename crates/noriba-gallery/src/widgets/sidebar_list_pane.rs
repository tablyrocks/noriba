//! The sidebar's list pane (#298): one terminal's list under a heading, in
//! the lower part of the panel slot, with its own vertical scroll. Each row
//! is a label and an insert button; the heading carries a close button.
//!
//! The pane draws no card; the enclosing `Sidebar` does. It is the single
//! source of truth for the geometry of its heading, rows and buttons.

use crate::primitives::{IconName, InteractionState, Rect, RoundedRect, Text, TruncateMode};
use crate::tokens::{Palette, Radius, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::{IconButton, IconButtonSize};
use noriba_render::{Bounds, Canvas, ClipShape};

/// One row as the pane shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ListPaneRow {
    pub label: String,
    /// `Start` keeps a path's file name; `End` keeps a title's beginning.
    pub truncate: TruncateMode,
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
    pub const ROW_PX: f32 = 28.0;
    pub const ROW_GAP_PX: f32 = 2.0;
    /// The insert and close buttons (`IconButtonSize::Sm`).
    pub const BUTTON_PX: f32 = 28.0;
    /// Left pad of a row's label inside the row.
    pub const LABEL_PAD_X: f32 = 12.0;
    pub const INSERT_LABEL: &'static str = "Insert into terminal";
    pub const CLOSE_LABEL: &'static str = "Close list";

    pub fn new(rect: Rect, heading: impl Into<String>, rows: Vec<ListPaneRow>) -> Self {
        Self {
            rect,
            heading: heading.into(),
            rows,
            scroll_y: 0.0,
            insert_enabled: true,
        }
    }

    /// Clamps to `0..=max_scroll()`; NaN becomes 0.
    pub fn with_scroll_y(mut self, scroll_y: f32) -> Self {
        self.scroll_y = if scroll_y.is_nan() {
            0.0
        } else {
            scroll_y.clamp(0.0, self.max_scroll())
        };
        self
    }

    pub fn with_insert_enabled(mut self, on: bool) -> Self {
        self.insert_enabled = on;
        self
    }

    /// Height of a pane that shows all `rows` rows without scrolling.
    pub fn content_height(rows: usize) -> f32 {
        Self::DIVIDER_PX + Self::PAD_PX + Self::HEADING_PX + rows_height(rows) + Self::PAD_PX
    }

    /// The pane's height in a panel slot `panel_height` tall: its content,
    /// at most half the slot (#298 D7).
    pub fn height_for(rows: usize, panel_height: f32) -> f32 {
        Self::content_height(rows)
            .min((panel_height / 2.0).floor())
            .max(0.0)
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
        Rect::new(
            h.right() - Self::BUTTON_PX,
            h.y,
            Self::BUTTON_PX,
            Self::BUTTON_PX,
        )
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

    pub fn max_scroll(&self) -> f32 {
        (rows_height(self.rows.len()) + Self::PAD_PX - self.rows_view().height).max(0.0)
    }

    /// A row's rect with the scroll applied; rows outside `rows_view` are
    /// still listed and are clipped by `draw`.
    pub fn row_rect(&self, index: usize) -> Option<Rect> {
        if index >= self.rows.len() {
            return None;
        }
        Some(Rect::new(
            self.rect.x + Self::PAD_PX,
            self.rows_view().y + index as f32 * (Self::ROW_PX + Self::ROW_GAP_PX) - self.scroll_y,
            self.inner_width(),
            Self::ROW_PX,
        ))
    }

    pub fn insert_rect(&self, index: usize) -> Option<Rect> {
        let row = self.row_rect(index)?;
        Some(Rect::new(
            row.right() - Self::BUTTON_PX,
            row.y,
            Self::BUTTON_PX,
            Self::BUTTON_PX,
        ))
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
        for i in 0..self.rows.len() {
            if self.insert_rect(i).is_some_and(|r| contains(r, point)) {
                return Some(SidebarListHit::Insert(i));
            }
            if self.row_rect(i).is_some_and(|r| contains(r, point)) {
                return Some(SidebarListHit::Row(i));
            }
        }
        None
    }

    /// Divider, heading, close button, then the rows clipped to
    /// `rows_view`. Draws no card and no hover (the caller overlays it).
    pub fn draw(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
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
        IconButton::new(self.close_rect(), IconName::Close)
            .with_size(IconButtonSize::Sm)
            .draw(canvas, fonts, palette);

        let view = self.rows_view();
        canvas.push_clip(ClipShape::Rect {
            bounds: Bounds::from(view),
            antialiased: true,
        });
        let style = TextStyle::BodySm;
        let lh = style.line_height_px();
        let button_state = if self.insert_enabled {
            InteractionState::Idle
        } else {
            InteractionState::Disabled
        };
        for (i, row) in self.rows.iter().enumerate() {
            let Some(rect) = self.row_rect(i) else {
                continue;
            };
            if rect.bottom() <= view.y || rect.y >= view.bottom() {
                continue;
            }
            let label_width = (rect.width - Self::LABEL_PAD_X - Self::BUTTON_PX).max(0.0);
            Text::new(
                Rect::new(
                    rect.x + Self::LABEL_PAD_X,
                    rect.y + (rect.height - lh) / 2.0,
                    label_width,
                    lh,
                ),
                row.label.clone(),
                style,
                palette.on_surface,
            )
            .with_truncate(row.truncate)
            .draw(canvas, fonts);
            if let Some(button) = self.insert_rect(i) {
                IconButton::new(button, IconName::Terminal)
                    .with_size(IconButtonSize::Sm)
                    .with_state(button_state)
                    .draw(canvas, fonts, palette);
            }
        }
        canvas.pop_clip();
    }
}

fn contains(r: Rect, (x, y): (f32, f32)) -> bool {
    x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
}

/// Height of `n` stacked rows with the gaps between them; 0 for none.
fn rows_height(n: usize) -> f32 {
    if n == 0 {
        return 0.0;
    }
    n as f32 * SidebarListPane::ROW_PX + (n - 1) as f32 * SidebarListPane::ROW_GAP_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(n: usize) -> Vec<ListPaneRow> {
        (0..n)
            .map(|i| ListPaneRow {
                label: format!("row {i}"),
                truncate: TruncateMode::End,
            })
            .collect()
    }

    fn pane(n: usize, height: f32) -> SidebarListPane {
        SidebarListPane::new(Rect::new(49.0, 300.0, 239.0, height), "LIST · 3", rows(n))
    }

    #[test]
    fn the_height_follows_the_rows_up_to_half_the_panel() {
        assert_eq!(
            SidebarListPane::content_height(3),
            1.0 + 8.0 + 28.0 + 28.0 * 3.0 + 2.0 * 2.0 + 8.0
        );
        assert_eq!(SidebarListPane::height_for(3, 600.0), 133.0);
        assert_eq!(SidebarListPane::height_for(50, 600.0), 300.0);
        assert_eq!(SidebarListPane::height_for(50, 601.0), 300.0);
        assert_eq!(SidebarListPane::height_for(3, -4.0), 0.0);
    }

    #[test]
    fn the_heading_the_close_button_and_the_rows_have_fixed_places() {
        let p = pane(3, 133.0);
        assert_eq!(p.divider_rect(), Rect::new(49.0, 300.0, 239.0, 1.0));
        assert_eq!(p.heading_rect(), Rect::new(57.0, 309.0, 223.0, 28.0));
        assert_eq!(
            p.close_rect(),
            Rect::new(57.0 + 223.0 - 28.0, 309.0, 28.0, 28.0)
        );
        assert_eq!(p.rows_view(), Rect::new(49.0, 337.0, 239.0, 96.0));
        assert_eq!(p.row_rect(0), Some(Rect::new(57.0, 337.0, 223.0, 28.0)));
        assert_eq!(p.row_rect(1).unwrap().y, 367.0);
        assert_eq!(p.insert_rect(2), Some(Rect::new(252.0, 397.0, 28.0, 28.0)));
        assert_eq!(p.row_rect(3), None);
        assert_eq!(p.max_scroll(), 0.0);
    }

    #[test]
    fn a_capped_pane_scrolls_its_rows_and_clamps() {
        let p = pane(50, 300.0);
        let view = p.rows_view().height;
        assert_eq!(p.max_scroll(), 50.0 * 28.0 + 49.0 * 2.0 + 8.0 - view);
        assert_eq!(p.clone().with_scroll_y(1e9).scroll_y, p.max_scroll());
        assert_eq!(p.clone().with_scroll_y(f32::NAN).scroll_y, 0.0);
        assert_eq!(p.clone().with_scroll_y(-3.0).scroll_y, 0.0);
        let scrolled = p.with_scroll_y(60.0);
        assert_eq!(scrolled.row_rect(2).unwrap().y, scrolled.rows_view().y);
        // The heading does not move with the rows.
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
        // Row 0 is scrolled above the view, behind the heading: not a hit.
        let hidden = p.row_rect(0).unwrap();
        assert!(hidden.bottom() <= p.rows_view().y);
        assert_eq!(p.hit_test((hidden.x + 10.0, hidden.y + 14.0)), None);
        // The heading text, the gap between rows and outside the pane miss.
        let h = p.heading_rect();
        assert_eq!(p.hit_test((h.x + 10.0, h.y + 14.0)), None);
        assert_eq!(p.hit_test((row.x + 10.0, row.bottom() + 1.0)), None);
        assert_eq!(p.hit_test((10.0, 10.0)), None);
    }
}
