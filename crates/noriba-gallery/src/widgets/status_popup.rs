//! #144: the tray status popup — sections of terminal rows plus an "Open noriba" footer, drawn
//! into a native popup surface the platform layer hosts (spec §4.3). Pure and OS-independent:
//! it knows no `TerminalId`, rows are addressed by their flat index across the sections.
//! The App builds a `StatusPopup` from its summary and calls `draw` / `hit_test`.

use crate::primitives::{Rect, RoundedRect, StrokeSpec, Text, TextAlign, TruncateMode};
use crate::text_layout::{TextMeasure, end_truncate};
use crate::tokens::{Palette, Radius, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::status_badges::{
    BADGE_SIZE_PX, BadgeKind, DotSurface, StatusDot, draw_mark, draw_status_dot,
};
use crate::widgets::status_motion::DotMotion;
use noriba_render::{Bounds, Canvas, ClipShape, HAlign, TextRun, VAlign};

/// Width of the popup (DIP).
pub const POPUP_WIDTH_DIP: f32 = 360.0;
/// The popup grows with its content up to this share of the work area, then scrolls.
pub const POPUP_MAX_HEIGHT_RATIO: f32 = 0.7;

const PAD: f32 = 10.0;
const HEADER_H: f32 = 26.0;
const ROW_H: f32 = 34.0;
const ROW_TWO_LINE_H: f32 = 48.0;
const SEPARATOR_H: f32 = 9.0;
const FOOTER_H: f32 = 36.0;
const ALL_QUIET_H: f32 = 34.0;
/// Inside a row: left inset of the mark, and the gap after the mark / before the age.
const ROW_INSET: f32 = 8.0;
const BADGE_GAP: f32 = 8.0;
const TEXT_LINE_H: f32 = 20.0;
const HOST_PILL_H: f32 = 16.0;
const HOST_PILL_PAD: f32 = 5.0;
const HOST_PILL_MAX_TEXT_W: f32 = 96.0;
const HOST_GAP: f32 = 6.0;
/// Weight of a row's title: the "bold body" of the mockup.
const TITLE_WEIGHT: u16 = 700;

/// What a row shows left of its title (#158): the status dot, or the glyph mark of a terminal
/// without a status (dead, bell, stale).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupMark {
    Dot(StatusDot),
    Badge(BadgeKind),
}

/// One terminal row.
#[derive(Clone, Debug, PartialEq)]
pub struct StatusPopupRow {
    pub mark: PopupMark,
    /// `"{project} / {terminal}"`.
    pub title: String,
    /// The host tag of a remote terminal.
    pub host: Option<String>,
    /// The small grey second line; a row with one is two lines tall.
    pub detail: Option<String>,
    /// Right-aligned age (wait rows).
    pub age: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StatusPopupSection {
    pub header: String,
    pub rows: Vec<StatusPopupRow>,
}

/// The popup's content. No sections means "All quiet".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatusPopup {
    pub sections: Vec<StatusPopupSection>,
}

/// Something the pointer or the keyboard can address: a row by flat index, or the footer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupItem {
    Row(usize),
    OpenNoriba,
}

/// The transient state a host passes to `draw`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PopupInteraction {
    pub hover: Option<PopupItem>,
    pub selected: Option<PopupItem>,
    pub scroll: f32,
}

/// One item's unscrolled rect, and the top edge scrolling must reveal for it (a section's first
/// row brings its header along, the footer its separator).
struct Entry {
    item: PopupItem,
    rect: Rect,
    reveal_top: f32,
}

/// The whole popup at one width, unscrolled.
struct Layout {
    entries: Vec<Entry>,
    /// (section index, header rect)
    headers: Vec<(usize, Rect)>,
    /// y of each separator band
    separators: Vec<f32>,
    all_quiet: Option<Rect>,
    content_h: f32,
}

fn row_height(row: &StatusPopupRow) -> f32 {
    if row.detail.is_some() {
        ROW_TWO_LINE_H
    } else {
        ROW_H
    }
}

