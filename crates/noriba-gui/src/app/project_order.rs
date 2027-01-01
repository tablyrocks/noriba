//! Reordering the projects of the rail (#239) and the terminals of a project
//! (#476) through `App`.

use super::App;
use crate::state::ids::{ProjectId, TerminalId};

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
            self.after_move();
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
            self.after_move();
        }
        moved
    }

    /// #476: move `tid` to `to` within its project (see
    /// `AppState::move_terminal`). No-op under a modal.
    pub fn move_terminal(&mut self, tid: TerminalId, to: usize) -> bool {
        let moved = self.state.modal_stack.is_empty() && self.state.move_terminal(tid, to);
        if moved {
            self.after_move();
        }
        moved
    }

    /// #476: the active terminal one place left or right (View menu). False
    /// for another PC's terminal, at the end, or under a modal.
    pub fn move_active_terminal(&mut self, left: bool) -> bool {
        let Some(active) = self.state.active_terminal else {
            return false;
        };
        let moved = self.state.modal_stack.is_empty()
            && self
                .state
                .move_terminal_by(active, if left { -1 } else { 1 });
        if moved {
            self.after_move();
        }
        moved
    }

    /// Save the new order and repaint after a move happened.
    fn after_move(&self) {
        self.mark_dirty();
        self.invalidate();
    }
}
