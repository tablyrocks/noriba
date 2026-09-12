//! One project in the sidebar tree (spec §3.2 #6): a header row
//! (chevron + name + count Badge + hover-only delete) plus, when
//! expanded, the project's TerminalListItem rows indented behind a
//! 2px rail.
//!
//! `rect` describes only the node's horizontal band and its top edge;
//! the vertical extent is derived (`total_height`) so the Sidebar can
//! stack nodes without the node and its parent disagreeing about size.
//!
//! Child `TerminalListItem`s are stored with whatever `rect` the caller
//! built them with — that field is IGNORED. `positioned_item` hands
//! back a copy carrying the rect this node computed, so the node is the
//! single source of truth for child geometry.

use crate::primitives::{IconName, InteractionState, Rect, hit_test_rounded_rect};
use crate::text_layout::TextMeasure;
use crate::tokens::Radius;
use crate::widgets::{Badge, IconButton, IconButtonSize, IconButtonVariant, TerminalListItem};

// `resolve_row_surface` (below) is the only consumer of these two tokens. It
// is itself gated to `cfg(any(test, target_os = "windows"))` — mirror that
// here so the imports don't trip `unused_imports` on a non-Windows,
// non-test build.
#[cfg(any(test, target_os = "windows"))]
use crate::primitives::StrokeSpec;
#[cfg(any(test, target_os = "windows"))]
use crate::tokens::{Palette, Rgb};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectNodeHit {
    /// The expand/collapse chevron.
    Chevron,
    /// The row itself (anywhere not covered by a more specific target) —
    /// P3 maps this to "make this the active project".
    Row,
    /// The hover-only trash button.
    Delete,
    /// A child terminal row, by index into `items`.
    Terminal(usize),
}

#[derive(Debug, Clone)]
pub struct ProjectNode {
    /// x / width / top-y are meaningful; `height` is ignored in favour
    /// of `total_height()`.
    pub rect: Rect,
    pub name: String,
    pub expanded: bool,
    /// The Default project: cannot be renamed or deleted (spec §1.2).
    pub is_default: bool,
    pub state: InteractionState,
    pub delete_state: InteractionState,
    pub items: Vec<TerminalListItem>,
}

impl ProjectNode {
    pub const ROW_HEIGHT_PX: f32 = 32.0;
    /// Horizontal offset of the child rail from the node's left edge.
    pub const INDENT_PX: f32 = 18.0;
    /// Vertical gap between the row and the first child, and between
    /// consecutive children.
    pub const ITEM_GAP_PX: f32 = 4.0;
    pub const RAIL_WIDTH_PX: f32 = 2.0;
    /// Gap between the rail and a child row's left edge.
    pub const RAIL_TO_ITEM_PX: f32 = 8.0;
    pub const CHEVRON_SIZE_PX: f32 = 18.0;
    pub const PAD_X: f32 = 8.0;
    /// Gap between the trailing badge and the delete button.
    pub const TRAILING_GAP_PX: f32 = 6.0;
    pub const ROW_RADIUS: Radius = Radius::Sm;

    pub fn new(rect: Rect, name: impl Into<String>) -> Self {
        Self {
            rect,
            name: name.into(),
            expanded: false,
            is_default: false,
            state: InteractionState::Idle,
            delete_state: InteractionState::Idle,
            items: Vec::new(),
        }
    }

    pub fn with_expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    pub fn with_default_flag(mut self, is_default: bool) -> Self {
        self.is_default = is_default;
        self
    }

    pub fn with_state(mut self, state: InteractionState) -> Self {
        self.state = state;
        self
    }

    pub fn with_delete_state(mut self, state: InteractionState) -> Self {
        self.delete_state = state;
        self
    }

    pub fn with_items(mut self, items: Vec<TerminalListItem>) -> Self {
        self.items = items;
        self
    }

    pub fn row_rect(&self) -> Rect {
        Rect::new(
            self.rect.x,
            self.rect.y,
            self.rect.width,
            Self::ROW_HEIGHT_PX,
        )
    }

    pub fn chevron_rect(&self) -> Rect {
        let row = self.row_rect();
        Rect::new(
            row.x + Self::PAD_X,
            row.y + (row.height - Self::CHEVRON_SIZE_PX) / 2.0,
            Self::CHEVRON_SIZE_PX,
            Self::CHEVRON_SIZE_PX,
        )
    }

    /// The delete slot is reserved (but possibly unpainted) for every
    /// non-default project so the badge does not jump sideways when the
    /// row is hovered.
    fn delete_slot_width(&self) -> f32 {
        if self.is_default {
            0.0
        } else {
            IconButtonSize::Sm.dim_px() + Self::TRAILING_GAP_PX
        }
    }

