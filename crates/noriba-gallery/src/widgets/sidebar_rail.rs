//! The collapsed sidebar (v0.5.1 spec §1.2): a 48 DIP rail. Same card as
//! `Sidebar`; the header band holds only the `»` expand button; below it
//! the project tree in the same order and expand state — a project's
//! initial in a rounded square, then (when expanded) one circle per
//! terminal showing its most urgent badge, or `·` when it has none.
//! Projects are separated by a hairline in the middle of a wider gap.
//!
//! Like `Sidebar`, this is the single source of truth for child geometry:
//! the app positions its rows with `cells()` and draws with `draw()`.

use unicode_segmentation::UnicodeSegmentation;

use crate::primitives::{
    ElevationShadow, IconName, Rect, RoundedRect, StrokeSpec, Text, hit_test_rounded_rect,
};
use crate::tokens::{Palette, Radius, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::status_badges::{BADGE_SIZE_PX, BadgeKind, draw_emoji_badge};
use crate::widgets::{
    IconButton, IconButtonSize, IconButtonVariant, SidebarHeader, TerminalBadges,
};
use noriba_render::{Bounds, Canvas, ClipShape};

/// One terminal cell in the rail.
#[derive(Debug, Clone, Copy, Default)]
pub struct RailTerminal {
    pub active: bool,
    pub badges: TerminalBadges,
}

/// One project in the rail. `terminals` is drawn only while `expanded`.
#[derive(Debug, Clone)]
pub struct RailProject {
    pub name: String,
    pub active: bool,
    pub expanded: bool,
    pub terminals: Vec<RailTerminal>,
}

/// What a laid-out cell stands for: project index, or (project, terminal).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RailCell {
    Project(usize),
    Terminal(usize, usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarRailHit {
    /// The `»` button.
    Expand,
    Cell(RailCell),
}

#[derive(Debug, Clone)]
pub struct SidebarRail {
    pub rect: Rect,
    pub projects: Vec<RailProject>,
}

impl SidebarRail {
    /// Card width while collapsed.
    pub const WIDTH_PX: f32 = 48.0;
    /// Side of one cell.
    pub const CELL_PX: f32 = 32.0;
    pub const LIST_TOP_PAD_PX: f32 = 8.0;
    /// Between a project cell and its first terminal, and between terminals.
    pub const ITEM_GAP_PX: f32 = 4.0;
    /// Between projects; the separator sits in its middle.
    pub const PROJECT_GAP_PX: f32 = 16.0;
    pub const PROJECT_RADIUS: Radius = Radius::Xs;
    /// 16px on a 32px cell: a circle.
    pub const TERMINAL_RADIUS: Radius = Radius::Sm;

    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            projects: Vec::new(),
        }
    }

    pub fn with_projects(mut self, projects: Vec<RailProject>) -> Self {
        self.projects = projects;
        self
    }

    /// The `»` button, centred in the header band.
    pub fn expand_button(&self) -> IconButton {
        let dim = IconButtonSize::Md.dim_px();
        let r = Rect::new(
            self.rect.x + (self.rect.width - dim) / 2.0,
            self.rect.y + (SidebarHeader::HEIGHT_PX - dim) / 2.0,
            dim,
            dim,
        );
        IconButton::new(r, IconName::DoubleArrowRight)
            .with_size(IconButtonSize::Md)
            .with_variant(IconButtonVariant::Ghost)
            .with_label("Expand Sidebar")
    }

    /// The clipped area below the header band.
    pub fn list_rect(&self) -> Rect {
        let top = self.rect.y + SidebarHeader::HEIGHT_PX;
        Rect::new(
            self.rect.x,
            top,
            self.rect.width,
            (self.rect.bottom() - top).max(0.0),
        )
    }

    /// Every cell with its rect, top to bottom. No scrolling: cells below
    /// the card are still listed and are clipped by `draw`.
    pub fn cells(&self) -> Vec<(RailCell, Rect)> {
        let x = self.rect.x + (self.rect.width - Self::CELL_PX) / 2.0;
        let mut y = self.list_rect().y + Self::LIST_TOP_PAD_PX;
        let mut out = Vec::new();
        for (pi, project) in self.projects.iter().enumerate() {
            if pi > 0 {
                y += Self::PROJECT_GAP_PX;
            }
            out.push((
                RailCell::Project(pi),
                Rect::new(x, y, Self::CELL_PX, Self::CELL_PX),
            ));
            y += Self::CELL_PX;
            if project.expanded {
                for ti in 0..project.terminals.len() {
                    y += Self::ITEM_GAP_PX;
                    out.push((
                        RailCell::Terminal(pi, ti),
                        Rect::new(x, y, Self::CELL_PX, Self::CELL_PX),
                    ));
                    y += Self::CELL_PX;
                }
            }
        }
        out
    }

    pub fn cell_rect(&self, cell: RailCell) -> Option<Rect> {
        self.cells()
            .into_iter()
            .find(|(c, _)| *c == cell)
            .map(|(_, r)| r)
    }

    /// One 1px line in the middle of each gap between two projects.
    pub fn separators(&self) -> Vec<Rect> {
        let cells = self.cells();
        let mut out = Vec::new();
        for pair in cells.windows(2) {
            if let [(_, last), (RailCell::Project(pi), _)] = pair
                && *pi > 0
            {
                let mid = last.bottom() + Self::PROJECT_GAP_PX / 2.0;
                out.push(Rect::new(last.x, mid - 0.5, Self::CELL_PX, 1.0));
            }
        }
        out
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<SidebarRailHit> {
        let button = self.expand_button().rect;
        if hit_test_rounded_rect(&button, Radius::Full.px(button.height), point) {
            return Some(SidebarRailHit::Expand);
        }
        let list = self.list_rect();
        if point.0 < list.x || point.0 > list.right() || point.1 < list.y || point.1 > list.bottom()
        {
            return None;
        }
        self.cells().into_iter().find_map(|(cell, rect)| {
            let radius = match cell {
                RailCell::Project(_) => Self::PROJECT_RADIUS,
                RailCell::Terminal(..) => Self::TERMINAL_RADIUS,
            };
            hit_test_rounded_rect(&rect, radius.px(rect.height), point)
                .then_some(SidebarRailHit::Cell(cell))
        })
    }

    /// `shadow` must have been baked before the frame started (see `Sidebar::draw`).
    pub fn draw(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        shadow: &ElevationShadow,
    ) {
        shadow.draw(canvas, self.rect);
        RoundedRect {
            rect: self.rect,
            radius: Radius::Default,
            fill: Some((palette.surface_card, 1.0)),
            stroke: Some(StrokeSpec {
                color: palette.primary_teal_soft,
                alpha: 1.0,
                width_px: 1.0,
            }),
        }
        .draw(canvas);

        self.expand_button().draw(canvas, fonts, palette);
        hairline(
            canvas,
            palette,
            Rect::new(
                self.rect.x,
                self.rect.y + SidebarHeader::HEIGHT_PX - 1.0,
                self.rect.width,
                1.0,
            ),
        );

        canvas.push_clip(ClipShape::Rect {
            bounds: Bounds::from(self.list_rect()),
            antialiased: true,
        });
        for line in self.separators() {
            hairline(canvas, palette, line);
        }
        for (cell, rect) in self.cells() {
            match cell {
                RailCell::Project(pi) => {
                    draw_project_cell(canvas, fonts, palette, rect, &self.projects[pi])
                }
                RailCell::Terminal(pi, ti) => draw_terminal_cell(
                    canvas,
                    fonts,
                    palette,
                    rect,
                    self.projects[pi].terminals[ti],
                ),
            }
        }
        canvas.pop_clip();
    }
}

/// The project's initial: its first grapheme after leading whitespace,
/// with ASCII letters upper-cased (other scripts are kept as they are).
pub fn initial_of(name: &str) -> String {
    name.trim_start()
        .graphemes(true)
        .next()
        .map(str::to_ascii_uppercase)
        .unwrap_or_default()
}

/// The one badge a terminal cell shows: the most urgent of the stack.
pub fn terminal_glyph(badges: &TerminalBadges) -> Option<BadgeKind> {
    badges.stack().first().copied()
}

/// `Radius::Full` on a 1px-tall rect is a plain line (see `SidebarHeader::draw`).
fn hairline(canvas: &mut dyn Canvas, palette: &Palette, rect: Rect) {
    RoundedRect {
        rect,
        radius: Radius::Full,
        fill: Some((palette.outline_variant, 1.0)),
        stroke: None,
    }
    .draw(canvas);
}

fn centered_text(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    rect: Rect,
    text: impl Into<String>,
    style: TextStyle,
    color: crate::tokens::Rgb,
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

fn draw_project_cell(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    rect: Rect,
    project: &RailProject,
) {
    let (fill, border, color, style) = if project.active {
        (
            Some((palette.surface_sky_subtle, 1.0)),
            palette.secondary_sky_soft,
            palette.on_teal,
            TextStyle::LabelLg,
        )
    } else {
        (
            None,
            palette.primary_teal_soft,
            palette.on_surface_variant,
            TextStyle::LabelMd,
        )
    };
    RoundedRect {
        rect,
        radius: SidebarRail::PROJECT_RADIUS,
        fill,
        stroke: Some(StrokeSpec {
            color: border,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(canvas);
    centered_text(canvas, fonts, rect, initial_of(&project.name), style, color);
}

fn draw_terminal_cell(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    rect: Rect,
    terminal: RailTerminal,
) {
    let fill = if terminal.active {
        Some((palette.surface_sky_subtle, 1.0))
    } else if terminal.badges.attention {
        Some((palette.attention_soft, 1.0))
    } else {
        None
    };
    if fill.is_some() {
        RoundedRect {
            rect,
            radius: SidebarRail::TERMINAL_RADIUS,
            fill,
            stroke: terminal.active.then_some(StrokeSpec {
                color: palette.secondary_sky_soft,
                alpha: 1.0,
                width_px: 1.0,
            }),
        }
        .draw(canvas);
    }
    match terminal_glyph(&terminal.badges) {
        Some(kind) => {
            let slot = Rect::new(
                rect.x + (rect.width - BADGE_SIZE_PX) / 2.0,
                rect.y + (rect.height - BADGE_SIZE_PX) / 2.0,
                BADGE_SIZE_PX,
                BADGE_SIZE_PX,
            );
            draw_emoji_badge(canvas, fonts, palette, slot, kind);
        }
        None => centered_text(
            canvas,
            fonts,
            rect,
            "·",
            TextStyle::LabelLg,
            palette.on_surface_variant,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(name: &str, expanded: bool, n: usize) -> RailProject {
        RailProject {
            name: name.into(),
            active: false,
            expanded,
            terminals: vec![RailTerminal::default(); n],
        }
    }

    fn rail(projects: Vec<RailProject>) -> SidebarRail {
        SidebarRail::new(Rect::new(0.0, 0.0, SidebarRail::WIDTH_PX, 600.0)).with_projects(projects)
    }

    const TOP: f32 = SidebarHeader::HEIGHT_PX + SidebarRail::LIST_TOP_PAD_PX;

    #[test]
    fn collapsed_projects_list_only_their_cell_in_input_order() {
        let kinds: Vec<RailCell> = rail(vec![project("a", false, 3), project("b", true, 2)])
            .cells()
            .into_iter()
            .map(|(c, _)| c)
            .collect();
        assert_eq!(
            kinds,
            vec![
                RailCell::Project(0),
                RailCell::Project(1),
                RailCell::Terminal(1, 0),
                RailCell::Terminal(1, 1),
            ]
        );
    }

    #[test]
    fn cells_are_centred_and_stacked_with_item_and_project_gaps() {
        let cells = rail(vec![project("a", true, 1), project("b", false, 0)]).cells();
        assert_eq!(cells[0].1, Rect::new(8.0, TOP, 32.0, 32.0));
        assert_eq!(cells[1].1, Rect::new(8.0, TOP + 32.0 + 4.0, 32.0, 32.0));
        assert_eq!(cells[2].1.y, TOP + 32.0 + 4.0 + 32.0 + 16.0);
    }

    #[test]
    fn cells_follow_the_rail_origin() {
        let r = SidebarRail::new(Rect::new(100.0, 10.0, SidebarRail::WIDTH_PX, 400.0))
            .with_projects(vec![project("a", false, 0)]);
        assert_eq!(r.cells()[0].1, Rect::new(108.0, 10.0 + TOP, 32.0, 32.0));
    }

    #[test]
    fn cell_rect_matches_cells() {
        let r = rail(vec![project("a", true, 2), project("b", true, 1)]);
        for (cell, rect) in r.cells() {
            assert_eq!(r.cell_rect(cell), Some(rect));
        }
        assert_eq!(r.cell_rect(RailCell::Terminal(0, 5)), None);
        assert_eq!(r.cell_rect(RailCell::Project(9)), None);
    }

    #[test]
    fn separators_sit_midway_between_projects_and_not_after_the_last() {
        let r = rail(vec![
            project("a", true, 2),
            project("b", false, 0),
            project("c", true, 1),
        ]);
        let cells = r.cells();
        let seps = r.separators();
        assert_eq!(seps.len(), 2);
        // Last cell of group a is Terminal(0, 1); group b starts at Project(1).
        let a_last = r.cell_rect(RailCell::Terminal(0, 1)).unwrap();
        let b_first = r.cell_rect(RailCell::Project(1)).unwrap();
        assert_eq!(
            seps[0].y + seps[0].height / 2.0,
            (a_last.bottom() + b_first.y) / 2.0
        );
        assert_eq!(seps[0].height, 1.0);
        assert_eq!(seps[0].x, cells[0].1.x);
        assert_eq!(seps[0].width, SidebarRail::CELL_PX);
        let b_last = b_first;
        let c_first = r.cell_rect(RailCell::Project(2)).unwrap();
        assert_eq!(
            seps[1].y + seps[1].height / 2.0,
            (b_last.bottom() + c_first.y) / 2.0
        );
    }

    #[test]
    fn one_or_zero_projects_have_no_separator() {
        assert!(rail(vec![project("a", true, 3)]).separators().is_empty());
        assert!(rail(Vec::new()).separators().is_empty());
        assert!(rail(Vec::new()).cells().is_empty());
    }

    #[test]
    fn expand_button_is_centred_in_the_header_band() {
        let b = rail(Vec::new()).expand_button();
        assert_eq!(b.rect, Rect::new(6.0, 8.0, 36.0, 36.0));
        assert_eq!(b.variant, IconButtonVariant::Ghost);
    }

    #[test]
    fn hit_test_finds_the_button_and_each_cell() {
        let r = rail(vec![project("a", true, 1)]);
        let center = |rect: Rect| (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        assert_eq!(
            r.hit_test(center(r.expand_button().rect)),
            Some(SidebarRailHit::Expand)
        );
        let p = r.cell_rect(RailCell::Project(0)).unwrap();
        let t = r.cell_rect(RailCell::Terminal(0, 0)).unwrap();
        assert_eq!(
            r.hit_test(center(p)),
            Some(SidebarRailHit::Cell(RailCell::Project(0)))
        );
        assert_eq!(
            r.hit_test(center(t)),
            Some(SidebarRailHit::Cell(RailCell::Terminal(0, 0)))
        );
        // A terminal cell is a circle: its bounding-box corner is a miss,
        // while a project square's corner (4px radius) 2px in is a hit.
        assert_eq!(r.hit_test((t.x + 1.0, t.y + 1.0)), None);
        assert_eq!(
            r.hit_test((p.x + 2.0, p.y + 2.0)),
            Some(SidebarRailHit::Cell(RailCell::Project(0)))
        );
        // The 4px gap between the two cells.
        assert_eq!(r.hit_test((p.x + 16.0, p.bottom() + 2.0)), None);
        // Header band off the button.
        assert_eq!(r.hit_test((1.0, 1.0)), None);
    }

    #[test]
    fn initial_is_the_first_visible_grapheme() {
        assert_eq!(initial_of("noriba"), "N");
        assert_eq!(initial_of("日本語プロジェクト"), "日");
        assert_eq!(initial_of(""), "");
        assert_eq!(initial_of("   "), "");
        assert_eq!(initial_of("  beta"), "B");
        // A decomposed é stays one cluster (base upper-cased, accent kept).
        assert_eq!(initial_of("e\u{301}cole"), "E\u{301}");
        // A ZWJ emoji sequence is one grapheme and is kept whole.
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F466}";
        assert_eq!(initial_of(&format!("{family} team")), family);
    }

    #[test]
    fn terminal_glyph_is_the_most_urgent_badge() {
        let b = |f: fn(&mut TerminalBadges)| {
            let mut badges = TerminalBadges::default();
            f(&mut badges);
            terminal_glyph(&badges)
        };
        assert_eq!(terminal_glyph(&TerminalBadges::default()), None);
        assert_eq!(
            b(|x| {
                x.dead = true;
                x.failed = true;
            }),
            Some(BadgeKind::Dead)
        );
        assert_eq!(
            b(|x| {
                x.attention = true;
                x.running = true;
            }),
            Some(BadgeKind::Attention)
        );
        assert_eq!(b(|x| x.viewer_unseen = true), Some(BadgeKind::ViewerOpened));
    }
}
