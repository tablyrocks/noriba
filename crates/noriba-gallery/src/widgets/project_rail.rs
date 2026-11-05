//! The always-visible project rail (v0.5.16, issue #90): a 48 DIP column of
//! project tiles that scrolls when they do not fit, with the New Project /
//! Settings / collapse buttons pinned at the bottom under a hairline.
//!
//! The rail draws no card; the enclosing `Sidebar` does. Like the other
//! widgets it is the single source of truth for its children's geometry.

use unicode_segmentation::UnicodeSegmentation;

use crate::primitives::{IconName, Rect, RoundedRect, StrokeSpec, Text, hit_test_rounded_rect};
use crate::tokens::{Palette, Radius, Rgb, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::{
    DotSurface, IconButton, IconButtonSize, IconButtonVariant, RailMotion, StatusDot, bounce,
    bounced_dot_bounds,
};
use noriba_render::{Bounds, Canvas, ClipShape};

/// One project tile.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RailTile {
    pub name: String,
    pub active: bool,
    /// Terminals of this project in `Attention::Waiting` (local + remote).
    pub waiting: usize,
    /// Terminals of this project that finished with errors.
    pub errors: usize,
    /// Terminals of this project that finished successfully (done).
    pub done: usize,
    /// Any terminal of this project runs a command (waiting ones excluded).
    pub running: bool,
    /// #177: an agent in this project is in standby (waiting for input).
    pub agent_idle: bool,
    /// #144: a terminal of this project runs a plain process (not an agent).
    pub process: bool,
    /// A terminal of this project asks for attention (#140).
    pub appeal: bool,
}

/// The status indicator presented by a project rail tile, ordered by priority:
/// 1. `Waiting(usize)`: amber count badge (`palette.attention`)
/// 2. `Error`: red dot (`palette.status_failed`)
/// 3. `Done`: green dot (`palette.status_success`)
/// 4. `Running`: blue running dot (`palette.status_running`)
/// 5. `AgentIdle`: teal standby dot (`palette.agent_idle`) (#177)
/// 6. `Process`: static grey dot (`palette.on_surface_variant`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RailStatusIndicator {
    Waiting(usize),
    Error,
    Done,
    Running,
    AgentIdle,
    Process,
}

impl RailStatusIndicator {
    /// The status dot this indicator shows (#158: one mapping, one palette).
    pub fn dot(self) -> StatusDot {
        match self {
            RailStatusIndicator::Waiting(_) => StatusDot::Waiting,
            RailStatusIndicator::Error => StatusDot::Error,
            RailStatusIndicator::Done => StatusDot::Done,
            RailStatusIndicator::Running => StatusDot::Running,
            RailStatusIndicator::AgentIdle => StatusDot::AgentIdle,
            RailStatusIndicator::Process => StatusDot::Process,
        }
    }

    /// The indicator's color: its dot's on the panel.
    pub fn color(self, palette: &Palette) -> Rgb {
        self.dot().color(palette, DotSurface::Panel)
    }
}

