//! The always-visible project rail (v0.5.16, issue #90): a 48 DIP column of
//! project tiles that scrolls when they do not fit, with the New Project /
//! Settings / collapse buttons pinned at the bottom under a hairline.
//!
//! The rail draws no card; the enclosing `Sidebar` does. Like the other
//! widgets it is the single source of truth for its children's geometry.

use unicode_segmentation::UnicodeSegmentation;

use crate::primitives::{
    Icon, IconName, Rect, RoundedRect, StrokeSpec, Text, hit_test_rounded_rect,
};
use crate::tokens::{Palette, Radius, Rgb, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::{
    DotSurface, IconButton, IconButtonSize, IconButtonVariant, RailMotion, StatusDot, bounce,
    bounced_dot_bounds, draw_working_spinner,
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
    /// #375: a PC of this project does not connect (its passcode does not match, or it failed twice
    /// in a row): a small warning mark at the tile's top-left corner, apart from the status marks.
    pub attention: bool,
}

/// The status indicator presented by a project rail tile, ordered by priority:
/// 1. `Waiting(usize)`: amber count badge (`palette.attention`)
/// 2. `Error`: red dot (`palette.status_failed`)
/// 3. `Done`: green dot (`palette.status_success`)
/// 4. `Running`: blue running dot (`palette.status_running`)
/// 5. `AgentIdle`: static blue standby dot (`palette.status_running`) (#177)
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

    /// #158, #177: whether this tile's dot hops: it appeals and shows an indicator
    /// whose dot bounces (waiting, error and done hop; a running tile spins instead (#272);
    /// agent_idle and process never move). The draw path and the frame scheduler both ask this.
    pub fn bounces(&self) -> bool {
        self.appeal && self.status_indicator().is_some_and(|i| i.dot().bounces())
    }

    /// #272: whether this tile's dot is the working spinner (a running tile shows an
    /// indicator whose dot spins). The frame scheduler asks this; the draw path asks the same
    /// question of the indicator's dot.
    pub fn spins(&self) -> bool {
        self.status_indicator().is_some_and(|i| i.dot().spins())
    }

    /// Resolves the highest-priority status indicator to present for this tile:
    /// 1. `waiting > 0`: amber count badge
    /// 2. `errors > 0`: red dot
    /// 3. `done > 0`: green dot
    /// 4. `running`: blue running dot (`status_running`)
    /// 5. `agent_idle`: static blue standby dot (`status_running`) (#177)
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

/// A reorder drag shown by the rail (#239).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RailDragView {
    /// Index of the dragged tile in `tiles`.
    pub source: usize,
    /// Pointer y in window DIP.
    pub pointer_y: f32,
    /// Press offset inside the tile, so the floating tile keeps its grip.
    pub grab_dy: f32,
}

#[derive(Debug, Clone)]
pub struct ProjectRail {
    pub rect: Rect,
    pub tiles: Vec<RailTile>,
    pub scroll_y: f32,
    pub collapsed: bool,
    /// #158 / #272: the bounce and spin phases to draw this frame.
    pub motion: Option<RailMotion>,
    /// #239: the reorder drag in progress, if any.
    pub drag: Option<RailDragView>,
    /// #446 prototype: open pins; above 0 the button band gets a pin button
    /// with the count, on top of the other buttons.
    pub open_pins: usize,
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
    /// #239: height of the insertion line shown at the drop slot.
    pub const DROP_LINE_PX: f32 = 2.0;
    /// #239: how much of the panel colour is laid over the dragged tile's origin.
    const DRAG_SOURCE_VEIL: f32 = 0.6;
    /// #239: how far the veil and the floating tile's clamp reach past the tile, so the status
    /// dots that overhang it (up to 4 px) are dimmed and not clipped.
    const DRAG_BADGE_OVERHANG_PX: f32 = 4.0;
    pub const WAIT_DOT_PX: f32 = 14.0;
    pub const RUN_DOT_PX: f32 = 8.0;
    /// #375: side of the warning mark at the tile's top-left corner.
    pub const ATTENTION_MARK_PX: f32 = 12.0;
    /// Backing disc under the running dot, so it reads on any tile.
    const RUN_HALO_PX: f32 = 12.0;
    /// Label of the New Project button; also its tooltip text (#238).
    pub const NEW_PROJECT_LABEL: &str = "New Project";
    /// Label of the Settings button; also its tooltip text (#238).
    pub const SETTINGS_LABEL: &str = "Settings";
    /// Label of the sidebar toggle while collapsed; also its tooltip text (#238).
    pub const EXPAND_LABEL: &str = "Expand Sidebar";
    /// Label of the sidebar toggle while expanded; also its tooltip text (#238).
    pub const COLLAPSE_LABEL: &str = "Collapse Sidebar";
    /// #446 prototype.
    pub const PINS_LABEL: &str = "Pins";

    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            tiles: Vec::new(),
            scroll_y: 0.0,
            collapsed: false,
            motion: None,
            drag: None,
            open_pins: 0,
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

