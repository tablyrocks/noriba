//! The sidebar's list panel (v0.5.16, issue #90): the active project's
//! terminals under a heading, then the terminals of other projects that need
//! attention under an `ELSEWHERE` heading, with its own vertical scroll.
//!
//! The panel draws no card; the enclosing `Sidebar` does. It is the single
//! source of truth for the geometry of its headings and rows.

use crate::primitives::{Icon, IconName, Rect, Text};
use crate::text_layout::{TextMeasure, middle_truncate};
use crate::tokens::{Palette, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::TerminalListItem;
use noriba_render::{Bounds, Canvas, ClipShape};

/// One titled group of terminal rows.
#[derive(Debug, Clone)]
pub struct PanelSection {
    pub heading: String,
    pub items: Vec<TerminalListItem>,
    /// #375: the project has a PC that does not connect; a warning mark follows the heading text.
    pub attention: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarPanelHit {
    /// Row `n` of the current project's section.
    Current(usize),
    /// Row `n` of the ELSEWHERE section.
    Elsewhere(usize),
}

#[derive(Debug, Clone)]
pub struct SidebarPanel {
    pub rect: Rect,
    pub current: Option<PanelSection>,
    pub elsewhere: Option<PanelSection>,
    pub scroll_y: f32,
}

impl SidebarPanel {
    /// Pad above the first heading, below the last row and left / right of rows.
    pub const PAD_PX: f32 = 8.0;
    pub const HEADING_PX: f32 = 24.0;
    pub const ROW_GAP_PX: f32 = 2.0;
    pub const SECTION_GAP_PX: f32 = 12.0;
    /// #375: side of the warning mark after a heading, and the gap before it.
    pub const HEADING_MARK_PX: f32 = 12.0;
    pub const HEADING_MARK_GAP_PX: f32 = 4.0;

    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            current: None,
            elsewhere: None,
            scroll_y: 0.0,
        }
    }

    pub fn with_current(mut self, section: PanelSection) -> Self {
        self.current = Some(section);
        self.scroll_y = self.clamp_scroll(self.scroll_y);
        self
    }

    pub fn with_elsewhere(mut self, section: PanelSection) -> Self {
        self.elsewhere = Some(section);
        self.scroll_y = self.clamp_scroll(self.scroll_y);
        self
    }

    /// Clamps to `0..=max_scroll()`; NaN becomes 0.
    pub fn with_scroll_y(mut self, scroll_y: f32) -> Self {
        self.scroll_y = self.clamp_scroll(scroll_y);
        self
    }

    fn clamp_scroll(&self, y: f32) -> f32 {
        if y.is_nan() {
            return 0.0;
        }
        y.clamp(0.0, self.max_scroll())
    }

    /// Content-space top of each present section's heading, in order, with
    /// its row count: `(is_elsewhere, heading_top, item_count)`.
    fn layout(&self) -> Vec<(bool, f32, usize)> {
        let mut out = Vec::new();
        let mut y = Self::PAD_PX;
        for (elsewhere, section) in [(false, &self.current), (true, &self.elsewhere)] {
            let Some(s) = section else { continue };
            if !out.is_empty() {
                y += Self::SECTION_GAP_PX;
            }
            out.push((elsewhere, y, s.items.len()));
            y += Self::HEADING_PX + rows_height(s.items.len());
        }
        out
    }

    /// Height of everything with the top and bottom pads; 0 without sections.
    pub fn content_height(&self) -> f32 {
        match self.layout().last() {
            None => 0.0,
            Some(&(_, top, n)) => top + Self::HEADING_PX + rows_height(n) + Self::PAD_PX,
        }
    }

    pub fn max_scroll(&self) -> f32 {
        (self.content_height() - self.rect.height).max(0.0)
    }

    fn section(&self, elsewhere: bool) -> Option<&PanelSection> {
        if elsewhere {
            self.elsewhere.as_ref()
        } else {
            self.current.as_ref()
        }
    }

    fn heading_top(&self, elsewhere: bool) -> Option<f32> {
        self.layout()
            .into_iter()
            .find(|&(e, _, _)| e == elsewhere)
            .map(|(_, top, _)| top)
    }

    /// Content-space top of row `index` of a section.
    fn row_top(&self, elsewhere: bool, index: usize) -> Option<f32> {
        let s = self.section(elsewhere)?;
        if index >= s.items.len() {
            return None;
        }
        let top = self.heading_top(elsewhere)?;
        Some(
            top + Self::HEADING_PX
                + index as f32 * (TerminalListItem::HEIGHT_PX + Self::ROW_GAP_PX),
        )
    }

    fn row_width(&self) -> f32 {
        (self.rect.width - Self::PAD_PX * 2.0).max(0.0)
    }

    /// A section's heading band with the scroll applied.
    pub fn heading_rect(&self, elsewhere: bool) -> Option<Rect> {
        let top = self.heading_top(elsewhere)?;
        Some(Rect::new(
            self.rect.x + Self::PAD_PX,
            self.rect.y + top - self.scroll_y,
            self.row_width(),
            Self::HEADING_PX,
        ))
    }

    /// #375: where `draw` puts a section's warning mark (scroll applied); `None` without the section or
    /// without its `attention` flag. The host's hit region for the mark reads the same rect, so the two
    /// never disagree.
    pub fn heading_mark_rect(&self, elsewhere: bool, measure: &impl TextMeasure) -> Option<Rect> {
        let section = self.section(elsewhere)?;
        let band = self.heading_rect(elsewhere)?;
        heading_layout(band, &section.heading, section.attention, measure).1
    }

    /// A row's rect with the scroll applied; rows outside `rect` are still
    /// listed and are clipped by `draw`.
    pub fn item_rect(&self, hit: SidebarPanelHit) -> Option<Rect> {
        let (elsewhere, index) = split(hit);
        let top = self.row_top(elsewhere, index)?;
        Some(Rect::new(
            self.rect.x + Self::PAD_PX,
            self.rect.y + top - self.scroll_y,
            self.row_width(),
            TerminalListItem::HEIGHT_PX,
        ))
    }

    /// The `scroll_y` that brings the row fully into view with its pad; the
    /// current one when it already is (an unknown row too).
    pub fn scroll_to_show(&self, hit: SidebarPanelHit) -> f32 {
        let (elsewhere, index) = split(hit);
        let Some(row_top) = self.row_top(elsewhere, index) else {
            return self.scroll_y;
        };
        let top = row_top - Self::PAD_PX;
        let bottom = row_top + TerminalListItem::HEIGHT_PX + Self::PAD_PX;
        let view = self.rect.height;
        let s = if top < self.scroll_y {
            top
        } else if bottom > self.scroll_y + view {
            bottom - view
        } else {
            self.scroll_y
        };
        self.clamp_scroll(s)
    }

    /// Rows only: headings, gaps and anything outside `rect` miss.
    pub fn hit_test(&self, point: (f32, f32)) -> Option<SidebarPanelHit> {
        let r = self.rect;
        if point.0 < r.x || point.0 >= r.right() || point.1 < r.y || point.1 >= r.bottom() {
            return None;
        }
        for (elsewhere, _, n) in self.layout() {
            for i in 0..n {
                let hit = if elsewhere {
                    SidebarPanelHit::Elsewhere(i)
                } else {
                    SidebarPanelHit::Current(i)
                };
                let Some(row) = self.item_rect(hit) else {
                    continue;
                };
                if point.0 >= row.x
                    && point.0 < row.right()
                    && point.1 >= row.y
                    && point.1 < row.bottom()
                {
                    return Some(hit);
                }
            }
        }
        None
    }

    /// Headings and rows, clipped to `rect`. Draws no card.
    pub fn draw(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
        let view = self.rect;
        canvas.push_clip(ClipShape::Rect {
            bounds: Bounds::from(view),
            antialiased: true,
        });
        for (elsewhere, _, _) in self.layout() {
            let Some(section) = self.section(elsewhere) else {
                continue;
            };
            if let Some(h) = self.heading_rect(elsewhere)
                && h.bottom() > view.y
                && h.y < view.bottom()
            {
                let style = TextStyle::LabelSm;
                let lh = style.line_height_px();
                let (text_w, mark) = heading_layout(h, &section.heading, section.attention, fonts);
                Text::new(
                    Rect::new(h.x, h.y + (h.height - lh) / 2.0, text_w, lh),
                    section.heading.clone(),
                    style,
                    palette.on_surface_variant,
                )
                .draw(canvas, fonts);
                if let Some(mark) = mark {
                    Icon::new(mark, IconName::Warning, mark.width, palette.attention)
                        .draw(canvas, fonts);
                }
            }
            for (i, item) in section.items.iter().enumerate() {
                let hit = if elsewhere {
                    SidebarPanelHit::Elsewhere(i)
                } else {
                    SidebarPanelHit::Current(i)
                };
                let Some(rect) = self.item_rect(hit) else {
                    continue;
                };
                if rect.bottom() <= view.y || rect.y >= view.bottom() {
                    continue;
                }
                let mut item = item.clone();
                item.rect = rect;
                item.draw(canvas, fonts, palette);
            }
        }
        canvas.pop_clip();
    }
}

