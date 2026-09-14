//! One variant per drawable node in the P3 widget tree (spec §4.1).
//! `widget_tree::build::build_widget_tree` is the sole producer; Task 4's
//! draw walk and Task 6's hit-test rebuild are the consumers.

use noriba_gallery::primitives::Rect;

use crate::state::ids::{ProjectId, TerminalId};

/// One row in the sidebar's project list, already positioned (spec
/// §4.1's `ProjectNode`).
pub struct ProjectRow {
    pub pid: ProjectId,
    pub rect: Rect,
    pub name: String,
    pub terminal_count: usize,
    pub expanded: bool,
    /// Empty when `expanded` is false — collapsed rows have no on-screen
    /// child geometry to hit-test or draw.
    pub terminals: Vec<TerminalRow>,
}

/// One terminal row nested under an expanded `ProjectRow` (spec §4.1's
/// `TerminalListItem`).
pub struct TerminalRow {
    pub tid: TerminalId,
    pub rect: Rect,
    pub name: String,
    pub active: bool,
}

/// One card in the `PreviewCarousel` (spec §4.1's `PreviewCard`). Card
/// iteration itself lands in Task 12 — `build_widget_tree` emits an empty
/// `cards` list for now.
pub struct PreviewCardLayout {
    pub tid: TerminalId,
    pub rect: Rect,
    pub name: String,
    pub active: bool,
}

/// A single drawable node of the P3 widget tree. `widget_tree::WidgetTree`
/// holds these flat, in draw order (Z-order back-to-front).
pub enum WidgetNode {
    Sidebar {
        rect: Rect,
        project_rows: Vec<ProjectRow>,
    },
    Splitter {
        rect: Rect,
    },
    ProjectHeaderBar {
        rect: Rect,
        /// `None` only when there is no active project — mirrors
        /// `project_name`'s optionality even though in practice this
        /// variant is only emitted from the branch where an active
        /// project is known to exist (see `build_widget_tree`).
        pid: Option<ProjectId>,
        project_name: Option<String>,
        is_default: bool,
    },
    PreviewCarousel {
        rect: Rect,
        viewport_rect: Rect,
        prev_rect: Rect,
        next_rect: Rect,
        cards: Vec<PreviewCardLayout>,
        prev_enabled: bool,
        next_enabled: bool,
    },
    MainTerminalContainer {
        rect: Rect,
        active_terminal: Option<TerminalId>,
        session_name: Option<String>,
    },
    /// Shown in place of the entire RightSide when the active project has
    /// no terminals (spec §4.1).
    Empty {
        rect: Rect,
    },
}