    /// #446 prototype. Call it before `with_scroll_y`: the band's height changes.
    pub fn with_open_pins(mut self, open_pins: usize) -> Self {
        self.open_pins = open_pins;
        self
    }

    /// #158: the bounce phase to draw this frame.
    pub fn with_motion(mut self, motion: Option<RailMotion>) -> Self {
        self.motion = motion;
        self
    }

    /// #239: the reorder drag to show.
    pub fn with_drag(mut self, drag: Option<RailDragView>) -> Self {
        self.drag = drag;
        self
    }

    /// #239: the slot `0..=n` (source still present) a drop at `pointer_y` lands in: the
    /// index of the first tile whose centre is below the pointer, `n` when none is. The
    /// pointer is first clamped to the list inset by half a cell, half the end pad and half
    /// the line, so whatever the scroll offset the slot's insertion line lies fully inside the
    /// list (a drag outside it, while the rail scrolls, lands in the slot at the visible edge).
    /// The end slots stay reachable at the scroll limits. A NaN pointer passes through the
    /// clamp and matches no tile, giving `n`.
    pub fn drop_slot(&self, pointer_y: f32) -> usize {
        let half = Self::CELL_PX / 2.0;
        let list = self.list_rect();
        let inset = half + Self::LIST_TOP_PAD_PX / 2.0 + Self::DROP_LINE_PX / 2.0;
        let lo = list.y + inset;
        let pointer_y = pointer_y.clamp(lo, (list.bottom() - inset).max(lo));
        let rects = self.tile_rects();
        rects
            .iter()
            .position(|r| r.y + half > pointer_y)
            .unwrap_or(rects.len())
    }

    /// #239: the drop slot as an index in the order without the source.
    pub fn drop_index(&self, drag: &RailDragView) -> usize {
        let slot = self.drop_slot(drag.pointer_y);
        let index = if slot <= drag.source { slot } else { slot - 1 };
        index.min(self.tiles.len().saturating_sub(1))
    }

    /// #239: whether dropping here changes the order (not the source's own slots).
    pub fn drop_moves(&self, drag: &RailDragView) -> bool {
        let slot = self.drop_slot(drag.pointer_y);
        slot != drag.source && slot != drag.source + 1
    }

    fn button_dim() -> f32 {
        IconButtonSize::Md.dim_px()
    }

    /// #239: dims the source tile with a translucent veil of the panel colour (the canvas has
    /// no group opacity). It is outset by the badge overhang so the count disc and the run
    /// dot, which stick out of the tile, are dimmed too. Drawn right after the source tile,
    /// so later tiles (and their badges) paint over the veil's overhang.
    fn draw_source_veil(canvas: &mut dyn Canvas, palette: &Palette, tile: Rect) {
        let o = Self::DRAG_BADGE_OVERHANG_PX;
        RoundedRect {
            rect: Rect::new(
                tile.x - o,
                tile.y - o,
                tile.width + 2.0 * o,
                tile.height + 2.0 * o,
            ),
            radius: Self::TILE_RADIUS,
            fill: Some((palette.surface, Self::DRAG_SOURCE_VEIL)),
            stroke: None,
        }
        .draw(canvas);
    }

    /// #239: the drag's insertion line and floating tile, the floating tile on top. The
    /// source's veil is drawn by `draw`, right after the source tile. Called inside the list clip.
    fn draw_drag(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        d: &RailDragView,
    ) {
        let list = self.list_rect();
        let rects = self.tile_rects();

        let o = Self::DRAG_BADGE_OVERHANG_PX;

        if self.drop_moves(d) {
            let slot = self.drop_slot(d.pointer_y);
            let centre = if slot == 0 {
                rects[0].y - Self::LIST_TOP_PAD_PX / 2.0
            } else if slot < rects.len() {
                rects[slot].y - Self::TILE_GAP_PX / 2.0
            } else {
                rects[slot - 1].bottom() + Self::LIST_TOP_PAD_PX / 2.0 // the bottom pad equals the top one
            };
            RoundedRect {
                rect: Rect::new(
                    rects[0].x, // the tile column
                    centre - Self::DROP_LINE_PX / 2.0,
                    Self::CELL_PX,
                    Self::DROP_LINE_PX,
                ),
                radius: Radius::Full,
                fill: Some((palette.primary, 1.0)),
                stroke: None,
            }
            .draw(canvas);
        }

        // The floating tile keeps its grip, stays inside the list and never bounces. An
        // opaque backing keeps it readable over the tiles it passes.
        // The clamp keeps the badges that overhang the tile (4 px) inside the list clip.
        let min_y = list.y + o;
        let max_y = (list.bottom() - Self::CELL_PX - o).max(min_y);
        let y = (d.pointer_y - d.grab_dy).clamp(min_y, max_y);
        let floating = Rect::new(rects[0].x, y, Self::CELL_PX, Self::CELL_PX);
        RoundedRect {
            rect: floating,
            radius: Self::TILE_RADIUS,
            fill: Some((palette.surface, 1.0)),
            stroke: None,
        }
        .draw(canvas);
        draw_tile(
            canvas,
            fonts,
            palette,
            floating,
            &self.tiles[d.source],
            None,
        );
    }

