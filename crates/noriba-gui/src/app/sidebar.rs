//! v0.5.1: collapsing the sidebar into the rail. The keyboard shortcut,
//! the `«` / `»` buttons and the View menu item all end up here.

use std::time::{Duration, Instant};

use noriba_gallery::widgets::{ProjectRail, SidebarPanel, TerminalListItem};

use super::{App, DeadlineKind, WheelOutcome};
use crate::widget_tree::WidgetNode;

impl App {
    /// Flip `AppState::sidebar_collapsed`. `sidebar_width` is left alone
    /// so expanding restores the width. A splitter drag in progress is
    /// ended (the splitter is gone while collapsed and must not resize the
    /// hidden sidebar). The next frame relays the layout, which resizes
    /// the PTYs and moves the viewer like a splitter drag does.
    pub fn toggle_sidebar(&mut self) {
        self.end_splitter_drag();
        self.state.sidebar_collapsed = !self.state.sidebar_collapsed;
        // Bring the active row into view in the panel that just opened.
        self.state.sidebar_reveal_pending = true;
        self.mark_dirty();
        // Main window only: a modal blocks the toggle, so no modal window
        // shows anything that changed.
        self.window().invalidate();
    }

    /// One wheel notch scrolls the rail by three tiles.
    pub const RAIL_WHEEL_PX: f32 = 3.0 * (ProjectRail::CELL_PX + ProjectRail::TILE_GAP_PX);
    /// One wheel notch scrolls the panel by three rows.
    pub const PANEL_WHEEL_PX: f32 = 3.0 * (TerminalListItem::HEIGHT_PX + SidebarPanel::ROW_GAP_PX);

    /// Wheel over the sidebar: `Some(outcome)` when the pointer (DIP) is
    /// inside the last tree's sidebar rect, `None` otherwise. The next
    /// build clamps the top; this clamps below at 0. Offsets are not
    /// persisted, so nothing is marked dirty.
    pub(crate) fn wheel_over_sidebar(
        &mut self,
        notches: i32,
        dip_x: f32,
        dip_y: f32,
    ) -> Option<WheelOutcome> {
        let rect = self
            .last_tree
            .as_ref()?
            .nodes
            .iter()
            .find_map(|n| match n {
                WidgetNode::Sidebar { rect, .. } => Some(*rect),
                _ => None,
            })?;
        if dip_x < rect.x
            || dip_x >= rect.x + rect.width
            || dip_y < rect.y
            || dip_y >= rect.y + rect.height
        {
            return None;
        }
        let on_rail = dip_x < rect.x + ProjectRail::WIDTH_PX;
        let (slot, step) = if on_rail {
            (&mut self.state.rail_scroll_y, Self::RAIL_WHEEL_PX)
        } else {
            (&mut self.state.panel_scroll_y, Self::PANEL_WHEEL_PX)
        };
        let next = (*slot - notches as f32 * step).max(0.0);
        if next == *slot {
            return Some(WheelOutcome::NoOp);
        }
        *slot = next;
        self.window().invalidate();
        Some(WheelOutcome::LocalScrolled)
    }
}

impl App {
    /// #90: the ELSEWHERE rows show how long a terminal has waited, in
    /// minutes. While one of them does, ask for a frame a minute from now;
    /// a frame run because that deadline is due must be full (the age is a
    /// time-driven visual no request covers).
    pub(super) fn sync_sidebar_age_deadline(
        &mut self,
        tree: &crate::widget_tree::WidgetTree,
        now: Instant,
    ) {
        if self
            .frame_deadlines
            .deadline_of(DeadlineKind::SidebarAge)
            .is_some_and(|at| at <= now)
        {
            self.frame_policy.note_external_change();
        }
        let shows_age = tree.nodes.iter().any(|n| match n {
            WidgetNode::Sidebar { elsewhere, .. } => {
                elsewhere.iter().any(|row| row.trailing.is_some())
            }
            _ => false,
        });
        if shows_age {
            self.arm_frame_deadline(DeadlineKind::SidebarAge, now + Duration::from_secs(60));
        } else {
            self.frame_deadlines.disarm(DeadlineKind::SidebarAge);
        }
    }

    /// #140 (spec §4): while a sidebar badge moves (a running spinner, a
    /// breathing dot, an attention ripple) and the motion setting is on, ask
    /// for a frame one motion interval from now (100 ms, 250 ms deferred in
    /// the background on battery); a frame run because that deadline is due
    /// must be full (the phase is a time-driven visual no request covers).
    /// Nothing moving, or motion off, disarms it.
    pub(super) fn sync_sidebar_motion_deadline(
        &mut self,
        tree: &crate::widget_tree::WidgetTree,
        now: Instant,
    ) {
        if self
            .frame_deadlines
            .deadline_of(DeadlineKind::SidebarMotion)
            .is_some_and(|at| at <= now)
        {
            self.frame_policy.note_external_change();
        }
        if self.animations.sidebar_motion && tree_has_sidebar_motion(tree) {
            let interval_ms = self
                .state
                .window_state
                .motion_frame_interval_ms(self.settings.power.battery_defer_background_ticks);
            self.arm_ambient_deadline(
                DeadlineKind::SidebarMotion,
                now + Duration::from_millis(interval_ms),
            );
        } else {
            self.frame_deadlines.disarm(DeadlineKind::SidebarMotion);
        }
    }
}

/// #140: whether any sidebar row or rail tile shows moving ornament, that is
/// a running or an attention-appealing terminal or project. A tile moves only
/// when its drawn indicator does: the rail's priority is Waiting > Error >
/// Done > Running, so a running tile outranked by a count draws a static dot.
pub(crate) fn tree_has_sidebar_motion(tree: &crate::widget_tree::WidgetTree) -> bool {
    tree.nodes.iter().any(|n| match n {
        WidgetNode::Sidebar {
            tiles,
            current,
            elsewhere,
            ..
        } => {
            tiles
                .iter()
                .any(|t| t.appeal || (t.running && t.waiting == 0 && t.errors == 0 && t.done == 0))
                || current
                    .iter()
                    .chain(elsewhere)
                    .any(|r| r.is_running || r.appeal)
        }
        _ => false,
    })
}