/// #375: where a heading's text and its warning mark go. Without a mark the text takes the whole
/// band. With one, the text is cut (the same middle `…` as without a mark) to what the mark leaves,
/// and the mark follows the text as drawn: `(text box width, mark rect)`.
fn heading_layout(
    band: Rect,
    heading: &str,
    attention: bool,
    measure: &impl TextMeasure,
) -> (f32, Option<Rect>) {
    if !attention {
        return (band.width, None);
    }
    let size = SidebarPanel::HEADING_MARK_PX;
    let box_w = (band.width - size - SidebarPanel::HEADING_MARK_GAP_PX).max(0.0);
    let style = TextStyle::LabelSm;
    let shown = middle_truncate(heading, box_w, |c| measure.measure(style, c));
    let x = band.x + measure.measure(style, &shown) + SidebarPanel::HEADING_MARK_GAP_PX;
    let mark = Rect::new(x, band.y + (band.height - size) / 2.0, size, size);
    (box_w, Some(mark))
}

fn split(hit: SidebarPanelHit) -> (bool, usize) {
    match hit {
        SidebarPanelHit::Current(i) => (false, i),
        SidebarPanelHit::Elsewhere(i) => (true, i),
    }
}

/// Height of `n` stacked rows with the gaps between them; 0 for none.
fn rows_height(n: usize) -> f32 {
    if n == 0 {
        return 0.0;
    }
    n as f32 * TerminalListItem::HEIGHT_PX + (n - 1) as f32 * SidebarPanel::ROW_GAP_PX
}