impl RailTile {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Default::default()
        }
    }

    /// #158: whether this tile's dot hops: it appeals and shows a wait, error or
    /// done indicator (running and process never move). The draw path and the
    /// frame scheduler both ask this.
    pub fn bounces(&self) -> bool {
        self.appeal && self.status_indicator().is_some_and(|i| i.dot().bounces())
    }

    /// Resolves the highest-priority status indicator to present for this tile:
    /// 1. `waiting > 0`: amber count badge
    /// 2. `errors > 0`: red dot
    /// 3. `done > 0`: green dot
    /// 4. `running`: blue running dot (`status_running`)
    /// 5. `agent_idle`: teal standby dot (`agent_idle`) (#177)
    /// 6. `process`: static grey dot
    pub fn status_indicator(&self) -> Option<RailStatusIndicator> {
        if self.waiting > 0 {
            Some(RailStatusIndicator::Waiting(self.waiting))
        } else if self.errors > 0 {
            Some(RailStatusIndicator::Error)
        } else if self.done > 0 {
            Some(RailStatusIndicator::Done)
        } else if self.running {
            Some(RailStatusIndicator::Running)
        } else if self.agent_idle {
            Some(RailStatusIndicator::AgentIdle)
        } else if self.process {
            Some(RailStatusIndicator::Process)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectRailHit {
    NewProject,
    Settings,
    Toggle,
    Project(usize),
}

#[derive(Debug, Clone)]
pub struct ProjectRail {
    pub rect: Rect,
    pub tiles: Vec<RailTile>,
    pub scroll_y: f32,
    pub collapsed: bool,
    /// #158: the bounce phase to draw this frame.
    pub motion: Option<RailMotion>,
}

impl ProjectRail {
    /// Rail width.
    pub const WIDTH_PX: f32 = 48.0;
    /// Side of one tile.
    pub const CELL_PX: f32 = 32.0;
    pub const TILE_GAP_PX: f32 = 6.0;
    pub const LIST_TOP_PAD_PX: f32 = 8.0;
    pub const BUTTON_GAP_PX: f32 = 4.0;
    pub const BUTTON_PAD_PX: f32 = 8.0;
    pub const TILE_RADIUS: Radius = Radius::Xs;
    pub const WAIT_DOT_PX: f32 = 14.0;
    pub const RUN_DOT_PX: f32 = 8.0;
    /// Backing disc under the running dot, so it reads on any tile.
    const RUN_HALO_PX: f32 = 12.0;

    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            tiles: Vec::new(),
            scroll_y: 0.0,
            collapsed: false,
            motion: None,
        }
    }

    pub fn with_tiles(mut self, tiles: Vec<RailTile>) -> Self {
        self.tiles = tiles;
        self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll());
        self
    }

    /// Clamps to `0..=max_scroll()`; NaN becomes 0.
    pub fn with_scroll_y(mut self, scroll_y: f32) -> Self {
        let scroll_y = if scroll_y.is_nan() { 0.0 } else { scroll_y };
        self.scroll_y = scroll_y.clamp(0.0, self.max_scroll());
        self
    }

    /// Picks `«` (expanded) or `»` (collapsed) for the toggle button.
    pub fn with_collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }

    /// #158: the bounce phase to draw this frame.
    pub fn with_motion(mut self, motion: Option<RailMotion>) -> Self {
        self.motion = motion;
        self
    }

    fn button_dim() -> f32 {
        IconButtonSize::Md.dim_px()
    }

    /// The bottom band: three buttons, the gaps between them and the pads.
    pub fn button_area(&self) -> Rect {
        let h = Self::BUTTON_PAD_PX * 2.0 + Self::button_dim() * 3.0 + Self::BUTTON_GAP_PX * 2.0;
        let h = h.min(self.rect.height.max(0.0));
        Rect::new(self.rect.x, self.rect.bottom() - h, self.rect.width, h)
    }

    /// The clipped, scrolling area above the buttons.
    pub fn list_rect(&self) -> Rect {
        let bottom = self.button_area().y;
        Rect::new(
            self.rect.x,
            self.rect.y,
            self.rect.width,
            (bottom - self.rect.y).max(0.0),
        )
    }

    /// A 1px line centred on the top edge of the button area.
    pub fn separator(&self) -> Rect {
        Rect::new(
            self.rect.x + (self.rect.width - Self::CELL_PX) / 2.0,
            self.button_area().y - 0.5,
            Self::CELL_PX,
            1.0,
        )
    }

    fn button(&self, slot: usize, icon: IconName, label: &str) -> IconButton {
        let dim = Self::button_dim();
        let step = dim + Self::BUTTON_GAP_PX;
        let rect = Rect::new(
            self.rect.x + (self.rect.width - dim) / 2.0,
            self.button_area().y + Self::BUTTON_PAD_PX + step * slot as f32,
            dim,
            dim,
        );
        IconButton::new(rect, icon)
            .with_size(IconButtonSize::Md)
            .with_variant(IconButtonVariant::Ghost)
            .with_label(label)
    }

    pub fn new_project_button(&self) -> IconButton {
        self.button(0, IconName::Add, "New Project")
    }

    pub fn settings_button(&self) -> IconButton {
        self.button(1, IconName::Settings, "Settings")
    }

    pub fn toggle_button(&self) -> IconButton {
        if self.collapsed {
            self.button(2, IconName::DoubleArrowRight, "Expand Sidebar")
        } else {
            self.button(2, IconName::DoubleArrowLeft, "Collapse Sidebar")
        }
    }

    /// Height of all tiles with the top and bottom pads; 0 without tiles.
    pub fn content_height(&self) -> f32 {
        let n = self.tiles.len();
        if n == 0 {
            return 0.0;
        }
        Self::LIST_TOP_PAD_PX * 2.0 + n as f32 * Self::CELL_PX + (n - 1) as f32 * Self::TILE_GAP_PX
    }

    pub fn max_scroll(&self) -> f32 {
        (self.content_height() - self.list_rect().height).max(0.0)
    }

    /// Offset of tile `index`'s top inside the content (no scroll applied).
    fn content_top(index: usize) -> f32 {
        Self::LIST_TOP_PAD_PX + index as f32 * (Self::CELL_PX + Self::TILE_GAP_PX)
    }

    /// Every tile's rect with the scroll applied; tiles outside the list
    /// are still listed and are clipped by `draw`.
    pub fn tile_rects(&self) -> Vec<Rect> {
        let x = self.rect.x + (self.rect.width - Self::CELL_PX) / 2.0;
        let y0 = self.list_rect().y - self.scroll_y;
        (0..self.tiles.len())
            .map(|i| Rect::new(x, y0 + Self::content_top(i), Self::CELL_PX, Self::CELL_PX))
            .collect()
    }

    pub fn tile_rect(&self, index: usize) -> Option<Rect> {
        self.tile_rects().get(index).copied()
    }

    /// 14px disc centred 3px inside the tile's top-right corner.
    pub fn wait_dot_rect(tile: Rect) -> Rect {
        let s = Self::WAIT_DOT_PX;
        Rect::new(tile.right() - 3.0 - s / 2.0, tile.y + 3.0 - s / 2.0, s, s)
    }

    /// 8px disc centred 2px inside the tile's bottom-right corner.
    pub fn run_dot_rect(tile: Rect) -> Rect {
        let s = Self::RUN_DOT_PX;
        Rect::new(
            tile.right() - 2.0 - s / 2.0,
            tile.bottom() - 2.0 - s / 2.0,
            s,
            s,
        )
    }

    /// The `scroll_y` that brings tile `index` fully into the list, with its
    /// pad; the current one when it already is (an unknown index too).
    pub fn scroll_to_show(&self, index: usize) -> f32 {
        if index >= self.tiles.len() {
            return self.scroll_y;
        }
        let pad = Self::LIST_TOP_PAD_PX;
        let top = Self::content_top(index) - pad;
        let bottom = Self::content_top(index) + Self::CELL_PX + pad;
        let view = self.list_rect().height;
        let s = if top < self.scroll_y {
            top
        } else if bottom > self.scroll_y + view {
            bottom - view
        } else {
            self.scroll_y
        };
        s.clamp(0.0, self.max_scroll())
    }

    /// Buttons first, then tiles; only points inside the list can hit a tile.
    pub fn hit_test(&self, point: (f32, f32)) -> Option<ProjectRailHit> {
        let buttons = [
            (self.new_project_button(), ProjectRailHit::NewProject),
            (self.settings_button(), ProjectRailHit::Settings),
            (self.toggle_button(), ProjectRailHit::Toggle),
        ];
        for (button, hit) in buttons {
            let r = button.rect;
            if hit_test_rounded_rect(&r, Radius::Full.px(r.height), point) {
                return Some(hit);
            }
        }
        let list = self.list_rect();
        if point.0 < list.x
            || point.0 >= list.right()
            || point.1 < list.y
            || point.1 >= list.bottom()
        {
            return None;
        }
        self.tile_rects()
            .into_iter()
            .enumerate()
            .find_map(|(i, r)| {
                hit_test_rounded_rect(&r, Self::TILE_RADIUS.px(r.height), point)
                    .then_some(ProjectRailHit::Project(i))
            })
    }

    /// Tiles (clipped to the list), their dots, the separator and the
    /// buttons. Draws no card.
    pub fn draw(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
        let list = self.list_rect();
        canvas.push_clip(ClipShape::Rect {
            bounds: Bounds::from(list),
            antialiased: true,
        });
        for (tile, rect) in self.tiles.iter().zip(self.tile_rects()) {
            if rect.bottom() <= list.y || rect.y >= list.bottom() {
                continue;
            }
            draw_tile(canvas, fonts, palette, rect, tile, self.motion);
        }
        canvas.pop_clip();

        disc(canvas, self.separator(), palette.outline_variant, 1.0);
        self.new_project_button().draw(canvas, fonts, palette);
        self.settings_button().draw(canvas, fonts, palette);
        self.toggle_button().draw(canvas, fonts, palette);
    }
}