impl StatusPopup {
    fn layout(&self, width: f32) -> Layout {
        let w = (width - PAD * 2.0).max(0.0);
        let mut l = Layout {
            entries: Vec::new(),
            headers: Vec::new(),
            separators: Vec::new(),
            all_quiet: None,
            content_h: 0.0,
        };
        let mut y = PAD;
        let mut flat = 0;
        for (si, section) in self.sections.iter().enumerate() {
            if si > 0 {
                l.separators.push(y);
                y += SEPARATOR_H;
            }
            let header_y = y;
            l.headers.push((si, Rect::new(PAD, y, w, HEADER_H)));
            y += HEADER_H;
            for (ri, row) in section.rows.iter().enumerate() {
                let h = row_height(row);
                l.entries.push(Entry {
                    item: PopupItem::Row(flat),
                    rect: Rect::new(PAD, y, w, h),
                    reveal_top: if ri == 0 { header_y } else { y },
                });
                flat += 1;
                y += h;
            }
        }
        if self.sections.is_empty() {
            l.all_quiet = Some(Rect::new(PAD, y, w, ALL_QUIET_H));
            y += ALL_QUIET_H;
        }
        l.separators.push(y);
        l.entries.push(Entry {
            item: PopupItem::OpenNoriba,
            rect: Rect::new(PAD, y + SEPARATOR_H, w, FOOTER_H),
            reveal_top: y,
        });
        l.content_h = y + SEPARATOR_H + FOOTER_H + PAD;
        l
    }

    /// The full height before the cap (`POPUP_MAX_HEIGHT_RATIO` of the work area).
    pub fn content_height(&self) -> f32 {
        self.layout(POPUP_WIDTH_DIP).content_h
    }

    pub fn row_count(&self) -> usize {
        self.sections.iter().map(|s| s.rows.len()).sum()
    }

    /// Every item's rect at `width`, shifted up by `scroll`.
    pub fn item_rects(&self, width: f32, scroll: f32) -> Vec<(PopupItem, Rect)> {
        self.layout(width)
            .entries
            .into_iter()
            .map(|e| {
                let mut r = e.rect;
                r.y -= scroll;
                (e.item, r)
            })
            .collect()
    }

    /// The item under (`x`, `y`) in a popup of `size` scrolled by `scroll`; `None` outside it.
    pub fn hit_test(&self, size: (f32, f32), scroll: f32, x: f32, y: f32) -> Option<PopupItem> {
        if x < 0.0 || y < 0.0 || x >= size.0 || y >= size.1 {
            return None;
        }
        self.item_rects(size.0, scroll)
            .into_iter()
            .find(|(_, r)| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height)
            .map(|(item, _)| item)
    }

    fn flat_rows(&self) -> Vec<&StatusPopupRow> {
        self.sections.iter().flat_map(|s| s.rows.iter()).collect()
    }

