//! Taffy-based layout engine for noriba's P3 widget tree (spec §4.1):
//! Sidebar / Splitter / RightSide, with RightSide itself split into
//! ProjectHeaderBar / PreviewCarousel / MainTerminalContainer.
//!
//! `LayoutEngine` owns the retained taffy tree and hands back absolute
//! (viewport-relative) rects keyed by `LayoutSlot`. It knows nothing about
//! `widget_tree::node::WidgetNode` — `widget_tree::build` is the only
//! consumer of `compute`'s result and is responsible for turning slot
//! rects into widget-tree nodes (including the empty-state swap of the
//! whole RightSide for a single `Empty` node).

use std::collections::HashMap;

use noriba_gallery::primitives::Rect as GalleryRect;
use taffy::prelude::{
    AvailableSpace, Display, FlexDirection, NodeId, Size, Style, TaffyTree, auto, length, percent,
};

use crate::state::app_state::AppState;

/// Fixed width of the sidebar/right-side drag handle (spec §4.1).
///
/// Used only through `LayoutEngine`, which has no caller in the bin crate
/// yet (Task 5 wires up App::render) — `allow(dead_code)` mirrors the P0
/// scaffold's stance until then.
#[allow(dead_code)]
const SPLITTER_WIDTH_PX: f32 = 6.0;
/// Fixed height of the project header bar in the right column (spec §4.1's
/// "~50px" note).
#[allow(dead_code)]
const PROJECT_HEADER_BAR_HEIGHT_PX: f32 = 50.0;
/// Fixed height of the preview carousel strip (spec §4.1).
#[allow(dead_code)]
const PREVIEW_CAROUSEL_HEIGHT_PX: f32 = 140.0;

/// Named slots of the P3 taffy tree, keyed independently of
/// `widget_tree::node::WidgetNode` so this module stays decoupled from the
/// widget-tree shaping logic in `widget_tree::build`. `pub(crate)` because
/// only `widget_tree::build` needs to read `LayoutEngine::compute`'s
/// result.
///
/// The bin crate's copy of this module has no caller yet (Task 5 cuts
/// `App::render` over to the widget-tree pipeline) — `allow(dead_code)`
/// mirrors the P0 scaffold's stance until then.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum LayoutSlot {
    Sidebar,
    Splitter,
    RightSide,
    ProjectHeaderBar,
    PreviewCarousel,
    MainTerminalContainer,
    /// Only present while the active terminal has a viewer (v0.5.0).
    ViewerSplitter,
    /// Only present while the active terminal has a viewer (v0.5.0).
    ViewerContainer,
}

/// Owns the retained taffy tree that computes layouts for noriba's widget
/// hierarchy (spec §4.1). Built once; `compute` reassigns only the root's
/// viewport size, the sidebar's width and the carousel's height before recomputing, since those
/// are the only three taffy-visible inputs the app changes at runtime.
#[allow(dead_code)] // bin crate: no caller until Task 5 wires up App::render
pub struct LayoutEngine {
    tree: TaffyTree<()>,
    root: NodeId,
    sidebar: NodeId,
    splitter: NodeId,
    right_side: NodeId,
    project_header_bar: NodeId,
    preview_carousel: NodeId,
    main_terminal_container: NodeId,
}

