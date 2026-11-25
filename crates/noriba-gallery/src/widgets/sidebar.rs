//! The sidebar card (v0.5.16, issue #90): a `Radius::Default` surface card
//! with a teal hairline border and a Level 1 shadow, split into the 48 DIP
//! `ProjectRail` on the left and, while expanded, a 1px divider and the
//! `SidebarPanel` on the right.
//!
//! The card only places its two children; each child is the single source of
//! truth for its own contents. Whatever rect a caller gives the rail or the
//! panel, `with_rail` / `with_panel` move it to the slot this card computed.

use crate::primitives::{ElevationShadow, Rect, RoundedRect, StrokeSpec};
use crate::tokens::{Palette, Radius};
use crate::ui_fonts::UiFonts;
use crate::widgets::{ProjectRail, ProjectRailHit, SidebarPanel, SidebarPanelHit};
use noriba_render::Canvas;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarHit {
    Rail(ProjectRailHit),
    Panel(SidebarPanelHit),
}

#[derive(Debug, Clone)]
pub struct Sidebar {
    pub rect: Rect,
    pub rail: ProjectRail,
    /// `None` while collapsed.
    pub panel: Option<SidebarPanel>,
}

impl Sidebar {
    /// Splitter drag limits (spec D6): the rail (48) plus a 208 DIP panel.
    pub const MIN_WIDTH_PX: f32 = 256.0;
    pub const MAX_WIDTH_PX: f32 = 500.0;
    /// Mockup's `w-72` (spec §4.4 "Initial value").
    pub const DEFAULT_WIDTH_PX: f32 = 288.0;
    pub const RADIUS: Radius = Radius::Default;
    /// The vertical line between the rail and the panel.
    pub const DIVIDER_PX: f32 = 1.0;

    /// The rail fills the left 48 DIP; while expanded the panel takes what is
    /// right of the divider.
    pub fn new(rect: Rect, collapsed: bool) -> Self {
        let rail = ProjectRail::new(Self::rail_slot(rect)).with_collapsed(collapsed);
        let panel = (!collapsed).then(|| SidebarPanel::new(Self::panel_slot(rect)));
        Self { rect, rail, panel }
    }

    fn rail_slot(rect: Rect) -> Rect {
        Rect::new(
            rect.x,
            rect.y,
            ProjectRail::WIDTH_PX.min(rect.width.max(0.0)),
            rect.height,
        )
    }

    fn panel_slot(rect: Rect) -> Rect {
        let left = ProjectRail::WIDTH_PX + Self::DIVIDER_PX;
        Rect::new(
            rect.x + left,
            rect.y,
            (rect.width - left).max(0.0),
            rect.height,
        )
    }

    /// Takes `rail`'s tiles and scroll; keeps the rect and the collapsed flag
    /// this card computed (the scroll is clamped against them).
    /// #140: also takes the rail's motion, or the tiles never bounce.
    pub fn with_rail(mut self, rail: ProjectRail) -> Self {
        self.rail = ProjectRail::new(self.rail.rect)
            .with_collapsed(self.rail.collapsed)
            .with_tiles(rail.tiles)
            .with_scroll_y(rail.scroll_y)
            .with_motion(rail.motion)
            .with_drag(rail.drag);
        self
    }

    /// Takes `panel`'s sections and scroll into this card's panel slot.
    /// Ignored while collapsed.
    pub fn with_panel(mut self, panel: SidebarPanel) -> Self {
        let Some(slot) = self.panel.as_ref().map(|p| p.rect) else {
            return self;
        };
        let mut placed = SidebarPanel::new(slot);
        if let Some(section) = panel.current {
            placed = placed.with_current(section);
        }
        if let Some(section) = panel.elsewhere {
            placed = placed.with_elsewhere(section);
        }
        self.panel = Some(placed.with_scroll_y(panel.scroll_y));
        self
    }

    pub fn rail_rect(&self) -> Rect {
        self.rail.rect
    }

    /// `None` while collapsed.
    pub fn panel_rect(&self) -> Option<Rect> {
        self.panel.as_ref().map(|p| p.rect)
    }