/// The tile's label: its first two graphemes after leading whitespace, the
/// first one upper-cased when it is an ASCII letter.
pub fn tile_label(name: &str) -> String {
    let mut out = String::new();
    for (i, g) in name.trim_start().graphemes(true).take(2).enumerate() {
        if i == 0 {
            out.push_str(&g.to_ascii_uppercase());
        } else {
            out.push_str(g);
        }
    }
    out
}

/// The count shown in the waiting dot: `1`..`9`, then `9+`.
pub fn wait_dot_text(waiting: usize) -> String {
    if waiting > 9 {
        "9+".to_string()
    } else {
        waiting.to_string()
    }
}

fn centered_text(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    rect: Rect,
    text: String,
    style: TextStyle,
    color: Rgb,
) {
    let lh = style.line_height_px();
    Text::new(
        Rect::new(rect.x, rect.y + (rect.height - lh) / 2.0, rect.width, lh),
        text,
        style,
        color,
    )
    .centered()
    .draw(canvas, fonts);
}

/// A filled `Radius::Full` shape: a circle, or a plain line when 1px tall.
fn disc(canvas: &mut dyn Canvas, rect: Rect, color: Rgb, alpha: f32) {
    RoundedRect {
        rect,
        radius: Radius::Full,
        fill: Some((color, alpha)),
        stroke: None,
    }
    .draw(canvas);
}

