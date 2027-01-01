//! #239: the reorder drag of a rail tile. A press arms it, a move past
//! `DRAG_THRESHOLD_DIP` starts it, a release drops it through
//! `App::move_project` (the drop index comes from the same rail the draw
//! walk builds). Mouse moves never cancel it (invariants §4).

use std::time::{Duration, Instant};

use noriba_gallery::primitives::Rect;
use noriba_gallery::widgets::{ProjectRail, RailDragView};

use crate::app::App;
use crate::app::frame_deadlines::DeadlineKind;
use crate::app::input::router::InputRouter;
use crate::state::ids::ProjectId;
use crate::widget_id::WidgetId;
use crate::widget_tree::WidgetNode;
use crate::widget_tree::draw::gallery_sidebar_from_node;

/// The pointer must move this far (DIP, either axis) from the press before a
/// click on a tile turns into a drag.
pub(super) const DRAG_THRESHOLD_DIP: f32 = 4.0;

/// Height (DIP) of the bands at the top and bottom of the rail's list in
/// which a held drag auto-scrolls it.
pub(super) const AUTOSCROLL_EDGE_DIP: f32 = 24.0;

/// Auto-scroll speed (DIP per second) at the list's edge and beyond it.
const AUTOSCROLL_MAX_DIP_PER_S: f32 = 480.0;

/// Time between two auto-scroll steps.
const AUTOSCROLL_STEP: Duration = Duration::from_millis(16);

/// Signed auto-scroll speed (DIP per second) for a pointer at `pointer_y`:
/// 0 outside both edge bands, negative in the top band, positive in the
/// bottom band; linear from 0 at a band's inner edge to the maximum at the
/// list's edge (and clamped to it beyond). The bands are split at the list's
/// middle, so a list shorter than two bands still scrolls towards the nearer
/// edge.
fn autoscroll_velocity(pointer_y: f32, list: Rect) -> f32 {
    if pointer_y < list.y + list.height / 2.0 {
        let into_top = list.y + AUTOSCROLL_EDGE_DIP - pointer_y;
        if into_top > 0.0 {
            return -AUTOSCROLL_MAX_DIP_PER_S * (into_top / AUTOSCROLL_EDGE_DIP).min(1.0);
        }
    } else {
        let into_bottom = pointer_y - (list.bottom() - AUTOSCROLL_EDGE_DIP);
        if into_bottom > 0.0 {
            return AUTOSCROLL_MAX_DIP_PER_S * (into_bottom / AUTOSCROLL_EDGE_DIP).min(1.0);
        }
    }
    0.0
}

/// #239: a press on a rail tile that may become a reorder drag.
pub(in crate::app) struct RailDrag {
    pid: ProjectId,
    /// The press point in DIP.
    press: (f32, f32),
    /// The latest pointer point in DIP.
    pointer: (f32, f32),
    /// Press offset inside the dragged tile, taken when the drag starts.
    grab_dy: f32,
    /// The pointer moved past `DRAG_THRESHOLD_DIP` at least once.
    started: bool,
    /// When the last auto-scroll step ran; `None` outside the edge bands so a
    /// later entry does not jump.
    last_step: Option<Instant>,
}

impl RailDrag {
    #[cfg(test)]
    pub(in crate::app) fn pid(&self) -> ProjectId {
        self.pid
    }
    pub(in crate::app) fn started(&self) -> bool {
        self.started
    }
    #[cfg(test)]
    pub(in crate::app) fn pointer(&self) -> (f32, f32) {
        self.pointer
    }
    #[cfg(test)]
    pub(in crate::app) fn last_step(&self) -> Option<Instant> {
        self.last_step
    }
    #[cfg(test)]
    pub(in crate::app) fn grab_dy(&self) -> f32 {
        self.grab_dy
    }
}

impl App {
    pub(in crate::app) fn rail_drag(&self) -> Option<&RailDrag> {
        self.rail_drag.as_ref()
    }

    /// A `RailDrag` exists, started or not.
    pub(in crate::app) fn is_rail_dragging(&self) -> bool {
        self.rail_drag.is_some()
    }

    pub(in crate::app) fn rail_drag_press(&mut self, pid: ProjectId, at: (f32, f32)) {
        self.rail_drag = Some(RailDrag {
            pid,
            press: at,
            pointer: at,
            grab_dy: 0.0,
            started: false,
            last_step: None,
        });
    }

