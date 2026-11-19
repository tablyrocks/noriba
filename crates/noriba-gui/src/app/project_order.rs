//! Reordering the projects of the rail through `App` (#239).

use super::App;
use crate::state::ids::ProjectId;

impl App {
    /// #239: move `pid` to `to` in the display order (see
    /// `AppState::move_project`). No-op under a modal. On a change the
    /// workspace is marked dirty (the order is saved) and the window repaints.
    pub fn move_project(&mut self, pid: ProjectId, to: usize) -> bool {
        if !self.state.modal_stack.is_empty() {
            return false;
        }
        let moved = self.state.move_project(pid, to);
        if moved {
            self.after_project_move();
        }
        moved
    }

    /// #239: the active project one place up (`up`) or down (View menu).
    /// False without an active project, at the end, or under a modal.
    pub fn move_active_project(&mut self, up: bool) -> bool {
        if !self.state.modal_stack.is_empty() {
            return false;
        }
        let Some(active) = self.state.active_project else {
            return false;
        };
        let moved = self.state.move_project_by(active, if up { -1 } else { 1 });
        if moved {
            self.after_project_move();
        }
        moved
    }

    /// Save the new order and repaint after a move happened.
    fn after_project_move(&self) {
        self.mark_dirty();
        self.invalidate();
    }
}