#[allow(dead_code)] // bin crate: no caller until Task 5 wires up App::render
impl LayoutEngine {
    /// Build the retained tree with placeholder sizes; `compute` overwrites
    /// the viewport- and sidebar-width-dependent styles on every call.
    pub fn new() -> Self {
        let mut tree: TaffyTree<()> = TaffyTree::new();

        let project_header_bar = tree
            .new_leaf(Style {
                size: Size {
                    width: auto(),
                    height: length(PROJECT_HEADER_BAR_HEIGHT_PX),
                },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("new_leaf: project_header_bar");
        let preview_carousel = tree
            .new_leaf(Style {
                size: Size {
                    width: auto(),
                    height: length(PREVIEW_CAROUSEL_HEIGHT_PX),
                },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("new_leaf: preview_carousel");
        let main_terminal_container = tree
            .new_leaf(Style {
                flex_grow: 1.0,
                ..Default::default()
            })
            .expect("new_leaf: main_terminal_container");
        let right_side = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.0,
                    size: Size {
                        width: auto(),
                        height: percent(1.0_f32),
                    },
                    ..Default::default()
                },
                &[
                    project_header_bar,
                    preview_carousel,
                    main_terminal_container,
                ],
            )
            .expect("new_with_children: right_side");
        let sidebar = tree
            .new_leaf(Style {
                flex_shrink: 0.0,
                size: Size {
                    width: length(noriba_gallery::widgets::Sidebar::DEFAULT_WIDTH_PX),
                    height: percent(1.0_f32),
                },
                ..Default::default()
            })
            .expect("new_leaf: sidebar");
        let splitter = tree
            .new_leaf(Style {
                flex_shrink: 0.0,
                size: Size {
                    width: length(SPLITTER_WIDTH_PX),
                    height: percent(1.0_f32),
                },
                ..Default::default()
            })
            .expect("new_leaf: splitter");
        let root = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Row,
                    ..Default::default()
                },
                &[sidebar, splitter, right_side],
            )
            .expect("new_with_children: root");

        Self {
            tree,
            root,
            sidebar,
            splitter,
            right_side,
            project_header_bar,
            preview_carousel,
            main_terminal_container,
        }
    }

    /// Recompute every slot's rect for `viewport`, injecting the current
    /// sidebar width (`state.sidebar_width`, or `ProjectRail::WIDTH_PX` while collapsed) into the sidebar node first (spec §4.1:
    /// "Sidebar 幅は splitter state を毎フレーム taffy node に注入"). Rects are
    /// absolute — offset by `viewport.x` / `viewport.y`, not just by their
    /// taffy parent — so callers never need to know the tree shape.
    pub(crate) fn compute(
        &mut self,
        state: &AppState,
        viewport: GalleryRect,
    ) -> HashMap<LayoutSlot, GalleryRect> {
        self.tree
            .set_style(
                self.root,
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Row,
                    size: Size {
                        width: length(viewport.width),
                        height: length(viewport.height),
                    },
                    ..Default::default()
                },
            )
            .expect("set_style: root");
        // v0.5.1: the collapsed rail has a fixed width; `sidebar_width` is
        // kept for when the sidebar is expanded again.
        let sidebar_width = if state.sidebar_collapsed {
            noriba_gallery::widgets::ProjectRail::WIDTH_PX
        } else {
            state.sidebar_width
        };
        self.tree
            .set_style(
                self.sidebar,
                Style {
                    flex_shrink: 0.0,
                    size: Size {
                        width: length(sidebar_width),
                        height: percent(1.0_f32),
                    },
                    ..Default::default()
                },
            )
            .expect("set_style: sidebar");

        // #139: a hidden carousel has no height, so the main area takes it.
        let carousel_height = if state.active_previews_shown() {
            PREVIEW_CAROUSEL_HEIGHT_PX
        } else {
            0.0
        };
        self.tree
            .set_style(
                self.preview_carousel,
                Style {
                    size: Size {
                        width: auto(),
                        height: length(carousel_height),
                    },
                    flex_shrink: 0.0,
                    ..Default::default()
                },
            )
            .expect("set_style: preview_carousel");

        self.tree
            .compute_layout(
                self.root,
                Size {
                    width: AvailableSpace::Definite(viewport.width),
                    height: AvailableSpace::Definite(viewport.height),
                },
            )
            .expect("compute_layout");

        let root_origin = (viewport.x, viewport.y);
        let sidebar_rect = self.absolute_rect(self.sidebar, root_origin);
        let splitter_rect = self.absolute_rect(self.splitter, root_origin);
        let right_side_rect = self.absolute_rect(self.right_side, root_origin);
        let right_side_origin = (right_side_rect.x, right_side_rect.y);

