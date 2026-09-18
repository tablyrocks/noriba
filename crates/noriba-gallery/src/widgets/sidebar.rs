//! The sidebar container (spec §3.2 #7): a white `Radius::Default` card
//! with a teal hairline border and a Level 1 shadow, holding a
//! SidebarHeader above a vertically scrolling ProjectNode list.
//!
//! Like ProjectNode, the container is the single source of truth for
//! child geometry — the `rect` stored on each ProjectNode is ignored and
//! `positioned_node` hands back a copy carrying the computed rect.

use crate::primitives::{InteractionState, Rect};
use crate::tokens::Radius;
use crate::widgets::{ProjectNode, ProjectNodeHit, SidebarHeader, SidebarHeaderHit};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarHit {
    Header(SidebarHeaderHit),
    /// A project node, by index, plus what inside it was hit.
    Node(usize, ProjectNodeHit),
}

#[derive(Debug, Clone)]
pub struct Sidebar {
    pub rect: Rect,
    add_button_state: InteractionState,
    settings_button_state: InteractionState,
    pub nodes: Vec<ProjectNode>,
    /// Pixels the project list is scrolled down by. Always within
    /// `0..=max_scroll()`.
    pub scroll_y: f32,
}

impl Sidebar {
    /// Splitter drag limits (spec §4.4).
    pub const MIN_WIDTH_PX: f32 = 200.0;
    pub const MAX_WIDTH_PX: f32 = 500.0;
    /// Mockup's `w-72` (spec §4.4 "Initial value").
    pub const DEFAULT_WIDTH_PX: f32 = 288.0;
    pub const LIST_PAD_X: f32 = 12.0;
    pub const LIST_TOP_PAD_PX: f32 = 8.0;
    pub const NODE_GAP_PX: f32 = 8.0;
    pub const RADIUS: Radius = Radius::Default;

    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            add_button_state: InteractionState::Idle,
            settings_button_state: InteractionState::Idle,
            nodes: Vec::new(),
            scroll_y: 0.0,
        }
    }

    pub fn with_nodes(mut self, nodes: Vec<ProjectNode>) -> Self {
        self.nodes = nodes;
        self
    }

    pub fn with_header_state(mut self, state: InteractionState) -> Self {
        self.add_button_state = state;
        self
    }

    pub fn with_settings_button_state(mut self, state: InteractionState) -> Self {
        self.settings_button_state = state;
        self
    }

    /// The header band, built from `self.rect` on demand — the same
    /// shape as `SidebarHeader::add_button()` and
    /// `PreviewCard::close_button()`. This is what keeps the header in
    /// sync when `rect` is reassigned after construction (as the
    /// layout code in `viewer::widget_sections` does).
    pub fn header(&self) -> SidebarHeader {
        SidebarHeader::new(Rect::new(
            self.rect.x,
            self.rect.y,
            self.rect.width,
            SidebarHeader::HEIGHT_PX,
        ))
        .with_add_button_state(self.add_button_state)
        .with_settings_button_state(self.settings_button_state)
    }

    /// Clamps to the scrollable range so callers can feed raw wheel
    /// deltas without pre-checking.
    pub fn with_scroll_y(mut self, scroll_y: f32) -> Self {
        self.scroll_y = scroll_y.clamp(0.0, self.max_scroll());
        self
    }

    /// The clipped viewport the project list scrolls inside.
    pub fn list_rect(&self) -> Rect {
        let top = self.rect.y + SidebarHeader::HEIGHT_PX;
        Rect::new(
            self.rect.x,
            top,
            self.rect.width,
            (self.rect.bottom() - top).max(0.0),
        )
    }

    /// Unscrolled height of every node stacked with gaps between them.
    pub fn content_height(&self) -> f32 {
        if self.nodes.is_empty() {
            return 0.0;
        }
        let nodes: f32 = self.nodes.iter().map(|n| n.total_height()).sum();
        nodes + Self::NODE_GAP_PX * (self.nodes.len() - 1) as f32 + Self::LIST_TOP_PAD_PX * 2.0
    }

    pub fn max_scroll(&self) -> f32 {
        (self.content_height() - self.list_rect().height).max(0.0)
    }

    /// A copy of node `index` carrying the geometry this sidebar
    /// computed for it (scroll already applied).
    pub fn positioned_node(&self, index: usize) -> Option<ProjectNode> {
        let mut node = self.nodes.get(index)?.clone();
        let mut y = self.list_rect().y + Self::LIST_TOP_PAD_PX - self.scroll_y;
        for previous in &self.nodes[..index] {
            y += previous.total_height() + Self::NODE_GAP_PX;
        }
        node.rect = Rect::new(
            self.rect.x + Self::LIST_PAD_X,
            y,
            (self.rect.width - Self::LIST_PAD_X * 2.0).max(0.0),
            node.total_height(),
        );
        Some(node)
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<SidebarHit> {
        if let Some(hit) = self.header().hit_test(point) {
            return Some(SidebarHit::Header(hit));
        }
        // Nodes are clipped to the list viewport, so a point outside it
        // can never reach one even if a node's rect extends past the edge.
        let list = self.list_rect();
        if point.0 < list.x || point.0 > list.right() || point.1 < list.y || point.1 > list.bottom()
        {
            return None;
        }
        for index in 0..self.nodes.len() {
            if let Some(node) = self.positioned_node(index)
                && let Some(hit) = node.hit_test(point)
            {
                return Some(SidebarHit::Node(index, hit));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::TerminalListItem;

    fn node(name: &str, items: usize) -> ProjectNode {
        ProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), name).with_items(
            (0..items)
                .map(|i| {
                    TerminalListItem::new(Rect::new(0.0, 0.0, 0.0, 0.0), format!("{name}-{i}"))
                })
                .collect(),
        )
    }

    fn sidebar() -> Sidebar {
        Sidebar::new(Rect::new(0.0, 0.0, Sidebar::DEFAULT_WIDTH_PX, 600.0)).with_nodes(vec![
            node("alpha", 2),
            node("beta", 0),
            node("gamma", 1),
        ])
    }

    #[test]
    fn list_rect_starts_below_the_header() {
        let s = sidebar();
        assert_eq!(s.list_rect().y, SidebarHeader::HEIGHT_PX);
        assert_eq!(s.list_rect().bottom(), 600.0);
    }

    #[test]
    fn nodes_stack_top_down_with_gaps() {
        let s = sidebar();
        let a = s.positioned_node(0).unwrap();
        let b = s.positioned_node(1).unwrap();
        assert_eq!(
            a.rect.y,
            SidebarHeader::HEIGHT_PX + Sidebar::LIST_TOP_PAD_PX
        );
        assert_eq!(b.rect.y - a.rect.y, a.total_height() + Sidebar::NODE_GAP_PX);
        assert_eq!(a.rect.x, Sidebar::LIST_PAD_X);
        assert_eq!(
            a.rect.width,
            Sidebar::DEFAULT_WIDTH_PX - Sidebar::LIST_PAD_X * 2.0
        );
    }

    #[test]
    fn content_height_sums_nodes_gaps_and_padding() {
        let s = sidebar();
        let bodies: f32 = s.nodes.iter().map(|n| n.total_height()).sum();
        assert_eq!(
            s.content_height(),
            bodies + Sidebar::NODE_GAP_PX * 2.0 + Sidebar::LIST_TOP_PAD_PX * 2.0
        );
    }

    #[test]
    fn empty_sidebar_has_no_content_and_no_scroll() {
        let s = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 600.0));
        assert_eq!(s.content_height(), 0.0);
        assert_eq!(s.max_scroll(), 0.0);
    }

    #[test]
    fn max_scroll_is_zero_while_the_content_fits() {
        assert_eq!(sidebar().max_scroll(), 0.0);
    }

    #[test]
    fn scroll_is_clamped_to_the_overflow() {
        // A short sidebar so the same three nodes overflow it.
        let s = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 120.0))
            .with_nodes(vec![node("alpha", 4).with_expanded(true)])
            .with_scroll_y(10_000.0);
        assert_eq!(s.scroll_y, s.max_scroll());
        assert!(s.max_scroll() > 0.0);
    }

    #[test]
    fn scrolling_moves_nodes_up_by_the_offset() {
        let base = sidebar().positioned_node(0).unwrap().rect.y;
        let scrolled = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 120.0))
            .with_nodes(vec![node("alpha", 4).with_expanded(true), node("beta", 0)]);
        let max = scrolled.max_scroll();
        let after = scrolled
            .with_scroll_y(max)
            .positioned_node(0)
            .unwrap()
            .rect
            .y;
        assert!(after < base);
    }

    #[test]
    fn hit_test_routes_the_header_add_button() {
        let s = sidebar();
        let b = s.header().add_button().rect;
        assert_eq!(
            s.hit_test((b.x + b.width / 2.0, b.y + b.height / 2.0)),
            Some(SidebarHit::Header(SidebarHeaderHit::AddProject))
        );
    }

    #[test]
    fn hit_test_routes_the_header_settings_button() {
        let s = sidebar();
        let b = s.header().settings_button().rect;
        assert_eq!(
            s.hit_test((b.x + b.width / 2.0, b.y + b.height / 2.0)),
            Some(SidebarHit::Header(SidebarHeaderHit::Settings))
        );
    }

    #[test]
    fn header_geometry_follows_a_reassigned_rect() {
        // Regression for the bug where `header` was baked at construction
        // time: reassigning `rect` (as `viewer::widget_sections` does once
        // layout is known) must move the header along with it.
        let mut s = sidebar();
        let original = s.header().rect;
        s.rect = Rect::new(50.0, 5.0, 320.0, 700.0);
        let moved = s.header().rect;
        assert_ne!(moved, original);
        assert_eq!(moved.x, s.rect.x);
        assert_eq!(moved.y, s.rect.y);
        assert_eq!(moved.width, s.rect.width);
        assert_eq!(moved.height, SidebarHeader::HEIGHT_PX);
    }

    #[test]
    fn hit_test_routes_to_the_node_index() {
        let s = sidebar();
        let n = s.positioned_node(1).unwrap();
        assert_eq!(
            s.hit_test((n.rect.x + 60.0, n.rect.y + ProjectNode::ROW_HEIGHT_PX / 2.0)),
            Some(SidebarHit::Node(1, ProjectNodeHit::Row))
        );
    }

    #[test]
    fn hit_test_above_the_list_viewport_is_a_miss() {
        let s = sidebar();
        // Inside the header band but not on the `+` button.
        assert_eq!(s.hit_test((40.0, 10.0)), None);
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, ElevationShadow, RoundedRect, StrokeSpec};
    use crate::tokens::Palette;
    use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, ID2D1DeviceContext,
    };

    impl Sidebar {
        /// `shadow` must have been baked with `ElevationShadow::new_baked`
        /// BEFORE the frame started — baking swaps the shared context's
        /// render target and cannot run mid-`begin_draw`.
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            shadow: &ElevationShadow,
        ) -> Result<(), DrawError> {
            // 1) Shadow under the card, then the card itself.
            shadow.draw(ctx, self.rect)?;
            RoundedRect {
                rect: self.rect,
                radius: Self::RADIUS,
                fill: Some((palette.surface_card, 1.0)),
                stroke: Some(StrokeSpec {
                    color: palette.primary_teal_soft,
                    alpha: 1.0,
                    width_px: 1.0,
                }),
            }
            .draw(ctx)?;

            // 2) Header band.
            self.header().draw(ctx, fonts, palette)?;

            // 3) Project list, clipped to the viewport so scrolled-out
            //    nodes don't bleed over the card's rounded bottom edge.
            //    PushAxisAlignedClip / PopAxisAlignedClip return `()`, not
            //    a Result — do not add `?`.
            let list = self.list_rect();
            let clip = D2D_RECT_F {
                left: list.x,
                top: list.y,
                right: list.right(),
                bottom: list.bottom(),
            };
            unsafe {
                ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            // Collect the result rather than `?`-ing out, so the clip is
            // always popped even when a child draw fails.
            let mut result = Ok(());
            for index in 0..self.nodes.len() {
                if let Some(node) = self.positioned_node(index) {
                    result = node.draw(ctx, fonts, palette);
                    if result.is_err() {
                        break;
                    }
                }
            }
            unsafe {
                ctx.PopAxisAlignedClip();
            }
            result
        }
    }
}