    #[cfg(test)]
    pub(in crate::app) fn test_set_rail_last_step(&mut self, at: Option<Instant>) {
        if let Some(drag) = self.rail_drag.as_mut() {
            drag.last_step = at;
        }
    }

    /// Updates the pointer; returns true when the drag is (now) started.
    pub(in crate::app) fn rail_drag_move(&mut self, at: (f32, f32)) -> bool {
        let Some(drag) = self.rail_drag.as_mut() else {
            return false;
        };
        drag.pointer = at;
        if drag.started {
            self.step_rail_autoscroll(Instant::now());
            return true;
        }
        let dx = at.0 - drag.press.0;
        let dy = at.1 - drag.press.1;
        if dx.abs() < DRAG_THRESHOLD_DIP && dy.abs() < DRAG_THRESHOLD_DIP {
            return false;
        }
        let (pid, press_y) = (drag.pid, drag.press.1);
        // The tile rect in `last_tree` already carries the press-time reveal
        // scroll; without it the grip falls back to the tile's middle.
        let tile_top = match self.last_sidebar_node() {
            Some(WidgetNode::Sidebar { tiles, .. }) => {
                tiles.iter().find(|t| t.pid == pid).map(|t| t.rect.y)
            }
            _ => None,
        };
        let grab_dy = tile_top.map_or(ProjectRail::CELL_PX / 2.0, |top| press_y - top);
        if let Some(drag) = self.rail_drag.as_mut() {
            drag.grab_dy = grab_dy;
            drag.started = true;
        }
        self.step_rail_autoscroll(Instant::now());
        true
    }

    /// One auto-scroll step while a started drag's pointer is in an edge band
    /// of the rail's list and there is room to scroll that way: scrolls by
    /// the speed times the time since the last step (the first step in a band
    /// only records the time) and arms the next. Otherwise forgets the last
    /// step and disarms.
    pub(in crate::app) fn step_rail_autoscroll(&mut self, now: Instant) {
        let plan = self.rail_drag.as_ref().filter(|d| d.started).and_then(|d| {
            let rail = gallery_sidebar_from_node(self.last_sidebar_node()?, None, None)?.rail;
            let list = rail.list_rect();
            Some((
                autoscroll_velocity(d.pointer.1, list),
                rail.max_scroll(),
                d.last_step,
            ))
        });
        let scroll = self.state.rail_scroll_y;
        let Some((v, max, last)) =
            plan.filter(|&(v, max, _)| (v < 0.0 && scroll > 0.0) || (v > 0.0 && scroll < max))
        else {
            if let Some(drag) = self.rail_drag.as_mut() {
                drag.last_step = None;
            }
            self.frame_deadlines.disarm(DeadlineKind::RailAutoScroll);
            return;
        };
        if let Some(t) = last {
            self.state.rail_scroll_y =
                (scroll + v * now.saturating_duration_since(t).as_secs_f32()).clamp(0.0, max);
            if self.state.rail_scroll_y != scroll {
                // A scroll by time alone: the next frame may be a partial one
                // that would not redraw the rail.
                self.frame_policy.note_external_change();
            }
        }
        if let Some(drag) = self.rail_drag.as_mut() {
            drag.last_step = Some(now);
        }
        self.arm_frame_deadline(DeadlineKind::RailAutoScroll, now + AUTOSCROLL_STEP);
    }

    /// Started: reorder through `move_project` at the drop index; else nothing.
    /// The drag is gone afterwards in both cases.
    pub(in crate::app) fn rail_drag_release(&mut self) {
        self.frame_deadlines.disarm(DeadlineKind::RailAutoScroll);
        let Some(drag) = self.rail_drag.take() else {
            return;
        };
        if !drag.started {
            return;
        }
        // The source index and the slots both come from the same Sidebar
        // node, so a project removed since the last frame cannot skew them.
        let Some(node) = self.last_sidebar_node() else {
            return;
        };
        let WidgetNode::Sidebar { tiles, .. } = node else {
            return;
        };
        let Some(source) = tiles.iter().position(|t| t.pid == drag.pid) else {
            return;
        };
        let Some(rail) = gallery_sidebar_from_node(node, None, None).map(|sidebar| sidebar.rail)
        else {
            return;
        };
        let view = RailDragView {
            source,
            pointer_y: drag.pointer.1,
            grab_dy: drag.grab_dy,
        };
        if rail.drop_moves(&view) {
            self.move_project(drag.pid, rail.drop_index(&view));
        }
    }