        let mut result = HashMap::new();
        result.insert(LayoutSlot::Sidebar, sidebar_rect);
        result.insert(LayoutSlot::Splitter, splitter_rect);
        result.insert(LayoutSlot::RightSide, right_side_rect);
        result.insert(
            LayoutSlot::ProjectHeaderBar,
            self.absolute_rect(self.project_header_bar, right_side_origin),
        );
        result.insert(
            LayoutSlot::PreviewCarousel,
            self.absolute_rect(self.preview_carousel, right_side_origin),
        );
        result.insert(
            LayoutSlot::MainTerminalContainer,
            self.absolute_rect(self.main_terminal_container, right_side_origin),
        );
        // v0.5.0: split the main area into terminal | splitter | viewer
        // after the taffy pass (pure; the taffy tree is unchanged).
        let main = result[&LayoutSlot::MainTerminalContainer];
        let viewer_open = state
            .active_terminal
            .is_some_and(|tid| state.viewer.get(tid).is_some());
        if viewer_open
            && let Some(split) =
                crate::viewer::layout::split_main_area(main, state.viewer.width_ratio)
        {
            result.insert(LayoutSlot::MainTerminalContainer, split.terminal);
            result.insert(LayoutSlot::ViewerSplitter, split.splitter);
            result.insert(LayoutSlot::ViewerContainer, split.viewer);
        }
        result
    }

    /// `node`'s taffy layout (parent-relative) shifted by `parent_origin`
    /// to become viewport-absolute.
    fn absolute_rect(&self, node: NodeId, parent_origin: (f32, f32)) -> GalleryRect {
        let layout = self.tree.layout(node).expect("layout");
        GalleryRect::new(
            parent_origin.0 + layout.location.x,
            parent_origin.1 + layout.location.y,
            layout.size.width,
            layout.size.height,
        )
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
    use crate::state::app_state::AppState;

    fn seeded_viewport() -> (AppState, GalleryRect) {
        let (mut state, _pid) = AppState::seeded();
        state.sidebar_width = 288.0;
        (state, GalleryRect::new(0.0, 0.0, 1280.0, 720.0))
    }

    /// Add `n` terminals to the active project, so its carousel can show.
    fn add_terminals(state: &mut AppState, n: usize) {
        use crate::state::ids::TerminalId;
        use crate::state::project::{TerminalSpec, TerminalStatus};
        use crate::state::shell_choice::ShellChoice;
        let pid = state.active_project.expect("seeded project");
        for _ in 0..n {
            state
                .projects
                .iter_mut()
                .find(|p| p.id == pid)
                .unwrap()
                .terminals
                .push(TerminalSpec {
                    home: None,
                    id: TerminalId::new(),
                    shell: ShellChoice::platform_default(),
                    name: "t".into(),
                    cwd: None,
                    status: TerminalStatus::Alive,
                    messaging: None,
                });
        }
    }

    #[test]
    fn sidebar_and_splitter_sit_flush_against_each_other() {
        let (state, vp) = seeded_viewport();
        let mut engine = LayoutEngine::new();
        let slots = engine.compute(&state, vp);
        let sidebar = slots[&LayoutSlot::Sidebar];
        let splitter = slots[&LayoutSlot::Splitter];
        assert_eq!(sidebar.width, 288.0);
        assert_eq!(splitter.x, sidebar.right());
        assert_eq!(splitter.width, SPLITTER_WIDTH_PX);
    }

    #[test]
    fn right_side_fills_the_remaining_width() {
        let (state, vp) = seeded_viewport();
        let mut engine = LayoutEngine::new();
        let slots = engine.compute(&state, vp);
        let right_side = slots[&LayoutSlot::RightSide];
        assert_eq!(right_side.x, slots[&LayoutSlot::Splitter].right());
        assert_eq!(right_side.right(), vp.right());
    }

    #[test]
    fn right_side_children_stack_vertically_with_fixed_and_flexible_heights() {
        let (mut state, vp) = seeded_viewport();
        add_terminals(&mut state, 2);
        let mut engine = LayoutEngine::new();
        let slots = engine.compute(&state, vp);
        let header = slots[&LayoutSlot::ProjectHeaderBar];
        let carousel = slots[&LayoutSlot::PreviewCarousel];
        let main = slots[&LayoutSlot::MainTerminalContainer];
        assert_eq!(header.height, PROJECT_HEADER_BAR_HEIGHT_PX);
        assert_eq!(carousel.height, PREVIEW_CAROUSEL_HEIGHT_PX);
        assert_eq!(carousel.y, header.bottom());
        assert_eq!(main.y, carousel.bottom());
        assert_eq!(main.bottom(), slots[&LayoutSlot::RightSide].bottom());
    }

    #[test]
    fn a_hidden_carousel_has_zero_height_and_the_main_area_takes_it() {
        let (mut state, vp) = seeded_viewport();
        let pid = state.active_project.expect("seeded project");
        add_terminals(&mut state, 2);
        let mut engine = LayoutEngine::new();
        let shown = engine.compute(&state, vp);
        assert_eq!(
            shown[&LayoutSlot::PreviewCarousel].height,
            PREVIEW_CAROUSEL_HEIGHT_PX
        );
        assert!(state.toggle_previews_hidden(pid));
        let hidden = engine.compute(&state, vp);
        let header = hidden[&LayoutSlot::ProjectHeaderBar];
        assert_eq!(hidden[&LayoutSlot::PreviewCarousel].height, 0.0);
        assert_eq!(
            hidden[&LayoutSlot::MainTerminalContainer].height,
            shown[&LayoutSlot::MainTerminalContainer].height + PREVIEW_CAROUSEL_HEIGHT_PX
        );
        assert_eq!(
            hidden[&LayoutSlot::MainTerminalContainer].y,
            header.bottom()
        );
    }
    #[test]
    fn sidebar_width_changes_move_only_the_split() {
        let (mut state, vp) = seeded_viewport();
        let mut engine = LayoutEngine::new();

        state.sidebar_width = 200.0;
        let narrow = engine.compute(&state, vp);
        state.sidebar_width = 500.0;
        let wide = engine.compute(&state, vp);

        assert_eq!(narrow[&LayoutSlot::Sidebar].width, 200.0);
        assert_eq!(wide[&LayoutSlot::Sidebar].width, 500.0);
        assert!(wide[&LayoutSlot::Splitter].x > narrow[&LayoutSlot::Splitter].x);
        // The right edge of the whole tree never moves.
        assert_eq!(narrow[&LayoutSlot::RightSide].right(), vp.right());
        assert_eq!(wide[&LayoutSlot::RightSide].right(), vp.right());
    }

    #[test]
    fn collapsed_sidebar_is_the_rail_width_and_the_right_side_takes_the_rest() {
        let (mut state, vp) = seeded_viewport();
        let mut engine = LayoutEngine::new();
        let expanded = engine.compute(&state, vp);
        state.sidebar_collapsed = true;
        let collapsed = engine.compute(&state, vp);
        let rail = noriba_gallery::widgets::ProjectRail::WIDTH_PX;
        assert_eq!(collapsed[&LayoutSlot::Sidebar].width, rail);
        assert_eq!(collapsed[&LayoutSlot::Splitter].x, rail);
        assert_eq!(
            collapsed[&LayoutSlot::RightSide].width,
            expanded[&LayoutSlot::RightSide].width + (288.0 - rail)
        );
        assert_eq!(state.sidebar_width, 288.0, "collapsing keeps the width");
        state.sidebar_collapsed = false;
        assert_eq!(
            engine.compute(&state, vp)[&LayoutSlot::Sidebar].width,
            288.0
        );
    }

    /// Review Focus #4: the viewer (the reason to collapse) gets wider.
    #[test]
    fn viewer_widens_when_the_sidebar_collapses() {
        use crate::state::project::{TerminalSpec, TerminalStatus};
        use crate::state::shell_choice::ShellChoice;

        let (mut state, vp) = seeded_viewport();
        let tid = crate::state::ids::TerminalId::new();
        state.projects[0].terminals.push(TerminalSpec {
            home: None,
            id: tid,
            shell: ShellChoice::platform_default(),
            name: "t".into(),
            cwd: None,
            status: TerminalStatus::Alive,
            messaging: None,
        });
        state.active_terminal = Some(tid);
        state
            .viewer
            .open(tid, std::path::PathBuf::from("/w/README.md"), true);
        let mut engine = LayoutEngine::new();
        let before = engine.compute(&state, vp)[&LayoutSlot::ViewerContainer];
        state.sidebar_collapsed = true;
        let after = engine.compute(&state, vp)[&LayoutSlot::ViewerContainer];
        assert!(after.width > before.width, "{after:?} vs {before:?}");
        assert_eq!(after.right(), before.right());
    }
}