    /// The bottom band: three buttons, the gaps between them and the pads.
    pub fn button_area(&self) -> Rect {
        let mut h =
            Self::BUTTON_PAD_PX * 2.0 + Self::button_dim() * 3.0 + Self::BUTTON_GAP_PX * 2.0;
        if self.open_pins > 0 {
            h += Self::button_dim() + Self::BUTTON_GAP_PX;
        }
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

    /// #446 prototype: `None` without open pins.
    pub fn pins_button(&self) -> Option<IconButton> {
        (self.open_pins > 0).then(|| self.button(0, IconName::PushPin, Self::PINS_LABEL))
    }

    /// The slot of the first fixed button: the pin button comes before it.
    fn first_slot(&self) -> usize {
        usize::from(self.open_pins > 0)
    }

    pub fn new_project_button(&self) -> IconButton {
        self.button(self.first_slot(), IconName::Add, Self::NEW_PROJECT_LABEL)
    }

    pub fn settings_button(&self) -> IconButton {
        self.button(
            self.first_slot() + 1,
            IconName::Settings,
            Self::SETTINGS_LABEL,
        )
    }

    pub fn toggle_button(&self) -> IconButton {
        if self.collapsed {
            self.button(
                self.first_slot() + 2,
                IconName::DoubleArrowRight,
                Self::EXPAND_LABEL,
            )
        } else {
            self.button(
                self.first_slot() + 2,
                IconName::DoubleArrowLeft,
                Self::COLLAPSE_LABEL,
            )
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

    /// #375: the 12px warning mark centred 3px inside the tile's top-left corner. The count disc
    /// and the running dot sit on the right edge, so no mark combination reaches it.
    pub fn attention_mark_rect(tile: Rect) -> Rect {
        let s = Self::ATTENTION_MARK_PX;
        Rect::new(tile.x + 3.0 - s / 2.0, tile.y + 3.0 - s / 2.0, s, s)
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
        for (i, (tile, rect)) in self.tiles.iter().zip(self.tile_rects()).enumerate() {
            if rect.bottom() <= list.y || rect.y >= list.bottom() {
                continue;
            }
            let source = self.drag.is_some_and(|d| d.source == i);
            // The dragged tile's origin is dimmed and does not hop.
            let motion = if source { None } else { self.motion };
            draw_tile(canvas, fonts, palette, rect, tile, motion);
            if source {
                Self::draw_source_veil(canvas, palette, rect);
            }
        }
        if let Some(d) = self.drag.filter(|d| d.source < self.tiles.len()) {
            self.draw_drag(canvas, fonts, palette, &d);
        }
        canvas.pop_clip();

        disc(canvas, self.separator(), palette.outline_variant, 1.0);
        self.new_project_button().draw(canvas, fonts, palette);
        self.settings_button().draw(canvas, fonts, palette);
        self.toggle_button().draw(canvas, fonts, palette);
        if let Some(button) = self.pins_button() {
            let dot = Self::wait_dot_rect(button.rect);
            button.draw(canvas, fonts, palette);
            disc(canvas, dot, palette.primary, 1.0);
            centered_text(
                canvas,
                fonts,
                dot,
                wait_dot_text(self.open_pins),
                TextStyle::LabelXs,
                palette.on_primary,
            );
        }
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

    if tile.attention {
        let mark = ProjectRail::attention_mark_rect(rect);
        disc(canvas, mark, palette.surface, 1.0);
        Icon::new(mark, IconName::Warning, mark.width, palette.attention).draw(canvas, fonts);
    }

    // #158, #177: only an appealing mark with a bouncing dot hops (waiting, error, done).
    // #272: a running tile spins instead; it no longer hops.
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
            // #272: a spinning dot never bounces, so `dy` is 0 and its halo stays at rest.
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
            if indicator.dot().spins() {
                draw_working_spinner(
                    canvas,
                    center,
                    indicator.color(palette),
                    motion.and_then(|m| m.spin),
                );
                return;
            }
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
#[path = "project_rail_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "project_rail_spinner_tests.rs"]
mod spinner_tests;
