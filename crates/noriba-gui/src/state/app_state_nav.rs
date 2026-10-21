//! Navigation bookkeeping on `AppState`: the MRU project order and the
//! terminal last seen in each project (spec D4 / decision 6). The display
//! order (`AppState::projects`) is never touched here.

use crate::state::app_state::AppState;
use crate::state::ids::{ProjectId, TerminalId};

impl AppState {
    /// Move `pid` to the front of `project_mru`, inserting it when absent.
    pub fn touch_project_mru(&mut self, pid: ProjectId) {
        self.project_mru.retain(|p| *p != pid);
        self.project_mru.insert(0, pid);
    }

    /// The terminal to activate next in `pid`: the last-seen one while it is
    /// still listed in `terminal_rows(pid)`, otherwise the first row.
    pub fn preferred_terminal_of(&self, pid: ProjectId) -> Option<TerminalId> {
        let rows = self.terminal_rows(pid);
        self.last_active_terminal
            .get(&pid)
            .copied()
            .filter(|tid| rows.contains(tid))
            .or_else(|| rows.first().copied())
    }

    /// After boot / restore: build `project_mru` in display order and move
    /// the active project to the front.
    pub fn seed_project_mru(&mut self) {
        self.project_mru = self.projects.iter().map(|p| p.id).collect();
        if let Some(active) = self.active_project {
            self.touch_project_mru(active);
        }
    }
}
