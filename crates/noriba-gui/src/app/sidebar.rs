//! v0.5.1: collapsing the sidebar into the rail. The keyboard shortcut,
//! the `«` / `»` buttons and the View menu item all end up here.

use std::time::{Duration, Instant};

use noriba_gallery::widgets::{
    BOUNCE_FRAME, BOUNCE_HOP, BOUNCE_PERIOD, LabelPart, ProjectRail, SPIN_FRAME, SidebarListPane,
    SidebarPanel, StatusDot, TerminalListItem,
};

use super::{App, DeadlineKind, WheelOutcome};
use crate::state::window_state::MOTION_FRAME_DEFERRED_MS;
use crate::widget_tree::WidgetNode;
use crate::widget_tree::draw::{preview_card_badges, terminal_row_badges};

impl App {
    /// Flip `AppState::sidebar_collapsed`. `sidebar_width` is left alone
    /// so expanding restores the width. A splitter drag in progress is
    /// ended (the splitter is gone while collapsed and must not resize the
    /// hidden sidebar). The next frame relays the layout, which resizes
    /// the PTYs and moves the viewer like a splitter drag does.
    pub fn toggle_sidebar(&mut self) {
        self.end_splitter_drag();
        self.cancel_rail_drag();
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
    /// One wheel notch scrolls the list pane by three single-line rows (`row_height(1) == BUTTON_PX`).
    pub const LIST_WHEEL_PX: f32 = 3.0 * (SidebarListPane::BUTTON_PX + SidebarListPane::ROW_GAP_PX);

    /// The `WidgetNode::Sidebar` of the last rendered frame, if any.
    pub(in crate::app) fn last_sidebar_node(&self) -> Option<&WidgetNode> {
        self.last_tree
            .as_ref()?
            .nodes
            .iter()
            .find(|n| matches!(n, WidgetNode::Sidebar { .. }))
    }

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
        let rect = match self.last_sidebar_node()? {
            WidgetNode::Sidebar { rect, .. } => *rect,
            _ => return None,
        };
        if dip_x < rect.x
            || dip_x >= rect.x + rect.width
            || dip_y < rect.y
            || dip_y >= rect.y + rect.height
        {
            return None;
        }
        // #298: the list pane scrolls on its own; the next build clamps the top.
        let pane = self
            .last_sidebar_node()
            .filter(|node| matches!(node, WidgetNode::Sidebar { list: Some(_), .. }))
            .and_then(|node| crate::widget_tree::draw::gallery_sidebar_from_node(node, None, None))
            .and_then(|s| s.list_rect());
        if let Some(pane) = pane
            && dip_x >= pane.x
            && dip_y >= pane.y
            && dip_y < pane.y + pane.height
            && self.pins_pane_shown()
        {
            let next = (self.state.pins.scroll_y - notches as f32 * Self::LIST_WHEEL_PX).max(0.0);
            if next == self.state.pins.scroll_y {
                return Some(WheelOutcome::NoOp);
            }
            self.state.pins.scroll_y = next;
            self.window().invalidate();
            return Some(WheelOutcome::LocalScrolled);
        }
        if let Some(pane) = pane
            && dip_x >= pane.x
            && dip_y >= pane.y
            && dip_y < pane.y + pane.height
            && let Some(tid) = self.state.active_terminal
            && let Some(list) = self.state.lists.get(tid)
        {
            let next = (list.scroll_y - notches as f32 * Self::LIST_WHEEL_PX).max(0.0);
            if next == list.scroll_y {
                return Some(WheelOutcome::NoOp);
            }
            self.state.lists.set_scroll_y(tid, next);
            self.window().invalidate();
            return Some(WheelOutcome::LocalScrolled);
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
    /// #446 prototype: the pane of the last frame shows the pins.
    fn pins_pane_shown(&self) -> bool {
        matches!(
            self.last_sidebar_node(),
            Some(WidgetNode::Sidebar { list: Some(l), .. }) if l.pins.is_some()
        )
    }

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

    /// #140 / #158 / #272: two motions share the motion setting. A *bounce*
    /// is a wait, error or done dot that hops (an appealing row, tile or
    /// visible card): frames are drawn only during the hop of each cycle, the
    /// non-ambient `Bounce` deadline asking for one every `BOUNCE_FRAME`
    /// while the hop runs and for the next hop's start while it rests
    /// (`next_bounce_frame`). A *spin* is a working agent's spinner (a row,
    /// tile, card or the main header): the non-ambient `Spin` deadline asks
    /// for a frame every `SPIN_FRAME` while one shows. Deferred (in the
    /// background while power-saving with the opt-in) both are stepped
    /// instead: `SidebarMotion` rides the 250 ms ambient grid and `Bounce` /
    /// `Spin` stay disarmed. A frame run because any of these deadlines is
    /// due must be full (the phase is a time-driven visual no request
    /// covers). Nothing moving, or motion off, disarms all three.
    pub(super) fn sync_status_motion_deadline(
        &mut self,
        tree: &crate::widget_tree::WidgetTree,
        now: Instant,
    ) {
        if [
            DeadlineKind::SidebarMotion,
            DeadlineKind::Bounce,
            DeadlineKind::Spin,
        ]
        .into_iter()
        .any(|kind| {
            self.frame_deadlines
                .deadline_of(kind)
                .is_some_and(|at| at <= now)
        }) {
            self.frame_policy.note_external_change();
        }
        let (bounce, spin) = (tree_has_bounce(tree), tree_has_spin(tree));
        if !(self.animations.sidebar_motion && (bounce || spin)) {
            self.frame_deadlines.disarm(DeadlineKind::SidebarMotion);
            self.frame_deadlines.disarm(DeadlineKind::Bounce);
            self.frame_deadlines.disarm(DeadlineKind::Spin);
            return;
        }
        let interval_ms = self
            .state
            .window_state
            .motion_frame_interval_ms(self.settings.power.battery_defer_background_ticks);
        if interval_ms == MOTION_FRAME_DEFERRED_MS {
            self.frame_deadlines.disarm(DeadlineKind::Bounce);
            self.frame_deadlines.disarm(DeadlineKind::Spin);
            self.arm_ambient_deadline(
                DeadlineKind::SidebarMotion,
                now + Duration::from_millis(interval_ms),
            );
        } else {
            self.frame_deadlines.disarm(DeadlineKind::SidebarMotion);
            if bounce {
                self.arm_frame_deadline(
                    DeadlineKind::Bounce,
                    next_bounce_frame(now, self.animations.motion_origin),
                );
            } else {
                self.frame_deadlines.disarm(DeadlineKind::Bounce);
            }
            if spin {
                self.arm_frame_deadline(DeadlineKind::Spin, now + SPIN_FRAME);
            } else {
                self.frame_deadlines.disarm(DeadlineKind::Spin);
            }
        }
    }
}

/// #158: when the next bounce frame is wanted: `BOUNCE_FRAME` after `now`
/// while the hop (the first `BOUNCE_HOP` of each `BOUNCE_PERIOD` from
/// `origin`) runs, else the start of the next hop.
pub(crate) fn next_bounce_frame(now: Instant, origin: Instant) -> Instant {
    let period = BOUNCE_PERIOD.as_nanos();
    let pos = now.saturating_duration_since(origin).as_nanos() % period;
    if pos < BOUNCE_HOP.as_nanos() {
        now + BOUNCE_FRAME
    } else {
        now + Duration::from_nanos((period - pos) as u64)
    }
}

/// #158 / #272: whether any dot that bounces is in the tree: an appealing
/// sidebar row or an appealing card of a carousel that is present (a hidden
/// carousel, #139, has no node) whose status dot `bounces()` (a wait, error or
/// done mark; a working agent spins instead, see `tree_has_spin`), or a rail
/// tile whose indicator bounces.
pub(crate) fn tree_has_bounce(tree: &crate::widget_tree::WidgetTree) -> bool {
    tree.nodes.iter().any(|n| match n {
        WidgetNode::Sidebar {
            tiles,
            current,
            elsewhere,
            ..
        } => {
            tiles.iter().any(|t| t.rail_tile().bounces())
                || current.iter().chain(elsewhere).any(|r| {
                    r.appeal
                        && terminal_row_badges(r)
                            .status_dot()
                            .is_some_and(StatusDot::bounces)
                })
        }
        WidgetNode::PreviewCarousel { cards, .. } => cards.iter().any(|c| {
            c.appeal
                && preview_card_badges(c)
                    .status_dot()
                    .is_some_and(StatusDot::bounces)
        }),
        _ => false,
    })
}

/// #272: whether any working-agent spinner is in the tree: a sidebar row, a
/// rail tile, a present carousel card, or the main header's status label.
/// The spin does not depend on `appeal`.
pub(crate) fn tree_has_spin(tree: &crate::widget_tree::WidgetTree) -> bool {
    tree.nodes.iter().any(|n| match n {
        WidgetNode::Sidebar {
            tiles,
            current,
            elsewhere,
            ..
        } => {
            tiles.iter().any(|t| t.rail_tile().spins())
                || current.iter().chain(elsewhere).any(|r| {
                    terminal_row_badges(r)
                        .status_dot()
                        .is_some_and(StatusDot::spins)
                })
        }
        WidgetNode::PreviewCarousel { cards, .. } => cards.iter().any(|c| {
            preview_card_badges(c)
                .status_dot()
                .is_some_and(StatusDot::spins)
        }),
        WidgetNode::MainTerminalContainer {
            status_label: Some(label),
            ..
        } => label
            .parts
            .iter()
            .any(|p| matches!(p, LabelPart::Dot(d) if d.spins())),
        _ => false,
    })
}