    fn delete_rect(&self) -> Rect {
        let row = self.row_rect();
        let dim = IconButtonSize::Sm.dim_px();
        Rect::new(
            row.right() - Self::PAD_X - dim,
            row.y + (row.height - dim) / 2.0,
            dim,
            dim,
        )
    }

    /// `None` for the default project (never deletable) and when the row
    /// is not hovered — the trash can is a hover-only affordance.
    pub fn delete_button(&self) -> Option<IconButton> {
        if self.is_default || self.state != InteractionState::Hover {
            return None;
        }
        Some(
            IconButton::new(self.delete_rect(), IconName::Delete)
                .with_size(IconButtonSize::Sm)
                .with_variant(IconButtonVariant::Ghost)
                .with_state(self.delete_state),
        )
    }

    pub fn badge(&self, m: &dyn TextMeasure) -> Badge {
        let row = self.row_rect();
        let w = Badge::preferred_width(self.items.len() as u32, m);
        let r = Rect::new(
            row.right() - Self::PAD_X - self.delete_slot_width() - w,
            row.y + (row.height - Badge::HEIGHT_PX) / 2.0,
            w,
            Badge::HEIGHT_PX,
        );
        Badge::new(r, self.items.len() as u32)
    }

    /// Geometry of the `index`-th child row, or `None` when the node is
    /// collapsed or the index is out of range.
    pub fn item_rect(&self, index: usize) -> Option<Rect> {
        if !self.expanded || index >= self.items.len() {
            return None;
        }
        let left = self.rect.x + Self::INDENT_PX + Self::RAIL_WIDTH_PX + Self::RAIL_TO_ITEM_PX;
        let top = self.rect.y
            + Self::ROW_HEIGHT_PX
            + Self::ITEM_GAP_PX
            + index as f32 * (TerminalListItem::HEIGHT_PX + Self::ITEM_GAP_PX);
        Some(Rect::new(
            left,
            top,
            (self.rect.right() - Self::PAD_X - left).max(0.0),
            TerminalListItem::HEIGHT_PX,
        ))
    }

    /// A copy of the child carrying this node's computed geometry.
    pub fn positioned_item(&self, index: usize) -> Option<TerminalListItem> {
        let rect = self.item_rect(index)?;
        let mut item = self.items.get(index)?.clone();
        item.rect = rect;
        Some(item)
    }

