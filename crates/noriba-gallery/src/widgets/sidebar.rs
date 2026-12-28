//! The sidebar card (v0.5.16, issue #90): a `Radius::Default` surface card
//! with a teal hairline border and a Level 1 shadow, split into the 48 DIP
//! `ProjectRail` on the left and, while expanded, a 1px divider and the
//! `SidebarPanel` on the right. With a `SidebarListPane` (#298), the panel
//! slot is split and the pane takes the lower part.
//!
//! The card only places its children; each child is the single source of
//! truth for its own contents. Whatever rect a caller gives the rail or the
//! panel, `with_rail` / `with_panel` move it to the slot this card computed.

use crate::primitives::{ElevationShadow, Rect, RoundedRect, StrokeSpec};
use crate::tokens::{Palette, Radius};
use crate::ui_fonts::UiFonts;
use crate::widgets::{
    ProjectRail, ProjectRailHit, SidebarListHit, SidebarListPane, SidebarPanel, SidebarPanelHit,
};
use noriba_render::Canvas;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarHit {
    Rail(ProjectRailHit),
    Panel(SidebarPanelHit),
    List(SidebarListHit),
}

#[derive(Debug, Clone)]
pub struct Sidebar {
    pub rect: Rect,
    pub rail: ProjectRail,
    /// `None` while collapsed.
    pub panel: Option<SidebarPanel>,
    /// `None` without a list (and always while collapsed).
    pub list: Option<SidebarListPane>,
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
        Self {
            rect,
            rail,
            panel,
            list: None,
        }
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

    /// Puts `pane` in the lower part of the panel slot and gives the panel
    /// the rest; ignored while collapsed and for a pane without rows. Both
    /// orders against `with_panel` produce the same split rects and leave
    /// `panel.scroll_y` within `0..=max_scroll()`, but `with_panel` clamps
    /// `scroll_y` against whichever panel rect is current, so call
    /// `with_list` before `with_panel` to clamp against the shrunk slot.
    pub fn with_list(mut self, pane: SidebarListPane) -> Self {
        let Some(panel) = self.panel.take() else {
            return self;
        };
        // #446 prototype: a folded pins pane is its heading alone.
        if pane.rows.is_empty() && pane.pins.is_none() {
            self.panel = Some(panel);
            return self;
        }
        let slot = Self::panel_slot(self.rect);
        let slot_height = if slot.height.is_nan() {
            0.0
        } else {
            slot.height.max(0.0)
        };
        let mut pane = pane;
        pane.rewrap_for_width(slot.width);
        let height = pane.height_for_wrapped(slot_height);
        let upper_height = (slot_height - height).max(0.0);
        let upper = Rect::new(slot.x, slot.y, slot.width, upper_height);
        let lower = Rect::new(slot.x, upper.bottom(), slot.width, height);
        let mut placed = SidebarPanel::new(upper);
        if let Some(section) = panel.current {
            placed = placed.with_current(section);
        }
        if let Some(section) = panel.elsewhere {
            placed = placed.with_elsewhere(section);
        }
        self.panel = Some(placed.with_scroll_y(panel.scroll_y));
        pane.rect = lower;
        let scroll_y = pane.scroll_y;
        self.list = Some(pane.with_scroll_y(scroll_y));
        self
    }

    pub fn rail_rect(&self) -> Rect {
        self.rail.rect
    }

    /// `None` while collapsed.
    pub fn panel_rect(&self) -> Option<Rect> {
        self.panel.as_ref().map(|p| p.rect)
    }

    /// `None` without a list (and always while collapsed).
    pub fn list_rect(&self) -> Option<Rect> {
        self.list.as_ref().map(|l| l.rect)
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
        if let Some(list) = &self.list {
            let r = list.rect;
            if point.0 >= r.x && point.0 < r.right() && point.1 >= r.y && point.1 < r.bottom() {
                return list.hit_test(point).map(SidebarHit::List);
            }
        }
        self.panel.as_ref()?.hit_test(point).map(SidebarHit::Panel)
    }