/// `"NORIBA · 5"`: ASCII letters upper-cased, everything else kept.
pub fn heading_text(name: &str, count: usize) -> String {
    format!("{} · {count}", name.to_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(name: &str, n: usize) -> PanelSection {
        PanelSection {
            heading: heading_text(name, n),
            attention: false,
            items: (0..n)
                .map(|i| TerminalListItem::new(Rect::default(), format!("t{i}")))
                .collect(),
        }
    }

    #[test]
    fn heading_text_upper_cases_ascii_and_appends_the_count() {
        assert_eq!(heading_text("noriba", 5), "NORIBA · 5");
        assert_eq!(heading_text("つくね", 1), "つくね · 1");
    }

    #[test]
    fn rows_follow_the_heading_and_the_second_section_starts_after_a_gap() {
        let p = SidebarPanel::new(Rect::new(49.0, 0.0, 239.0, 600.0))
            .with_current(section("noriba", 2))
            .with_elsewhere(section("ELSEWHERE", 1));
        assert_eq!(
            p.heading_rect(false),
            Some(Rect::new(57.0, 8.0, 223.0, 24.0))
        );
        assert_eq!(
            p.item_rect(SidebarPanelHit::Current(0)),
            Some(Rect::new(57.0, 32.0, 223.0, 34.0))
        );
        assert_eq!(
            p.item_rect(SidebarPanelHit::Current(1)).unwrap().y,
            32.0 + 36.0
        );
        assert_eq!(p.heading_rect(true).unwrap().y, 32.0 + 36.0 + 34.0 + 12.0);
        assert_eq!(
            p.content_height(),
            8.0 + 24.0 + 34.0 + 2.0 + 34.0 + 12.0 + 24.0 + 34.0 + 8.0
        );
    }

    #[test]
    fn an_empty_project_has_no_heading_and_no_rows() {
        let p = SidebarPanel::new(Rect::new(49.0, 0.0, 239.0, 600.0));
        assert_eq!(p.content_height(), 0.0);
        assert_eq!(p.max_scroll(), 0.0);
        assert_eq!(p.heading_rect(false), None);
        assert_eq!(p.hit_test((100.0, 20.0)), None);
    }

    #[test]
    fn elsewhere_alone_starts_at_the_top() {
        let p = SidebarPanel::new(Rect::new(49.0, 0.0, 239.0, 600.0))
            .with_elsewhere(section("ELSEWHERE", 1));
        assert_eq!(p.heading_rect(true).unwrap().y, 8.0);
        assert_eq!(p.heading_rect(false), None);
    }

    #[test]
    fn the_panel_scrolls_and_clamps_and_scroll_to_show_targets_a_row() {
        let p = SidebarPanel::new(Rect::new(49.0, 0.0, 239.0, 200.0))
            .with_current(section("noriba", 10));
        assert!(p.max_scroll() > 0.0);
        assert_eq!(p.clone().with_scroll_y(1e9).scroll_y, p.max_scroll());
        let s = p.scroll_to_show(SidebarPanelHit::Current(9));
        let r = p
            .clone()
            .with_scroll_y(s)
            .item_rect(SidebarPanelHit::Current(9))
            .unwrap();
        assert!(r.bottom() <= 200.0 && r.y >= 0.0);
        assert_eq!(
            p.scroll_to_show(SidebarPanelHit::Current(99)),
            p.scroll_y,
            "unknown row: unchanged"
        );
    }

    #[test]
    fn with_scroll_y_maps_nan_and_negatives_to_zero() {
        let p = SidebarPanel::new(Rect::new(49.0, 0.0, 239.0, 200.0))
            .with_current(section("noriba", 10));
        assert_eq!(p.clone().with_scroll_y(f32::NAN).scroll_y, 0.0);
        assert_eq!(p.with_scroll_y(-5.0).scroll_y, 0.0);
    }

    #[test]
    fn hit_test_names_the_section_and_index_and_misses_headings() {
        let p = SidebarPanel::new(Rect::new(49.0, 0.0, 239.0, 600.0))
            .with_current(section("noriba", 1))
            .with_elsewhere(section("ELSEWHERE", 2));
        let c = |r: Rect| (r.x + 20.0, r.y + 17.0);
        assert_eq!(
            p.hit_test(c(p.item_rect(SidebarPanelHit::Elsewhere(1)).unwrap())),
            Some(SidebarPanelHit::Elsewhere(1))
        );
        assert_eq!(p.hit_test(c(p.heading_rect(true).unwrap())), None);
        assert_eq!(p.hit_test((100.0, 1_000.0)), None);
    }

    #[test]
    fn a_row_scrolled_outside_the_panel_is_not_a_hit() {
        let p = SidebarPanel::new(Rect::new(49.0, 100.0, 239.0, 200.0))
            .with_current(section("noriba", 10))
            .with_scroll_y(1e9);
        let first = p.item_rect(SidebarPanelHit::Current(0)).unwrap();
        assert!(first.bottom() <= p.rect.y);
        assert_eq!(p.hit_test((first.x + 20.0, first.y + 17.0)), None);
        let last = p.item_rect(SidebarPanelHit::Current(9)).unwrap();
        assert_eq!(
            p.hit_test((last.x + 20.0, last.y + 17.0)),
            Some(SidebarPanelHit::Current(9))
        );
    }

    /// A measurer where every character is `w` wide: truncation is exact and visible.
    struct PerChar(f32);
    impl TextMeasure for PerChar {
        fn measure(&self, _style: TextStyle, text: &str) -> f32 {
            text.chars().count() as f32 * self.0
        }
    }

    #[test]
    fn a_heading_without_the_mark_keeps_the_whole_band() {
        let band = Rect::new(57.0, 8.0, 223.0, 24.0);
        assert_eq!(
            heading_layout(band, "NORIBA · 5", false, &PerChar(7.0)),
            (223.0, None)
        );
    }

    #[test]
    fn the_heading_mark_follows_a_short_heading_inside_the_band() {
        let band = Rect::new(57.0, 8.0, 223.0, 24.0);
        let (w, mark) = heading_layout(band, "NORIBA · 5", true, &PerChar(7.0));
        let mark = mark.expect("mark");
        assert_eq!(w, 223.0 - 12.0 - 4.0);
        // 10 characters of 7 px, a 4 px gap.
        assert_eq!(mark.x, 57.0 + 70.0 + 4.0);
        assert!(mark.right() <= band.right());
        assert_eq!(mark.y + mark.height / 2.0, band.y + band.height / 2.0);
    }

    #[test]
    fn a_long_heading_is_cut_with_an_ellipsis_before_the_mark() {
        let band = Rect::new(57.0, 8.0, 223.0, 24.0);
        let heading = heading_text("a-very-long-project-name-that-cannot-fit-in-the-band", 12);
        let m = PerChar(7.0);
        let (w, mark) = heading_layout(band, &heading, true, &m);
        let mark = mark.expect("mark");
        let shown = middle_truncate(&heading, w, |c| m.measure(TextStyle::LabelSm, c));
        assert!(shown.contains('…'), "{shown}");
        assert!(shown.ends_with("· 12"), "the count survives: {shown}");
        // The text as drawn ends before the mark, and the mark stays in the band.
        assert!(57.0 + m.measure(TextStyle::LabelSm, &shown) < mark.x);
        assert!(mark.right() <= band.right());
        // Without the mark the same heading gets 16 px more.
        let plain = middle_truncate(&heading, band.width, |c| m.measure(TextStyle::LabelSm, c));
        assert!(plain.chars().count() > shown.chars().count());
    }

    #[test]
    fn heading_mark_rect_is_the_rect_draw_uses_and_absent_without_the_flag() {
        let m = PerChar(7.0);
        let mut flagged = section("noriba", 1);
        flagged.attention = true;
        let p = SidebarPanel::new(Rect::new(49.0, 0.0, 239.0, 300.0))
            .with_current(flagged)
            .with_elsewhere(section("ELSEWHERE", 1));
        let band = p.heading_rect(false).expect("band");
        let (_, expected) = heading_layout(band, "NORIBA · 1", true, &m);
        assert_eq!(p.heading_mark_rect(false, &m), expected);
        assert!(p.heading_mark_rect(false, &m).is_some());
        assert_eq!(p.heading_mark_rect(true, &m), None, "unflagged section");
        let none = SidebarPanel::new(Rect::new(49.0, 0.0, 239.0, 300.0));
        assert_eq!(none.heading_mark_rect(false, &m), None, "no section");
    }

    #[test]
    fn a_panel_draws_the_warning_glyph_after_its_heading_only_when_flagged() {
        use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        let fonts = UiFonts::new(std::rc::Rc::new(FakeFontLoader::new())).expect("ui fonts");
        let glyphs = |attention: bool| {
            let mut s = section("noriba", 1);
            s.attention = attention;
            let p = SidebarPanel::new(Rect::new(49.0, 0.0, 239.0, 300.0)).with_current(s);
            let mut canvas = RecordingCanvas::new(1.0);
            p.draw(&mut canvas, &fonts, &palette);
            canvas
                .cmds
                .iter()
                .filter(|c| matches!(c, DrawCmd::Text { text, .. } if text == "\u{e002}"))
                .count()
        };
        assert_eq!(glyphs(true), 1);
        assert_eq!(glyphs(false), 0);
    }
}