/// How much of the 7 px hop the rail keeps: the first tile's count disc sits 3 px inside the
/// list top, so a full hop would be clipped; 0.5 keeps the whole disc inside the list.
const RAIL_HOP_SCALE: f32 = 0.5;

fn draw_tile(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    rect: Rect,
    tile: &RailTile,
    motion: Option<RailMotion>,
) {
    let (fill, border, color) = if tile.active {
        (
            Some((palette.surface_secondary_subtle, 1.0)),
            palette.secondary_soft,
            palette.on_primary_soft,
        )
    } else {
        (None, palette.primary_soft, palette.on_surface_variant)
    };
    RoundedRect {
        rect,
        radius: ProjectRail::TILE_RADIUS,
        fill,
        stroke: Some(StrokeSpec {
            color: border,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(canvas);
    centered_text(
        canvas,
        fonts,
        rect,
        tile_label(&tile.name),
        TextStyle::LabelMd,
        color,
    );

    // #158: only an appealing wait / error / done mark hops; running and process never move.
    let hop = motion.and_then(|m| m.bounce).filter(|_| tile.bounces());
    match tile.status_indicator() {
        Some(RailStatusIndicator::Waiting(count)) => {
            let dy = hop.map_or(0.0, |p| bounce(p).dy * RAIL_HOP_SCALE);
            let mut dot = ProjectRail::wait_dot_rect(rect);
            dot.y += dy;
            disc(
                canvas,
                dot,
                RailStatusIndicator::Waiting(count).color(palette),
                1.0,
            );
            centered_text(
                canvas,
                fonts,
                dot,
                wait_dot_text(count),
                TextStyle::LabelXs,
                palette.on_primary,
            );
        }
        Some(indicator) => {
            let b = hop.map(bounce);
            let dy = b.map_or(0.0, |b| b.dy * RAIL_HOP_SCALE);
            let dot = ProjectRail::run_dot_rect(rect);
            let halo = ProjectRail::RUN_HALO_PX;
            let center = (dot.x + dot.width / 2.0, dot.y + dot.height / 2.0);
            disc(
                canvas,
                Rect::new(
                    center.0 - halo / 2.0,
                    center.1 + dy - halo / 2.0,
                    halo,
                    halo,
                ),
                palette.surface,
                1.0,
            );
            // The status dot's own geometry (squash anchored on its bottom edge, like the
            // rows' dot), with the rail's shorter hop.
            let d = bounced_dot_bounds(center, dot.width, b, RAIL_HOP_SCALE);
            disc(
                canvas,
                Rect::new(d.left, d.top, d.right - d.left, d.bottom - d.top),
                indicator.color(palette),
                1.0,
            );
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::{BOUNCE_HOP, BOUNCE_PERIOD, MotionPhase};
    use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
    use std::rc::Rc;

    fn rail(n: usize, height: f32) -> ProjectRail {
        ProjectRail::new(Rect::new(0.0, 0.0, 48.0, height)).with_tiles(
            (0..n)
                .map(|i| RailTile {
                    name: format!("p{i}"),
                    active: i == 0,
                    waiting: 0,
                    errors: 0,
                    done: 0,
                    running: false,
                    agent_idle: false,
                    process: false,
                    appeal: false,
                })
                .collect(),
        )
    }

    #[test]
    fn rail_tile_presents_highest_priority_status_indicator() {
        let palette = Palette::cool_dark();
        let mut tile = RailTile {
            done: 1,
            running: true,
            ..Default::default()
        };
        // Done dot displays green
        assert_eq!(tile.status_indicator(), Some(RailStatusIndicator::Done));
        assert_eq!(
            tile.status_indicator().unwrap().color(&palette),
            palette.status_success
        );

        // If errors > 0, errors display red
        tile.errors = 1;
        assert_eq!(tile.status_indicator(), Some(RailStatusIndicator::Error));
        assert_eq!(
            tile.status_indicator().unwrap().color(&palette),
            palette.status_failed
        );

        // If waiting > 0, amber count badge wins
        tile.waiting = 2;
        assert_eq!(
            tile.status_indicator(),
            Some(RailStatusIndicator::Waiting(2))
        );
        assert_eq!(
            tile.status_indicator().unwrap().color(&palette),
            palette.attention
        );
    }

    #[test]
    fn tile_label_is_the_first_two_graphemes_with_an_ascii_initial_upper_cased() {
        assert_eq!(tile_label("noriba"), "No");
        assert_eq!(tile_label("tsukune"), "Ts");
        assert_eq!(tile_label("tably-site"), "Ta");
        assert_eq!(tile_label("つくね"), "つく");
        assert_eq!(tile_label("x"), "X");
        assert_eq!(tile_label(""), "");
        assert_eq!(tile_label("  beta"), "Be");
        assert_eq!(tile_label("e\u{301}cole"), "E\u{301}c");
    }

    #[test]
    fn wait_dot_text_caps_at_nine_plus() {
        assert_eq!(wait_dot_text(1), "1");
        assert_eq!(wait_dot_text(9), "9");
        assert_eq!(wait_dot_text(10), "9+");
    }

    #[test]
    fn tiles_stack_from_the_top_pad_with_six_px_gaps() {
        let t = rail(3, 600.0).tile_rects();
        assert_eq!(t[0], Rect::new(8.0, 8.0, 32.0, 32.0));
        assert_eq!(t[1].y, 8.0 + 32.0 + 6.0);
        assert_eq!(t[2].y, 8.0 + 2.0 * 38.0);
    }

    #[test]
    fn the_button_area_is_three_md_buttons_at_the_bottom_with_a_separator_above() {
        let r = rail(1, 600.0);
        let area = r.button_area();
        assert_eq!(area.height, 8.0 + 36.0 * 3.0 + 4.0 * 2.0 + 8.0);
        assert_eq!(area.bottom(), 600.0);
        assert_eq!(
            r.new_project_button().rect,
            Rect::new(6.0, area.y + 8.0, 36.0, 36.0)
        );
        assert_eq!(r.settings_button().rect.y, area.y + 8.0 + 40.0);
        assert_eq!(r.toggle_button().rect.y, area.y + 8.0 + 80.0);
        assert_eq!(r.separator(), Rect::new(8.0, area.y - 0.5, 32.0, 1.0));
        assert_eq!(r.list_rect().bottom(), area.y);
    }

    #[test]
    fn toggle_button_icon_follows_collapsed() {
        assert_eq!(
            rail(1, 600.0).toggle_button().icon,
            IconName::DoubleArrowLeft
        );
        assert_eq!(
            rail(1, 600.0).with_collapsed(true).toggle_button().icon,
            IconName::DoubleArrowRight
        );
    }

    #[test]
    fn max_scroll_is_zero_while_tiles_fit_and_the_overflow_otherwise() {
        assert_eq!(rail(3, 600.0).max_scroll(), 0.0);
        let r = rail(20, 400.0);
        assert_eq!(r.max_scroll(), r.content_height() - r.list_rect().height);
        assert_eq!(r.clone().with_scroll_y(10_000.0).scroll_y, r.max_scroll());
    }

    #[test]
    fn with_scroll_y_maps_nan_to_zero() {
        assert_eq!(rail(20, 400.0).with_scroll_y(f32::NAN).scroll_y, 0.0);
    }

    #[test]
    fn scrolling_moves_the_tiles_up_and_scroll_to_show_brings_one_into_view() {
        let r = rail(20, 400.0);
        let y0 = r.tile_rects()[0].y;
        assert_eq!(r.clone().with_scroll_y(38.0).tile_rects()[0].y, y0 - 38.0);
        let s = r.scroll_to_show(19);
        let shown = r.clone().with_scroll_y(s);
        let t = shown.tile_rects()[19];
        assert!(t.y >= shown.list_rect().y && t.bottom() <= shown.list_rect().bottom());
        assert_eq!(r.scroll_to_show(0), 0.0, "already visible: unchanged");
    }

    #[test]
    fn activating_a_project_below_the_fold_scrolls_its_tile_into_view() {
        let r = rail(20, 400.0);
        assert_eq!(r.scroll_to_show(19), r.max_scroll());
    }

    #[test]
    fn dots_sit_on_the_tile_corners() {
        let tile = Rect::new(8.0, 8.0, 32.0, 32.0);
        assert_eq!(
            ProjectRail::wait_dot_rect(tile),
            Rect::new(30.0, 4.0, 14.0, 14.0)
        );
        assert_eq!(
            ProjectRail::run_dot_rect(tile),
            Rect::new(34.0, 34.0, 8.0, 8.0)
        );
    }

    #[test]
    fn hit_test_finds_tiles_buttons_and_nothing_in_the_gaps() {
        let r = rail(2, 600.0);
        let c = |rect: Rect| (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        assert_eq!(
            r.hit_test(c(r.tile_rects()[1])),
            Some(ProjectRailHit::Project(1))
        );
        assert_eq!(
            r.hit_test(c(r.new_project_button().rect)),
            Some(ProjectRailHit::NewProject)
        );
        assert_eq!(
            r.hit_test(c(r.settings_button().rect)),
            Some(ProjectRailHit::Settings)
        );
        assert_eq!(
            r.hit_test(c(r.toggle_button().rect)),
            Some(ProjectRailHit::Toggle)
        );
        assert_eq!(r.hit_test((24.0, 8.0 + 32.0 + 3.0)), None, "the gap");
        assert_eq!(r.hit_test((24.0, r.separator().y)), None);
    }

    #[test]
    fn two_projects_with_the_same_label_keep_their_own_cells() {
        let r = ProjectRail::new(Rect::new(0.0, 0.0, 48.0, 600.0)).with_tiles(vec![
            RailTile {
                name: "tably-site".into(),
                active: false,
                waiting: 0,
                errors: 0,
                done: 0,
                running: false,
                agent_idle: false,
                process: false,
                appeal: false,
            },
            RailTile {
                name: "tably-api".into(),
                active: true,
                waiting: 0,
                errors: 0,
                done: 0,
                running: false,
                agent_idle: false,
                process: false,
                appeal: false,
            },
        ]);
        assert_eq!(tile_label(&r.tiles[0].name), tile_label(&r.tiles[1].name));
        assert_eq!(r.tile_rects().len(), 2);
        assert_eq!(
            r.hit_test((24.0, 8.0 + 38.0 + 16.0)),
            Some(ProjectRailHit::Project(1))
        );
    }

    #[test]
    fn a_tile_scrolled_out_of_the_list_is_not_a_hit() {
        let r = rail(20, 400.0).with_scroll_y(10_000.0);
        assert_eq!(r.hit_test((24.0, 8.0 + 16.0 - r.scroll_y)), None);
        let last = r.tile_rects()[19];
        assert_eq!(
            r.hit_test((24.0, last.y + 16.0)),
            Some(ProjectRailHit::Project(19))
        );
    }

    fn draw_rail(r: &ProjectRail) -> Vec<DrawCmd> {
        let mut canvas = RecordingCanvas::new(1.0);
        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
        r.draw(&mut canvas, &fonts, &Palette::cool_dark());
        canvas.cmds
    }

    fn topmost_round_rect_near(cmds: &[DrawCmd], near: Rect) -> Rect {
        let (cx, cy) = (near.x + near.width / 2.0, near.y + near.height / 2.0);
        cmds.iter()
            .filter_map(|c| match c {
                DrawCmd::FillRoundedRect { bounds, .. }
                    if ((bounds.left + bounds.right) / 2.0 - cx).abs() <= 1.0
                        && ((bounds.top + bounds.bottom) / 2.0 - cy).abs() <= 1.0 =>
                {
                    Some(Rect::new(
                        bounds.left,
                        bounds.top,
                        bounds.right - bounds.left,
                        bounds.bottom - bounds.top,
                    ))
                }
                _ => None,
            })
            .next_back()
            .expect("a disc near the rect")
    }

    fn count_strokes(cmds: &[DrawCmd]) -> usize {
        cmds.iter()
            .filter(|c| {
                matches!(
                    c,
                    DrawCmd::StrokeRoundedRect { .. } | DrawCmd::StrokeArc { .. }
                )
            })
            .count()
    }

    /// Bounds of the last filled rounded rect whose width is `width` (+-1).
    fn disc_of_width(cmds: &[DrawCmd], width: f32) -> Bounds {
        cmds.iter()
            .rev()
            .find_map(|c| match c {
                DrawCmd::FillRoundedRect { bounds, .. }
                    if ((bounds.right - bounds.left) - width).abs() <= 1.0 =>
                {
                    Some(*bounds)
                }
                _ => None,
            })
            .expect("a disc of that width")
    }

    /// The phase where the hop peaks (keyframe 0.42 of the hop).
    fn peak_phase() -> MotionPhase {
        MotionPhase(0.42 * BOUNCE_HOP.as_secs_f32() / BOUNCE_PERIOD.as_secs_f32())
    }

    fn bouncing() -> Option<RailMotion> {
        Some(RailMotion {
            bounce: Some(peak_phase()),
        })
    }

    #[test]
    fn an_appealing_done_tile_bounces_its_dot() {
        let mut r = rail(1, 600.0);
        r.tiles[0].done = 1;
        r.tiles[0].appeal = true;
        let still = disc_of_width(&draw_rail(&r.clone().with_motion(None)), 8.0);
        let hop = disc_of_width(&draw_rail(&r.with_motion(bouncing())), 8.0);
        let rise = still.top - hop.top;
        assert!(
            rise > 3.0 && rise <= 7.0 * RAIL_HOP_SCALE + 1.0,
            "dot rose {rise}"
        );
    }

    #[test]
    fn an_appealing_running_tile_bounces_its_dot() {
        let mut r = rail(1, 600.0);
        r.tiles[0].running = true;
        r.tiles[0].appeal = true;
        let still = disc_of_width(&draw_rail(&r.clone().with_motion(None)), 8.0);
        let hop = disc_of_width(&draw_rail(&r.with_motion(bouncing())), 8.0);
        let rise = still.top - hop.top;
        assert!(
            rise > 3.0 && rise <= 7.0 * RAIL_HOP_SCALE + 1.0,
            "dot rose {rise}"
        );
    }

    #[test]
    fn a_process_tile_dot_is_still_even_with_motion() {
        let mut r = rail(1, 600.0);
        r.tiles[0].process = true;
        r.tiles[0].appeal = true;
        let still = draw_rail(&r.clone().with_motion(None));
        let hop = draw_rail(&r.with_motion(bouncing()));
        assert_eq!(still, hop);
    }

    #[test]
    fn a_quiet_done_tile_dot_is_still_even_with_motion() {
        let mut r = rail(1, 600.0);
        r.tiles[0].done = 1;
        let still = draw_rail(&r.clone().with_motion(None));
        let hop = draw_rail(&r.with_motion(bouncing()));
        assert_eq!(still, hop);
    }

    #[test]
    fn an_appealing_wait_count_disc_bounces_with_its_digits() {
        let mut r = rail(1, 600.0);
        r.tiles[0].waiting = 2;
        r.tiles[0].appeal = true;
        let still = draw_rail(&r.clone().with_motion(None));
        let hop = draw_rail(&r.with_motion(bouncing()));
        let (d0, d1) = (disc_of_width(&still, 14.0), disc_of_width(&hop, 14.0));
        let dy = d1.top - d0.top;
        assert!(dy < -3.0, "disc rose {dy}");
        let digit = |cmds: &[DrawCmd]| {
            cmds.iter()
                .rev()
                .find_map(|c| match c {
                    DrawCmd::Text { text, bounds, .. } if text == "2" => Some(*bounds),
                    _ => None,
                })
                .expect("the count digit")
        };
        let (t0, t1) = (digit(&still), digit(&hop));
        assert!(((t1.top - t0.top) - dy).abs() < 1e-3, "digits move with it");
    }

    #[test]
    fn the_rail_draws_no_ripple_stroke() {
        for (waiting, done, errors, running) in [
            (2, 0, 0, false),
            (0, 1, 0, false),
            (0, 0, 1, false),
            (0, 0, 0, true),
        ] {
            let mut r = rail(1, 600.0);
            r.tiles[0].waiting = waiting;
            r.tiles[0].done = done;
            r.tiles[0].errors = errors;
            r.tiles[0].running = running;
            r.tiles[0].appeal = true;
            let cmds = draw_rail(&r.with_motion(bouncing()));
            let strokes = cmds
                .iter()
                .filter(|c| matches!(c, DrawCmd::StrokeRoundedRect { .. }))
                .count();
            assert_eq!(strokes, 1, "only the tile border");
            assert_eq!(count_strokes(&cmds), 1);
        }
    }

    #[test]
    fn the_hop_stays_inside_the_list_clip() {
        let mut r = rail(1, 600.0);
        r.tiles[0].waiting = 2;
        r.tiles[0].appeal = true;
        let list = r.list_rect();
        let hop = draw_rail(&r.with_motion(bouncing()));
        let disc = disc_of_width(&hop, 14.0);
        assert!(disc.top >= list.y, "the first tile's disc is not clipped");
    }

    #[test]
    fn motion_none_draws_exactly_what_v0_5_26_drew() {
        let mut r = rail(1, 600.0);
        r.tiles[0].running = true;
        r.tiles[0].appeal = true;
        let plain = draw_rail(&r.clone().with_motion(None));
        assert_eq!(count_strokes(&plain), 1, "only the tile border");
    }

    #[test]
    fn process_dot_ranks_below_running_and_never_moves() {
        let t = RailTile {
            process: true,
            ..Default::default()
        };
        assert_eq!(t.status_indicator(), Some(RailStatusIndicator::Process));
        let both = RailTile {
            process: true,
            running: true,
            ..Default::default()
        };
        assert_eq!(both.status_indicator(), Some(RailStatusIndicator::Running));
        let waiting = RailTile {
            process: true,
            waiting: 1,
            ..Default::default()
        };
        assert_eq!(
            waiting.status_indicator(),
            Some(RailStatusIndicator::Waiting(1))
        );

        let mut r = rail(1, 600.0);
        r.tiles[0].process = true;
        r.tiles[0].appeal = true;
        let r = r.with_motion(bouncing());
        let cmds = draw_rail(&r);
        let dot = topmost_round_rect_near(&cmds, ProjectRail::run_dot_rect(r.tile_rects()[0]));
        assert!(
            (dot.width - ProjectRail::RUN_DOT_PX).abs() < 0.01,
            "a process dot keeps its resting size"
        );
    }

    #[test]
    fn agent_idle_dot_ranks_between_running_and_process_on_tile() {
        let mut t = RailTile {
            agent_idle: true,
            process: true,
            ..Default::default()
        };
        assert_eq!(t.status_indicator(), Some(RailStatusIndicator::AgentIdle));
        assert_eq!(t.status_indicator().unwrap().dot(), StatusDot::AgentIdle);
        t.running = true;
        assert_eq!(t.status_indicator(), Some(RailStatusIndicator::Running));
    }

    #[test]
    fn each_indicator_is_a_status_dot_in_its_panel_color() {
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        for (indicator, dot) in [
            (RailStatusIndicator::Waiting(3), StatusDot::Waiting),
            (RailStatusIndicator::Error, StatusDot::Error),
            (RailStatusIndicator::Done, StatusDot::Done),
            (RailStatusIndicator::Running, StatusDot::Running),
            (RailStatusIndicator::AgentIdle, StatusDot::AgentIdle),
            (RailStatusIndicator::Process, StatusDot::Process),
        ] {
            assert_eq!(indicator.dot(), dot);
            assert_eq!(
                indicator.color(&palette),
                dot.color(&palette, DotSurface::Panel)
            );
            let bounces = RailTile {
                waiting: usize::from(dot == StatusDot::Waiting),
                errors: usize::from(dot == StatusDot::Error),
                done: usize::from(dot == StatusDot::Done),
                running: dot == StatusDot::Running,
                agent_idle: dot == StatusDot::AgentIdle,
                process: dot == StatusDot::Process,
                appeal: true,
                ..Default::default()
            }
            .bounces();
            assert_eq!(
                bounces,
                dot.bounces(),
                "{dot:?}: the tile hops like the dot"
            );
        }
    }

    #[test]
    fn the_tile_dot_is_the_shared_status_dot_with_half_the_hop() {
        let mut r = rail(1, 600.0);
        r.tiles[0].done = 1;
        r.tiles[0].appeal = true;
        let r = r.with_motion(bouncing());
        let tile = r.tile_rects()[0];
        let dot = ProjectRail::run_dot_rect(tile);
        let center = (dot.x + dot.width / 2.0, dot.y + dot.height / 2.0);
        let hop = disc_of_width(&draw_rail(&r), 8.0);
        let expected = bounced_dot_bounds(
            center,
            dot.width,
            Some(bounce(peak_phase())),
            RAIL_HOP_SCALE,
        );
        assert_eq!(hop, expected);
    }
}