    /// Draw the popup into the viewport `size` (the platform surface), scrolled by `ui.scroll`.
    pub fn draw(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        size: (f32, f32),
        ui: &PopupInteraction,
    ) {
        let layout = self.layout(size.0);
        let viewport = Bounds::new(0.0, 0.0, size.0, size.1);
        canvas.fill_rect(viewport, palette.surface.with_alpha(1.0));

        let clipped = layout.content_h > size.1;
        if clipped {
            canvas.push_clip(ClipShape::Rect {
                bounds: viewport,
                antialiased: true,
            });
        }
        let visible = |r: &Rect| r.y + r.height > 0.0 && r.y < size.1;
        let shifted = |r: Rect| Rect::new(r.x, r.y - ui.scroll, r.width, r.height);

        for &(si, rect) in &layout.headers {
            let rect = shifted(rect);
            if visible(&rect) {
                Text::new(
                    Rect::new(rect.x + 6.0, rect.y + 8.0, rect.width - 12.0, 14.0),
                    self.sections[si].header.clone(),
                    TextStyle::LabelSm,
                    palette.on_surface_variant,
                )
                .with_truncate(TruncateMode::End)
                .draw(canvas, fonts);
            }
        }
        if let Some(rect) = layout.all_quiet {
            let rect = shifted(rect);
            Text::new(
                Rect::new(
                    rect.x + ROW_INSET,
                    rect.y + 7.0,
                    rect.width - ROW_INSET * 2.0,
                    20.0,
                ),
                "All quiet",
                TextStyle::BodyMd,
                palette.on_surface_variant,
            )
            .with_truncate(TruncateMode::End)
            .draw(canvas, fonts);
        }
        for &y in &layout.separators {
            let y = y - ui.scroll + SEPARATOR_H / 2.0;
            if y >= 0.0 && y < size.1 {
                canvas.fill_rect(
                    Bounds::new(PAD, y, size.0 - PAD, y + 1.0),
                    palette.outline_variant.with_alpha(1.0),
                );
            }
        }

        let rows = self.flat_rows();
        for entry in &layout.entries {
            let rect = shifted(entry.rect);
            if !visible(&rect) {
                continue;
            }
            let selected = ui.selected == Some(entry.item);
            let hovered = ui.hover == Some(entry.item);
            draw_item_background(canvas, palette, rect, selected, hovered);
            match entry.item {
                PopupItem::Row(i) => draw_row(canvas, fonts, palette, rect, rows[i], selected),
                PopupItem::OpenNoriba => {
                    let color = if selected {
                        palette.on_primary_soft
                    } else if hovered {
                        palette.on_surface
                    } else {
                        palette.on_surface_variant
                    };
                    Text::new(
                        Rect::new(
                            rect.x + ROW_INSET,
                            rect.y + 8.0,
                            rect.width - ROW_INSET * 2.0,
                            20.0,
                        ),
                        "Open noriba",
                        TextStyle::BodyMd,
                        color,
                    )
                    .with_truncate(TruncateMode::End)
                    .draw(canvas, fonts);
                }
            }
        }
        if clipped {
            canvas.pop_clip();
        }
        // The window border stays put while the content scrolls under it.
        canvas.stroke_rect(
            Bounds::new(0.5, 0.5, (size.0 - 0.5).max(0.5), (size.1 - 0.5).max(0.5)),
            palette.outline_variant.with_alpha(1.0),
            1.0,
        );
    }
}

/// The fills `TerminalListItem` gives its rows: Active (selected) wins over Hover.
fn draw_item_background(
    canvas: &mut dyn Canvas,
    palette: &Palette,
    rect: Rect,
    selected: bool,
    hovered: bool,
) {
    let (fill, stroke) = if selected {
        (
            Some((palette.surface_secondary_subtle, 1.0)),
            Some(StrokeSpec {
                color: palette.secondary_soft,
                alpha: 1.0,
                width_px: 1.0,
            }),
        )
    } else if hovered {
        (Some((palette.surface_subtle, 0.6)), None)
    } else {
        return;
    };
    RoundedRect {
        rect,
        radius: Radius::Sm,
        fill,
        stroke,
    }
    .draw(canvas);
}