    /// Drops the drag; a no-op without one. Only a started drag has a floating
    /// tile to remove, so only it asks for a frame.
    pub(in crate::app) fn cancel_rail_drag(&mut self) {
        self.frame_deadlines.disarm(DeadlineKind::RailAutoScroll);
        if let Some(drag) = self.rail_drag.take()
            && drag.started
        {
            self.invalidate();
        }
    }

    /// The `RailDragView` for the current frame, `None` unless started and
    /// `pid` is still a project (its index is looked up by pid each time).
    pub(in crate::app) fn rail_drag_view(&self) -> Option<RailDragView> {
        let drag = self.rail_drag.as_ref().filter(|d| d.started)?;
        let source = self.state.projects.iter().position(|p| p.id == drag.pid)?;
        Some(RailDragView {
            source,
            pointer_y: drag.pointer.1,
            grab_dy: drag.grab_dy,
        })
    }
}

impl InputRouter {
    /// The project of a rail tile hit, `None` for any other widget.
    pub(super) fn rail_tile_pid(widget: &WidgetId) -> Option<ProjectId> {
        match widget {
            WidgetId::SidebarProject(pid) => Some(*pid),
            _ => None,
        }
    }

    /// Esc while a rail drag is started cancels it. Esc's `WM_CHAR` never reaches
    /// the PTY (`char_to_key_event` drops 0x1B), so nothing is armed for it.
    pub(super) fn cancel_rail_drag_on_esc(&mut self, app: &mut App, vk: u32) -> bool {
        if vk != 0x1B || !app.rail_drag().is_some_and(RailDrag::started) {
            return false;
        }
        app.cancel_rail_drag();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noriba_gallery::primitives::Rect;

    fn list() -> Rect {
        Rect::new(0.0, 100.0, 60.0, 400.0)
    }

    #[test]
    fn velocity_is_zero_in_the_middle_and_at_the_inner_edges() {
        let l = list();
        assert_eq!(autoscroll_velocity(300.0, l), 0.0);
        assert_eq!(autoscroll_velocity(100.0 + AUTOSCROLL_EDGE_DIP, l), 0.0);
        assert_eq!(autoscroll_velocity(500.0 - AUTOSCROLL_EDGE_DIP, l), 0.0);
    }

    #[test]
    fn velocity_is_max_at_and_beyond_the_edges_with_the_right_sign() {
        let l = list();
        assert_eq!(autoscroll_velocity(100.0, l), -AUTOSCROLL_MAX_DIP_PER_S);
        assert_eq!(autoscroll_velocity(40.0, l), -AUTOSCROLL_MAX_DIP_PER_S);
        assert_eq!(autoscroll_velocity(500.0, l), AUTOSCROLL_MAX_DIP_PER_S);
        assert_eq!(autoscroll_velocity(900.0, l), AUTOSCROLL_MAX_DIP_PER_S);
    }

    #[test]
    fn a_list_shorter_than_two_bands_scrolls_towards_the_nearer_edge() {
        let short = Rect::new(0.0, 100.0, 60.0, 20.0);
        assert!(autoscroll_velocity(119.0, short) > 0.0);
        assert!(autoscroll_velocity(101.0, short) < 0.0);
        let flat = Rect::new(0.0, 100.0, 60.0, 0.0);
        assert!(autoscroll_velocity(110.0, flat) > 0.0);
        assert!(autoscroll_velocity(90.0, flat) < 0.0);
    }

    #[test]
    fn a_nan_pointer_does_not_scroll() {
        assert_eq!(autoscroll_velocity(f32::NAN, list()), 0.0);
    }

    #[test]
    fn velocity_is_half_max_in_the_middle_of_a_band() {
        let l = list();
        let half = AUTOSCROLL_MAX_DIP_PER_S / 2.0;
        let mid = AUTOSCROLL_EDGE_DIP / 2.0;
        assert!((autoscroll_velocity(100.0 + mid, l) + half).abs() < 1e-3);
        assert!((autoscroll_velocity(500.0 - mid, l) - half).abs() < 1e-3);
    }
}