    /// Shadow, card, rail, divider, panel, list. `shadow` must have been baked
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
        if let Some(list) = &self.list {
            list.draw(canvas, fonts, palette);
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
            attention: false,
        }
    }

    #[test]
    fn hit_test_routes_to_the_rail_or_the_panel() {
        let s = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 600.0), false)
            .with_rail(ProjectRail::new(Rect::default()).with_tiles(vec![tile("a")]))
            .with_panel(
                SidebarPanel::new(Rect::default()).with_current(PanelSection {
                    heading: "A · 1".into(),
                    attention: false,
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
                        attention: false,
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

    #[test]
    fn a_list_takes_the_lower_part_of_the_panel_slot() {
        use crate::widgets::{SidebarListHit, SidebarListPane};
        let labels = |n: usize| -> Vec<String> { (0..n).map(|i| format!("r{i}")).collect() };
        let plain = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 600.0), false);
        assert_eq!(plain.list_rect(), None);
        assert_eq!(plain.panel_rect(), Some(Rect::new(49.0, 0.0, 239.0, 600.0)));

        let s = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 600.0), false)
            .with_list(SidebarListPane::unplaced("LIST · 3", labels(3)));
        assert_eq!(s.panel_rect(), Some(Rect::new(49.0, 0.0, 239.0, 467.0)));
        assert_eq!(s.list_rect(), Some(Rect::new(49.0, 467.0, 239.0, 133.0)));

        let capped = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 600.0), false)
            .with_list(SidebarListPane::unplaced("LIST · 50", labels(50)).with_scroll_y(1e9));
        assert_eq!(
            capped.list_rect(),
            Some(Rect::new(49.0, 300.0, 239.0, 300.0))
        );
        let pane = capped.list.as_ref().unwrap();
        assert_eq!(pane.scroll_y, pane.max_scroll());
        let (_, hit, _) = pane.row_rects().nth(49).unwrap();
        assert_eq!(
            capped.hit_test((hit.x + 10.0, hit.y + 14.0)),
            Some(SidebarHit::List(SidebarListHit::Row(49)))
        );
    }

    #[test]
    fn with_panel_after_with_list_keeps_the_shrunk_slot_and_reclamps_the_scroll() {
        use crate::widgets::SidebarListPane;
        let items = (0..30)
            .map(|i| TerminalListItem::new(Rect::default(), format!("t{i}")))
            .collect();
        let panel = SidebarPanel::new(Rect::default())
            .with_current(PanelSection {
                heading: "X · 30".into(),
                attention: false,
                items,
            })
            .with_scroll_y(5_000.0);
        let pane = SidebarListPane::unplaced("LIST · 1", vec!["a".into()]);
        let a = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 600.0), false)
            .with_list(pane.clone())
            .with_panel(panel.clone());
        let b = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 600.0), false)
            .with_panel(panel)
            .with_list(pane);
        for s in [&a, &b] {
            let p = s.panel.as_ref().unwrap();
            assert_eq!(
                p.rect.height,
                600.0
                    - (SidebarListPane::DIVIDER_PX
                        + SidebarListPane::PAD_PX
                        + SidebarListPane::HEADING_PX
                        + SidebarListPane::row_height(1)
                        + SidebarListPane::PAD_PX)
            );
            assert!(p.scroll_y <= p.max_scroll());
        }
        let pa = a.panel.as_ref().unwrap();
        assert_eq!(pa.scroll_y, pa.max_scroll());
    }

    #[test]
    fn a_list_given_to_a_collapsed_card_or_without_rows_is_ignored() {
        use crate::widgets::SidebarListPane;
        let collapsed = Sidebar::new(Rect::new(0.0, 0.0, 48.0, 600.0), true)
            .with_list(SidebarListPane::unplaced("LIST · 1", vec!["a".into()]));
        assert!(collapsed.list.is_none());
        let empty = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 600.0), false)
            .with_list(SidebarListPane::unplaced("LIST · 0", Vec::new()));
        assert!(empty.list.is_none());
        assert_eq!(empty.panel_rect(), Some(Rect::new(49.0, 0.0, 239.0, 600.0)));
    }

    #[test]
    fn with_list_sanitizes_negative_and_nan_card_heights() {
        use crate::widgets::SidebarListPane;
        for h in [-10.0, f32::NAN] {
            let s = Sidebar::new(Rect::new(0.0, 0.0, 288.0, h), false)
                .with_list(SidebarListPane::unplaced("LIST · 1", vec!["a".into()]));
            let pr = s.panel_rect().unwrap();
            let lr = s.list_rect().unwrap();
            assert_eq!(pr.height, 0.0);
            assert_eq!(lr.height, 0.0);
            assert_eq!(lr.y, 0.0);
        }
    }
}