fn draw_row(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    rect: Rect,
    row: &StatusPopupRow,
    selected: bool,
) {
    let title_top = rect.y + if row.detail.is_some() { 5.0 } else { 7.0 };
    let left = rect.x + ROW_INSET;
    let title_color = if selected {
        palette.on_primary_soft
    } else {
        palette.on_surface
    };
    let slot = Rect::new(left, title_top + 2.0, BADGE_SIZE_PX, BADGE_SIZE_PX);
    match row.mark {
        PopupMark::Dot(dot) => draw_status_dot(
            canvas,
            palette,
            (slot.x + slot.width / 2.0, slot.y + slot.height / 2.0),
            dot,
            DotSurface::Panel,
            DotMotion::default(),
        ),
        PopupMark::Badge(kind) => draw_mark(canvas, fonts, slot, kind, title_color),
    }
    let text_x = left + BADGE_SIZE_PX + BADGE_GAP;
    let right = rect.right() - ROW_INSET;

    // The age sits at the right edge of the title line.
    let mut title_right = right;
    if let Some(age) = &row.age {
        let age_w = fonts.measure(TextStyle::BodySm, age).ceil() + 2.0;
        Text::new(
            Rect::new(right - age_w, title_top + 1.0, age_w, 18.0),
            age.clone(),
            TextStyle::BodySm,
            palette.on_surface_variant,
        )
        .with_align(TextAlign::Trailing)
        .with_truncate(TruncateMode::End)
        .draw(canvas, fonts);
        title_top_right_gap(&mut title_right, right - age_w);
    }

    // The host pill follows the title; the title gives it room.
    let pill = row.host.as_ref().map(|host| {
        let text_w = fonts
            .measure(TextStyle::LabelSm, host)
            .ceil()
            .min(HOST_PILL_MAX_TEXT_W);
        (host, text_w)
    });
    let pill_room = pill.map_or(0.0, |(_, w)| w + HOST_PILL_PAD * 2.0 + HOST_GAP);
    let title_w_max = (title_right - text_x - pill_room).max(0.0);
    // A hand-built run because no `TextStyle` is bold; the weighted handle is cached in `UiFonts`.
    let font = fonts.weighted_text_font(TextStyle::BodyMd, TITLE_WEIGHT);
    let measure = |s: &str| {
        fonts
            .loader()
            .measure(font, s)
            .unwrap_or_else(|_| s.chars().count() as f32 * 8.0)
    };
    let shown = end_truncate(&row.title, title_w_max, measure);
    let shown_w = measure(&shown);
    canvas.draw_text(&TextRun {
        text: &shown,
        font,
        bounds: Bounds::from(Rect::new(text_x, title_top, title_w_max, TEXT_LINE_H)),
        color: title_color.with_alpha(1.0),
        h_align: HAlign::Leading,
        v_align: VAlign::Top,
        wrap: false,
        clip: true,
        color_glyphs: true,
    });
    if let Some((host, text_w)) = pill {
        let pill_rect = Rect::new(
            text_x + shown_w + HOST_GAP,
            title_top + (TEXT_LINE_H - HOST_PILL_H) / 2.0,
            text_w + HOST_PILL_PAD * 2.0,
            HOST_PILL_H,
        );
        // The Active fill is `surface_secondary_subtle` too, so the pill takes the other tint there.
        let tint = if selected {
            palette.surface_subtle
        } else {
            palette.surface_secondary_subtle
        };
        RoundedRect {
            rect: pill_rect,
            radius: Radius::Xs,
            fill: Some((tint, 1.0)),
            stroke: None,
        }
        .draw(canvas);
        Text::new(
            Rect::new(pill_rect.x + HOST_PILL_PAD, pill_rect.y + 1.0, text_w, 14.0),
            host.clone(),
            TextStyle::LabelSm,
            palette.on_surface_variant,
        )
        .with_truncate(TruncateMode::End)
        .draw(canvas, fonts);
    }
    if let Some(detail) = &row.detail {
        Text::new(
            Rect::new(text_x, rect.y + 25.0, (right - text_x).max(0.0), 18.0),
            detail.clone(),
            TextStyle::BodySm,
            palette.on_surface_variant,
        )
        .with_truncate(TruncateMode::End)
        .draw(canvas, fonts);
    }
}

/// Stop the title short of the age by one gap.
fn title_top_right_gap(title_right: &mut f32, age_left: f32) {
    *title_right = age_left - BADGE_GAP;
}

/// Move the selection by `delta` over `Row(0)..Row(row_count - 1)` then `OpenNoriba`, clamping at
/// both ends. With nothing selected, Down picks the first item and Up the last.
pub fn move_selection(
    current: Option<PopupItem>,
    row_count: usize,
    delta: i32,
) -> Option<PopupItem> {
    let footer = row_count;
    let pos = |i: Option<PopupItem>| -> Option<usize> {
        i.map(|i| match i {
            PopupItem::Row(r) => r.min(footer),
            PopupItem::OpenNoriba => footer,
        })
    };
    let next = match pos(current) {
        None if delta >= 0 => 0,
        None => footer,
        Some(p) => (p as i64 + delta as i64).clamp(0, footer as i64) as usize,
    };
    Some(if next >= footer {
        PopupItem::OpenNoriba
    } else {
        PopupItem::Row(next)
    })
}

