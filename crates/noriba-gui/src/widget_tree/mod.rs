//! The P3 widget tree (spec §4.1): a flat, draw-ordered list of
//! `WidgetNode`s shaped from `AppState` plus a `layout::LayoutEngine`
//! taffy pass. See `build::build_widget_tree` for the entry point.

pub mod build;
pub mod draw;
pub mod elsewhere;
pub mod node;
pub mod remote_input;

use noriba_gallery::primitives::Rect;

pub use build::build_widget_tree;
pub use node::WidgetNode;

/// The full widget tree for one frame: every drawable node, in Z-order
/// back-to-front, plus the viewport rect they were laid out against.
pub struct WidgetTree {
    pub root_rect: Rect,
    pub nodes: Vec<WidgetNode>,
}

impl WidgetTree {
    /// #239: puts the reorder drag into the Sidebar node (`None` clears it).
    pub fn set_rail_drag(&mut self, drag: Option<noriba_gallery::widgets::RailDragView>) {
        for node in &mut self.nodes {
            if let WidgetNode::Sidebar { drag: slot, .. } = node {
                *slot = drag;
            }
        }
    }

    /// #476: puts the reorder drag into the carousel node, its floating card
    /// placed by the node's own row (`None` clears it).
    pub fn set_preview_drag(&mut self, mut drag: Option<node::PreviewDragNode>) {
        for node in &mut self.nodes {
            if let WidgetNode::PreviewCarousel {
                row, drag: slot, ..
            } = node
            {
                *slot = drag.take().map(|mut d| {
                    d.card.rect = row.floating_rect(&d.view);
                    d
                });
            }
        }
    }
}
