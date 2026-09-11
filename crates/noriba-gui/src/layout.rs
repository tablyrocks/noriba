//! Taffy-based layout engine wrapper for noriba's widget tree.
//! Phase 0 scaffold — establishes the TaffyTree host and verifies
//! the dependency resolves and the basic API compiles. Real layout
//! tree construction for the sidebar / project header / preview
//! carousel / main terminal will land in P3 (App composition).
//!
//! See docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md
//! §4.1 for the target layout tree.

use taffy::prelude::*;

/// Owns the retained taffy tree that computes layouts for noriba's
/// widget hierarchy. Phase 0 exposes only `new` and a smoke-test
/// `compute_placeholder` — P3 will grow this to build the actual
/// 3-zone tree (Sidebar / Splitter / RightSide).
#[allow(dead_code)]
pub struct LayoutEngine {
    tree: TaffyTree<()>,
    root: NodeId,
}

#[allow(dead_code)]
impl LayoutEngine {
    /// Create a new layout engine with an empty root node (default
    /// style, no children). P3 will replace this with the actual
    /// noriba UI tree construction.
    pub fn new() -> Self {
        let mut tree = TaffyTree::new();
        let root = tree.new_leaf(Style::default()).expect("new_leaf");
        Self { tree, root }
    }

    /// Compute the layout given a viewport size. Phase 0 smoke test —
    /// just verifies compute_layout runs without panicking. P3 will
    /// use the actual result for widget rect assignment.
    pub fn compute_placeholder(&mut self, viewport_w: f32, viewport_h: f32) {
        let available = Size {
            width: AvailableSpace::Definite(viewport_w),
            height: AvailableSpace::Definite(viewport_h),
        };
        self.tree
            .compute_layout(self.root, available)
            .expect("compute_layout");
    }
}

impl Default for LayoutEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_layout_engine_has_empty_root() {
        let engine = LayoutEngine::new();
        // The tree has exactly the root node.
        assert_eq!(engine.tree.total_node_count(), 1);
        assert_eq!(engine.tree.child_count(engine.root), 0);
    }

    #[test]
    fn compute_placeholder_does_not_panic() {
        let mut engine = LayoutEngine::new();
        engine.compute_placeholder(1280.0, 720.0);
        // If we reach here, compute_layout succeeded.
    }

    #[test]
    fn compute_placeholder_accepts_various_viewports() {
        let mut engine = LayoutEngine::new();
        engine.compute_placeholder(400.0, 300.0);
        engine.compute_placeholder(1920.0, 1080.0);
        engine.compute_placeholder(0.1, 0.1); // degenerate but valid
    }
}
