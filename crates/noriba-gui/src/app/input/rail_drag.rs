//! #239: the reorder drag of a rail tile. A press arms it, a move past
//! `DRAG_THRESHOLD_DIP` starts it, a release drops it through
//! `App::move_project` (the drop index comes from the same rail the draw
//! walk builds). Mouse moves never cancel it (invariants §4).

use noriba_gallery::widgets::{ProjectRail, RailDragView};

use crate::app::App;
use crate::app::input::router::InputRouter;
use crate::state::ids::ProjectId;
use crate::widget_id::WidgetId;
use crate::widget_tree::WidgetNode;
use crate::widget_tree::draw::gallery_sidebar_from_node;

/// The pointer must move this far (DIP, either axis) from the press before a
/// click on a tile turns into a drag.
pub(super) const DRAG_THRESHOLD_DIP: f32 = 4.0;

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
        });
    }

    /// Updates the pointer; returns true when the drag is (now) started.
    pub(in crate::app) fn rail_drag_move(&mut self, at: (f32, f32)) -> bool {
        let Some(drag) = self.rail_drag.as_mut() else {
            return false;
        };
        drag.pointer = at;
        if drag.started {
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
        true
    }

    /// Started: reorder through `move_project` at the drop index; else nothing.
    /// The drag is gone afterwards in both cases.
    pub(in crate::app) fn rail_drag_release(&mut self) {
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
        let Some(rail) = gallery_sidebar_from_node(node, None).map(|sidebar| sidebar.rail) else {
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
        app.invalidate();
        true
    }
}