    pub fn total_height(&self) -> f32 {
        if !self.expanded || self.items.is_empty() {
            return Self::ROW_HEIGHT_PX;
        }
        Self::ROW_HEIGHT_PX
            + self.items.len() as f32 * (TerminalListItem::HEIGHT_PX + Self::ITEM_GAP_PX)
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<ProjectNodeHit> {
        // Most specific first: delete button, then chevron, then children,
        // then the row as a catch-all.
        if let Some(btn) = self.delete_button()
            && hit_test_rounded_rect(&btn.rect, Radius::Full.px(btn.rect.height), point)
        {
            return Some(ProjectNodeHit::Delete);
        }
        if hit_test_rounded_rect(&self.chevron_rect(), 0.0, point) {
            return Some(ProjectNodeHit::Chevron);
        }
        for index in 0..self.items.len() {
            if let Some(item) = self.positioned_item(index)
                && item.hit_test(point)
            {
                return Some(ProjectNodeHit::Terminal(index));
            }
        }
        if hit_test_rounded_rect(
            &self.row_rect(),
            Self::ROW_RADIUS.px(Self::ROW_HEIGHT_PX),
            point,
        ) {
            return Some(ProjectNodeHit::Row);
        }
        None
    }
}

/// Row background + border for one interaction state (spec §6.5).
/// Active is the sky-tinted selected look; Hover is the mint wash.
///
/// Pure — no D2D type touches this — but its only callers are `mod
/// tests` and the Windows-only `draw` impl in `win_impl`, so it is
/// compiled only where one of those exists; otherwise it is dead code
/// under `-D warnings`.
#[cfg(any(test, target_os = "windows"))]
fn resolve_row_surface(
    state: InteractionState,
    palette: &Palette,
) -> (Option<(Rgb, f32)>, Option<StrokeSpec>) {
    match state {
        InteractionState::Active => (
            Some((palette.surface_sky_subtle, 1.0)),
            Some(StrokeSpec {
                color: palette.secondary_sky_soft,
                alpha: 1.0,
                width_px: 1.0,
            }),
        ),
        InteractionState::Hover => (Some((palette.surface_mint_subtle, 0.7)), None),
        InteractionState::Pressed => (Some((palette.surface_mint_subtle, 1.0)), None),
        _ => (None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_layout::FixedAdvance;

    fn items(n: usize) -> Vec<TerminalListItem> {
        (0..n)
            .map(|i| TerminalListItem::new(Rect::new(0.0, 0.0, 0.0, 0.0), format!("term-{i}")))
            .collect()
    }

    fn node() -> ProjectNode {
        ProjectNode::new(Rect::new(0.0, 0.0, 264.0, 0.0), "NextGen E-Commerce").with_items(items(3))
    }

    #[test]
    fn collapsed_total_height_is_just_the_row() {
        assert_eq!(node().total_height(), ProjectNode::ROW_HEIGHT_PX);
    }

    #[test]
    fn expanded_total_height_counts_every_child_plus_its_gap() {
        let n = node().with_expanded(true);
        let expected = ProjectNode::ROW_HEIGHT_PX
            + 3.0 * (TerminalListItem::HEIGHT_PX + ProjectNode::ITEM_GAP_PX);
        assert_eq!(n.total_height(), expected);
    }

    #[test]
    fn expanded_with_no_items_is_row_height_only() {
        let n = ProjectNode::new(Rect::new(0.0, 0.0, 264.0, 0.0), "Empty").with_expanded(true);
        assert_eq!(n.total_height(), ProjectNode::ROW_HEIGHT_PX);
    }

    #[test]
    fn child_rows_stack_below_the_row_in_order() {
        let n = node().with_expanded(true);
        let r0 = n.item_rect(0).expect("row 0");
        let r1 = n.item_rect(1).expect("row 1");
        assert_eq!(r0.y, ProjectNode::ROW_HEIGHT_PX + ProjectNode::ITEM_GAP_PX);
        assert_eq!(
            r1.y - r0.y,
            TerminalListItem::HEIGHT_PX + ProjectNode::ITEM_GAP_PX
        );
        // Indented behind the rail.
        assert_eq!(
            r0.x,
            ProjectNode::INDENT_PX + ProjectNode::RAIL_WIDTH_PX + ProjectNode::RAIL_TO_ITEM_PX
        );
    }

    #[test]
    fn collapsed_node_exposes_no_child_geometry() {
        assert!(node().item_rect(0).is_none());
        assert!(node().positioned_item(0).is_none());
    }

    #[test]
    fn positioned_item_overrides_the_stored_rect() {
        let n = node().with_expanded(true);
        let item = n.positioned_item(2).expect("row 2");
        assert_eq!(item.rect, n.item_rect(2).unwrap());
        assert_eq!(item.name, "term-2");
    }

    #[test]
    fn badge_shows_the_child_count() {
        let m = FixedAdvance::new(7.0);
        assert_eq!(node().badge(&m).count, 3);
    }

    #[test]
    fn default_project_never_offers_delete() {
        let n = node()
            .with_default_flag(true)
            .with_state(InteractionState::Hover);
        assert!(n.delete_button().is_none());
    }

    #[test]
    fn delete_button_appears_only_while_the_row_is_hovered() {
        assert!(node().delete_button().is_none());
        assert!(
            node()
                .with_state(InteractionState::Hover)
                .delete_button()
                .is_some()
        );
    }

    #[test]
    fn default_project_badge_sits_flush_right_without_a_delete_slot() {
        let m = FixedAdvance::new(7.0);
        let plain = node();
        let default_project = node().with_default_flag(true);
        assert!(default_project.badge(&m).rect.right() > plain.badge(&m).rect.right());
    }

    #[test]
    fn hit_test_chevron_row_and_children() {
        let n = node()
            .with_expanded(true)
            .with_state(InteractionState::Hover);
        let chevron = n.chevron_rect();
        assert_eq!(
            n.hit_test((chevron.x + 4.0, chevron.y + 4.0)),
            Some(ProjectNodeHit::Chevron)
        );
        assert_eq!(n.hit_test((140.0, 16.0)), Some(ProjectNodeHit::Row));
        let r1 = n.item_rect(1).unwrap();
        assert_eq!(
            n.hit_test((r1.x + 20.0, r1.y + r1.height / 2.0)),
            Some(ProjectNodeHit::Terminal(1))
        );
    }

    #[test]
    fn hit_test_delete_wins_over_the_row() {
        let n = node().with_state(InteractionState::Hover);
        let btn = n.delete_button().unwrap().rect;
        assert_eq!(
            n.hit_test((btn.x + btn.width / 2.0, btn.y + btn.height / 2.0)),
            Some(ProjectNodeHit::Delete)
        );
    }

    #[test]
    fn hit_test_below_a_collapsed_node_is_a_miss() {
        assert_eq!(node().hit_test((100.0, 200.0)), None);
    }

    #[test]
    fn idle_row_surface_has_no_fill_or_stroke() {
        let palette = Palette::mint_and_sky_studio_light();
        let (fill, stroke) = resolve_row_surface(InteractionState::Idle, &palette);
        assert!(fill.is_none());
        assert!(stroke.is_none());
    }

    #[test]
    fn active_is_the_only_row_state_with_a_stroke() {
        let palette = Palette::mint_and_sky_studio_light();
        for state in [
            InteractionState::Idle,
            InteractionState::Hover,
            InteractionState::Pressed,
            InteractionState::Disabled,
            InteractionState::Focused,
        ] {
            assert!(
                resolve_row_surface(state, &palette).1.is_none(),
                "{state:?} unexpectedly has a stroke"
            );
        }
        assert!(
            resolve_row_surface(InteractionState::Active, &palette)
                .1
                .is_some()
        );
    }

    #[test]
    fn pressed_row_fill_alpha_exceeds_hover() {
        let palette = Palette::mint_and_sky_studio_light();
        let hover_alpha = resolve_row_surface(InteractionState::Hover, &palette)
            .0
            .unwrap()
            .1;
        let pressed_alpha = resolve_row_surface(InteractionState::Pressed, &palette)
            .0
            .unwrap()
            .1;
        assert!(pressed_alpha > hover_alpha);
    }

    #[test]
    fn active_row_fill_color_differs_from_hover() {
        let palette = Palette::mint_and_sky_studio_light();
        let active_color = resolve_row_surface(InteractionState::Active, &palette)
            .0
            .unwrap()
            .0;
        let hover_color = resolve_row_surface(InteractionState::Hover, &palette)
            .0
            .unwrap()
            .0;
        assert_ne!(active_color, hover_color);
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, Icon, RoundedRect, Text};
    use crate::tokens::{Palette, TextStyle};
    use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

    impl ProjectNode {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            let row = self.row_rect();

            // 1) Row surface. Active is the sky-tinted selected look
            //    (spec §6.5); Hover is the mint wash.
            let (fill, stroke) = resolve_row_surface(self.state, palette);
            if fill.is_some() || stroke.is_some() {
                RoundedRect {
                    rect: row,
                    radius: Self::ROW_RADIUS,
                    fill,
                    stroke,
                }
                .draw(ctx)?;
            }

            // 2) Chevron — points down when expanded, right when collapsed.
            let chevron_name = if self.expanded {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            };
            Icon::new(
                self.chevron_rect(),
                chevron_name,
                Self::CHEVRON_SIZE_PX,
                palette.primary_teal,
            )
            .draw(ctx, fonts, dpi_scale)?;

            // 3) Project name. Bold teal while active, medium otherwise.
            let (name_style, name_color) = if self.state == InteractionState::Active {
                (TextStyle::LabelLg, palette.on_teal)
            } else {
                (TextStyle::LabelMd, palette.on_surface_variant)
            };
            let chevron = self.chevron_rect();
            let name_left = chevron.right() + Self::PAD_X;
            let badge = self.badge(fonts);
            let name_right = badge.rect.x - Self::TRAILING_GAP_PX;
            let lh = name_style.line_height_px();
            Text::new(
                Rect::new(
                    name_left,
                    row.y + (row.height - lh) / 2.0,
                    (name_right - name_left).max(0.0),
                    lh,
                ),
                self.name.clone(),
                name_style,
                name_color,
            )
            .draw(ctx, fonts, dpi_scale)?;

            // 4) Count badge, then the hover-only delete button.
            badge.draw(ctx, fonts, palette, dpi_scale)?;
            if let Some(btn) = self.delete_button() {
                // Delete is tinted with the error color rather than the
                // ghost default — destructive actions read red (spec §6.1
                // `error`).
                btn.with_tint(palette.error)
                    .draw(ctx, fonts, palette, dpi_scale)?;
            }

            // 5) Children + the rail they hang off.
            if self.expanded && !self.items.is_empty() {
                let rail_top = row.bottom() + Self::ITEM_GAP_PX;
                let rail_bottom = self.rect.y + self.total_height();
                RoundedRect {
                    rect: Rect::new(
                        self.rect.x + Self::INDENT_PX,
                        rail_top,
                        Self::RAIL_WIDTH_PX,
                        (rail_bottom - rail_top).max(0.0),
                    ),
                    radius: Radius::Full,
                    fill: Some((palette.primary_teal_soft, 1.0)),
                    stroke: None,
                }
                .draw(ctx)?;

                for index in 0..self.items.len() {
                    if let Some(item) = self.positioned_item(index) {
                        item.draw(ctx, fonts, palette, dpi_scale)?;
                    }
                }
            }

            Ok(())
        }
    }
}