/// `scroll` clamped to `0 ..= content - viewport_h` (0 when the content fits).
pub fn clamp_scroll(popup: &StatusPopup, viewport_h: f32, scroll: f32) -> f32 {
    scroll.clamp(0.0, (popup.content_height() - viewport_h).max(0.0))
}

/// The scroll that brings `item` into a viewport of `size` with the least movement; a section's
/// first row also shows its header.
pub fn scroll_to_reveal(
    popup: &StatusPopup,
    size: (f32, f32),
    scroll: f32,
    item: PopupItem,
) -> f32 {
    let layout = popup.layout(size.0);
    let Some(entry) = layout.entries.iter().find(|e| e.item == item) else {
        return clamp_scroll(popup, size.1, scroll);
    };
    let bottom = entry.rect.y + entry.rect.height;
    let wanted = if entry.reveal_top < scroll {
        entry.reveal_top
    } else if bottom > scroll + size.1 {
        // The footer is followed by padding the user never needs to see first.
        bottom - size.1
    } else {
        scroll
    };
    clamp_scroll(popup, size.1, wanted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives::Rect;
    use crate::tokens::Palette;
    use crate::ui_fonts::UiFonts;
    use crate::widgets::status_badges::STATUS_DOT_PX;
    use noriba_render::{DrawCmd, FakeFontLoader, Paint, RecordingCanvas};
    use std::rc::Rc;

    fn row(title: &str, detail: Option<&str>) -> StatusPopupRow {
        StatusPopupRow {
            mark: PopupMark::Dot(StatusDot::Waiting),
            title: title.to_string(),
            host: None,
            detail: detail.map(str::to_string),
            age: None,
        }
    }

    fn section(header: &str, rows: Vec<StatusPopupRow>) -> StatusPopupSection {
        StatusPopupSection {
            header: header.to_string(),
            rows,
        }
    }

    /// Two rows (the first two-line), one row, two rows (the last two-line).
    fn popup_2_1_2() -> StatusPopup {
        StatusPopup {
            sections: vec![
                section(
                    "Waiting · 2",
                    vec![row("a / one", Some("Allow?")), row("a / two", None)],
                ),
                section("Agent working · 1", vec![row("b / three", None)]),
                section(
                    "Other · 2",
                    vec![row("c / four", None), row("c / five", Some("exited 1"))],
                ),
            ],
        }
    }

    fn many_rows(n: usize) -> StatusPopup {
        StatusPopup {
            sections: vec![section(
                "Other · 30",
                (0..n).map(|i| row(&format!("p / t{i}"), None)).collect(),
            )],
        }
    }

    fn fonts() -> (UiFonts, Palette) {
        (
            UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts"),
            Palette::for_theme(noriba_config::AppTheme::default()),
        )
    }

    fn texts(c: &RecordingCanvas) -> Vec<String> {
        c.cmds
            .iter()
            .filter_map(|d| match d {
                DrawCmd::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn empty_popup_shows_all_quiet_and_open_noriba() {
        let p = StatusPopup::default();
        assert_eq!(p.row_count(), 0);
        // padding 10 + All quiet 34 + separator 9 + footer 36 + padding 10.
        assert_eq!(p.content_height(), 99.0);
        let rects = p.item_rects(360.0, 0.0);
        assert_eq!(
            rects,
            vec![(PopupItem::OpenNoriba, Rect::new(10.0, 53.0, 340.0, 36.0))]
        );
        let (fonts, palette) = fonts();
        let mut c = RecordingCanvas::new(1.0);
        p.draw(
            &mut c,
            &fonts,
            &palette,
            (360.0, 99.0),
            &PopupInteraction::default(),
        );
        let t = texts(&c);
        assert!(t.contains(&"All quiet".to_string()), "{t:?}");
        assert!(t.contains(&"Open noriba".to_string()), "{t:?}");
    }

    #[test]
    fn sections_stack_with_headers_and_two_line_rows() {
        let p = popup_2_1_2();
        assert_eq!(p.row_count(), 5);
        let rects = p.item_rects(360.0, 0.0);
        let ys: Vec<(PopupItem, f32, f32)> =
            rects.iter().map(|(i, r)| (*i, r.y, r.height)).collect();
        assert_eq!(
            ys,
            vec![
                // 10 pad, 26 header.
                (PopupItem::Row(0), 36.0, 48.0),
                (PopupItem::Row(1), 84.0, 34.0),
                // 118 + 9 separator + 26 header.
                (PopupItem::Row(2), 153.0, 34.0),
                // 187 + 9 + 26.
                (PopupItem::Row(3), 222.0, 34.0),
                (PopupItem::Row(4), 256.0, 48.0),
                // 304 + 9 separator.
                (PopupItem::OpenNoriba, 313.0, 36.0),
            ]
        );
        assert!(rects.iter().all(|(_, r)| r.x == 10.0 && r.width == 340.0));
        assert_eq!(p.content_height(), 349.0 + 10.0);
    }

    #[test]
    fn hit_test_finds_rows_footer_and_outside() {
        let p = popup_2_1_2();
        let size = (360.0, 400.0);
        assert_eq!(p.hit_test(size, 0.0, 100.0, 40.0), Some(PopupItem::Row(0)));
        assert_eq!(p.hit_test(size, 0.0, 100.0, 100.0), Some(PopupItem::Row(1)));
        assert_eq!(
            p.hit_test(size, 0.0, 100.0, 320.0),
            Some(PopupItem::OpenNoriba)
        );
        // A section header, the padding and beyond the window are not items.
        assert_eq!(p.hit_test(size, 0.0, 100.0, 15.0), None);
        assert_eq!(p.hit_test(size, 0.0, 2.0, 40.0), None);
        assert_eq!(p.hit_test(size, 0.0, 100.0, -1.0), None);
        assert_eq!(p.hit_test(size, 0.0, 361.0, 40.0), None);
        assert_eq!(p.hit_test((360.0, 200.0), 0.0, 100.0, 320.0), None);
    }

    #[test]
    fn move_selection_walks_rows_then_footer_and_clamps() {
        let r = |i| Some(PopupItem::Row(i));
        assert_eq!(move_selection(None, 3, 1), r(0));
        assert_eq!(move_selection(None, 3, -1), Some(PopupItem::OpenNoriba));
        assert_eq!(move_selection(r(0), 3, 1), r(1));
        assert_eq!(move_selection(r(2), 3, 1), Some(PopupItem::OpenNoriba));
        assert_eq!(
            move_selection(Some(PopupItem::OpenNoriba), 3, 1),
            Some(PopupItem::OpenNoriba)
        );
        assert_eq!(move_selection(Some(PopupItem::OpenNoriba), 3, -1), r(2));
        assert_eq!(move_selection(r(0), 3, -1), r(0));
        // No rows: only the footer exists.
        assert_eq!(move_selection(None, 0, 1), Some(PopupItem::OpenNoriba));
        assert_eq!(
            move_selection(Some(PopupItem::OpenNoriba), 0, -1),
            Some(PopupItem::OpenNoriba)
        );
    }

    #[test]
    fn content_taller_than_the_cap_scrolls() {
        let p = many_rows(30);
        // 10 + 26 + 30 * 34 + 9 + 36 + 10.
        assert_eq!(p.content_height(), 1111.0);
        assert_eq!(clamp_scroll(&p, 400.0, -5.0), 0.0);
        assert_eq!(clamp_scroll(&p, 400.0, 10_000.0), 711.0);
        assert_eq!(clamp_scroll(&p, 400.0, 100.0), 100.0);
        // Shorter than the viewport: nothing to scroll.
        assert_eq!(clamp_scroll(&many_rows(2), 400.0, 50.0), 0.0);
        // The hit test honours the scroll.
        let size = (360.0, 400.0);
        assert_eq!(p.hit_test(size, 100.0, 50.0, 10.0), Some(PopupItem::Row(2)));
        assert_eq!(p.hit_test(size, 0.0, 50.0, 40.0), Some(PopupItem::Row(0)));
        let rects = p.item_rects(360.0, 100.0);
        assert_eq!(rects[0].1.y, 36.0 - 100.0);
    }

    #[test]
    fn selection_moves_scroll_to_reveal() {
        let p = many_rows(30);
        let size = (360.0, 400.0);
        // Already visible: unchanged.
        assert_eq!(scroll_to_reveal(&p, size, 0.0, PopupItem::Row(3)), 0.0);
        // Below the viewport: its bottom edge meets the viewport bottom.
        // Row(20) spans 716 .. 750.
        assert_eq!(scroll_to_reveal(&p, size, 0.0, PopupItem::Row(20)), 350.0);
        // Above the viewport: the first row brings its section header along.
        assert_eq!(scroll_to_reveal(&p, size, 300.0, PopupItem::Row(0)), 10.0);
        // A later row only needs its own top edge.
        assert_eq!(scroll_to_reveal(&p, size, 300.0, PopupItem::Row(2)), 104.0);
        // The footer reveals up to its own bottom edge, not the trailing padding.
        assert_eq!(
            scroll_to_reveal(&p, size, 0.0, PopupItem::OpenNoriba),
            701.0
        );
    }

    /// Counts `font` calls: a real backend (CoreText) creates a new font object per call.
    struct CountingLoader {
        inner: FakeFontLoader,
        font_calls: std::cell::Cell<usize>,
    }

    impl noriba_render::FontLoader for CountingLoader {
        fn register_bundled(&self, ttf: &[&'static [u8]]) -> Result<(), noriba_render::FontError> {
            self.inner.register_bundled(ttf)
        }
        fn font(
            &self,
            desc: &noriba_render::FontDescriptor,
        ) -> Result<noriba_render::FontHandle, noriba_render::FontError> {
            self.font_calls.set(self.font_calls.get() + 1);
            self.inner.font(desc)
        }
        fn terminal_font(
            &self,
            family: &str,
            size_dip: f32,
        ) -> Result<noriba_render::FontHandle, noriba_render::FontError> {
            self.inner.terminal_font(family, size_dip)
        }
        fn metrics(&self, font: noriba_render::FontHandle) -> noriba_render::FontMetrics {
            self.inner.metrics(font)
        }
        fn measure(
            &self,
            font: noriba_render::FontHandle,
            text: &str,
        ) -> Result<f32, noriba_render::FontError> {
            self.inner.measure(font, text)
        }
        fn system_families(&self) -> Result<Vec<String>, noriba_render::FontError> {
            self.inner.system_families()
        }
    }

    #[test]
    fn drawing_again_resolves_no_new_fonts() {
        let loader = Rc::new(CountingLoader {
            inner: FakeFontLoader::new(),
            font_calls: std::cell::Cell::new(0),
        });
        let fonts = UiFonts::new(loader.clone()).expect("ui fonts");
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        let p = popup_2_1_2();
        let draw = || {
            let mut c = RecordingCanvas::new(1.0);
            p.draw(
                &mut c,
                &fonts,
                &palette,
                (360.0, p.content_height()),
                &PopupInteraction::default(),
            );
        };
        draw();
        let after_first = loader.font_calls.get();
        draw();
        assert_eq!(loader.font_calls.get(), after_first);
    }

    #[test]
    fn draw_uses_theme_tokens_and_truncates() {
        let (fonts, palette) = fonts();
        let long = "x".repeat(200);
        let p = StatusPopup {
            sections: vec![section(
                "Waiting · 2",
                vec![
                    StatusPopupRow {
                        mark: PopupMark::Dot(StatusDot::Waiting),
                        title: long.clone(),
                        host: Some("penkichi".into()),
                        detail: Some("Allow?".into()),
                        age: Some("3m".into()),
                    },
                    row("short / one", None),
                ],
            )],
        };
        let mut c = RecordingCanvas::new(1.0);
        let ui = PopupInteraction {
            selected: Some(PopupItem::Row(1)),
            hover: Some(PopupItem::OpenNoriba),
            scroll: 0.0,
        };
        p.draw(&mut c, &fonts, &palette, (360.0, p.content_height()), &ui);
        let t = texts(&c);
        // One text per title; the long one is elided with an ellipsis.
        assert_eq!(t.iter().filter(|s| s.contains("short / one")).count(), 1);
        assert!(!t.contains(&long));
        assert!(
            t.iter().any(|s| s.starts_with('x') && s.ends_with('…')),
            "{t:?}"
        );
        for expected in ["Waiting · 2", "penkichi", "Allow?", "3m", "Open noriba"] {
            assert!(t.contains(&expected.to_string()), "{expected} in {t:?}");
        }
        // The selected row is filled with the Active fill from the theme.
        let active = format!(
            "{:?}",
            noriba_render::Paint::Solid(palette.surface_secondary_subtle.with_alpha(1.0))
        );
        assert!(
            c.cmds.iter().any(|d| matches!(
                d,
                DrawCmd::FillRoundedRect { paint, .. } if format!("{paint:?}") == active
            )),
            "no Active fill"
        );
        // A tall popup in a short viewport clips to it.
        let mut clipped = RecordingCanvas::new(1.0);
        many_rows(30).draw(
            &mut clipped,
            &fonts,
            &palette,
            (360.0, 400.0),
            &PopupInteraction::default(),
        );
        assert!(
            clipped
                .cmds
                .iter()
                .any(|d| matches!(d, DrawCmd::PushClip(_)))
        );
    }

    #[test]
    fn popup_rows_draw_a_dot_or_a_mark_never_an_emoji() {
        let (fonts, palette) = fonts();
        let with = |mark| StatusPopupRow {
            mark,
            ..row("p / t", None)
        };
        let p = StatusPopup {
            sections: vec![section(
                "Error · 2",
                vec![
                    with(PopupMark::Dot(StatusDot::Failed)),
                    with(PopupMark::Badge(BadgeKind::Bell)),
                ],
            )],
        };
        let mut c = RecordingCanvas::new(1.0);
        p.draw(
            &mut c,
            &fonts,
            &palette,
            (360.0, p.content_height()),
            &PopupInteraction::default(),
        );
        // The dot row: one 8 px disc in the panel colour of the dot, inside the 16 px slot.
        let failed = Paint::Solid(palette.status_failed.with_alpha(1.0));
        let discs: Vec<_> = c
            .cmds
            .iter()
            .filter_map(|d| match d {
                DrawCmd::FillRoundedRect { bounds, paint, .. } if *paint == failed => Some(*bounds),
                _ => None,
            })
            .collect();
        assert_eq!(discs.len(), 1, "{:?}", c.cmds);
        let rect = p.item_rects(360.0, 0.0)[0].1;
        let disc = discs[0];
        assert_eq!(disc.right - disc.left, STATUS_DOT_PX);
        assert!(
            disc.left >= rect.x + ROW_INSET && disc.right <= rect.x + ROW_INSET + BADGE_SIZE_PX
        );
        // The mark row: its monochrome glyph without colour glyphs.
        let bell = BadgeKind::Bell.mark_glyph().0.to_string();
        assert!(
            c.cmds.iter().any(|d| matches!(
                d,
                DrawCmd::Text { text, color_glyphs: false, .. } if *text == bell
            )),
            "no bell glyph in {:?}",
            c.cmds
        );
        // No emoji anywhere: every text is the row copy or a private-use icon glyph.
        for d in &c.cmds {
            if let DrawCmd::Text { text, .. } = d {
                assert!(
                    text.chars().all(|ch| ch.is_ascii()
                        || ch == '·'
                        || ('\u{E000}'..='\u{F8FF}').contains(&ch)),
                    "{text:?}"
                );
            }
        }
    }
}