    /// The 1px line right of the rail; `None` while collapsed.
    pub fn divider(&self) -> Option<Rect> {
        self.panel.as_ref()?;
        Some(Rect::new(
            self.rect.x + ProjectRail::WIDTH_PX,
            self.rect.y,
            Self::DIVIDER_PX,
            self.rect.height,
        ))
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<SidebarHit> {
        let rail = self.rail.rect;
        if point.0 >= rail.x && point.0 < rail.right() {
            return self.rail.hit_test(point).map(SidebarHit::Rail);
        }
        self.panel.as_ref()?.hit_test(point).map(SidebarHit::Panel)
    }

    /// Shadow, card, rail, divider, panel. `shadow` must have been baked
    /// with `ElevationShadow::new_baked` before the frame started — the
    /// backend's `ShadowFactory` cannot run while a frame borrows it.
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
            radius: Self::RADIUS,
            fill: Some((palette.surface, 1.0)),
            stroke: Some(StrokeSpec {
                color: palette.primary_soft,
                alpha: 1.0,
                width_px: 1.0,
            }),
        }
        .draw(canvas);
        self.rail.draw(canvas, fonts, palette);
        if let Some(divider) = self.divider() {
            // Radius::Full on a 1px-wide rect is a plain line.
            RoundedRect {
                rect: divider,
                radius: Radius::Full,
                fill: Some((palette.outline_variant, 1.0)),
                stroke: None,
            }
            .draw(canvas);
        }
        if let Some(panel) = &self.panel {
            panel.draw(canvas, fonts, palette);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::{PanelSection, RailTile, TerminalListItem};

    #[test]
    fn the_card_splits_into_a_48px_rail_a_divider_and_the_panel() {
        let s = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 600.0), false);
        assert_eq!(s.rail_rect(), Rect::new(0.0, 0.0, 48.0, 600.0));
        assert_eq!(s.divider(), Some(Rect::new(48.0, 0.0, 1.0, 600.0)));
        assert_eq!(s.panel_rect(), Some(Rect::new(49.0, 0.0, 239.0, 600.0)));
    }

    #[test]
    fn collapsed_is_the_rail_alone() {
        let s = Sidebar::new(Rect::new(0.0, 0.0, 48.0, 600.0), true);
        assert_eq!(s.panel_rect(), None);
        assert_eq!(s.divider(), None);
        assert!(s.rail.collapsed);
        assert_eq!(s.rail_rect(), Rect::new(0.0, 0.0, 48.0, 600.0));
    }

    #[test]
    fn with_rail_keeps_the_reorder_drag() {
        let d = crate::widgets::RailDragView {
            source: 0,
            pointer_y: 12.0,
            grab_dy: 3.0,
        };
        let rail = ProjectRail::new(Rect::default()).with_drag(Some(d));
        let s = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 600.0), false).with_rail(rail);
        assert_eq!(s.rail.drag, Some(d));
    }

    #[test]
    fn minimum_width_is_256() {
        assert_eq!(Sidebar::MIN_WIDTH_PX, 256.0);
        assert_eq!(Sidebar::MAX_WIDTH_PX, 500.0);
    }

    fn tile(name: &str) -> RailTile {
        RailTile {
            name: name.into(),
            active: true,
            waiting: 0,
            errors: 0,
            done: 0,
            running: false,
            agent_idle: false,
            process: false,
            appeal: false,
        }
    }

    #[test]
    fn hit_test_routes_to_the_rail_or_the_panel() {
        let s = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 600.0), false)
            .with_rail(ProjectRail::new(Rect::default()).with_tiles(vec![tile("a")]))
            .with_panel(
                SidebarPanel::new(Rect::default()).with_current(PanelSection {
                    heading: "A · 1".into(),
                    items: vec![TerminalListItem::new(Rect::default(), "t")],
                }),
            );
        assert_eq!(
            s.hit_test((24.0, 24.0)),
            Some(SidebarHit::Rail(ProjectRailHit::Project(0)))
        );
        assert_eq!(
            s.hit_test((100.0, 32.0 + 17.0)),
            Some(SidebarHit::Panel(SidebarPanelHit::Current(0)))
        );
        assert_eq!(s.hit_test((48.5, 300.0)), None, "the divider");
    }

    #[test]
    fn with_rail_and_with_panel_keep_the_slots_and_clamp_the_scroll() {
        let rows = (0..30)
            .map(|i| TerminalListItem::new(Rect::default(), format!("t{i}")))
            .collect();
        let s = Sidebar::new(Rect::new(10.0, 20.0, 300.0, 400.0), false)
            .with_rail(
                ProjectRail::new(Rect::new(500.0, 500.0, 10.0, 10.0))
                    .with_tiles((0..30).map(|i| tile(&format!("p{i}"))).collect())
                    .with_scroll_y(5_000.0),
            )
            .with_panel(
                SidebarPanel::new(Rect::new(500.0, 500.0, 10.0, 10.0))
                    .with_current(PanelSection {
                        heading: "X · 30".into(),
                        items: rows,
                    })
                    .with_scroll_y(5_000.0),
            );
        assert_eq!(s.rail_rect(), Rect::new(10.0, 20.0, 48.0, 400.0));
        assert!(!s.rail.collapsed);
        assert_eq!(s.rail.scroll_y, s.rail.max_scroll());
        let panel = s.panel.as_ref().unwrap();
        assert_eq!(panel.rect, Rect::new(59.0, 20.0, 251.0, 400.0));
        assert_eq!(panel.scroll_y, panel.max_scroll());
        assert!(panel.max_scroll() > 0.0);
    }

    #[test]
    fn with_rail_keeps_the_motion_so_the_tiles_animate() {
        use crate::widgets::{MotionPhase, RailMotion};
        let motion = Some(RailMotion {
            bounce: Some(MotionPhase(0.1)),
            spin: None,
        });
        let rail = ProjectRail::new(Rect::default())
            .with_tiles(vec![RailTile::new("p")])
            .with_motion(motion);
        let card = Sidebar::new(Rect::new(0.0, 0.0, 300.0, 600.0), false).with_rail(rail);
        assert_eq!(
            card.rail.motion, motion,
            "#140: the card must not drop the rail's motion"
        );
    }

    #[test]
    fn a_panel_given_to_a_collapsed_card_is_ignored() {
        let s = Sidebar::new(Rect::new(0.0, 0.0, 48.0, 600.0), true)
            .with_panel(SidebarPanel::new(Rect::default()));
        assert!(s.panel.is_none());
        assert_eq!(s.hit_test((100.0, 40.0)), None);
    }
}
