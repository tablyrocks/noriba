//! #87: selection helpers that see remote terminals as well as local ones.
//! They live apart from `app_state.rs` to keep that file under its size guideline.

use crate::state::app_state::AppState;
use crate::state::ids::{ProjectId, TerminalId};

impl AppState {
    /// Which project owns `tid`, local or remote.
    pub fn project_of_any(&self, tid: TerminalId) -> Option<ProjectId> {
        self.find_project_of(tid)
            .or_else(|| self.remote.get(tid).map(|r| r.project))
    }

    /// The name every UI surface shows for `tid`, local or remote.
    pub fn display_name_of_any(&self, tid: TerminalId) -> Option<String> {
        match self.find_terminal(tid) {
            Some(spec) => Some(spec.display_name()),
            None => self.remote.get(tid).map(|r| r.name.clone()),
        }
    }

    pub fn is_remote(&self, tid: TerminalId) -> bool {
        self.remote.get(tid).is_some()
    }

    /// The terminals of `pid` in carousel order: local ones in project order,
    /// then the remote ones by host and name. The single order the carousel
    /// and `ensure_preview_visible` agree on.
    pub fn terminal_rows(&self, pid: ProjectId) -> Vec<TerminalId> {
        let mut rows: Vec<TerminalId> = self
            .projects
            .iter()
            .find(|p| p.id == pid)
            .map(|p| p.terminals.iter().map(|t| t.id).collect())
            .unwrap_or_default();
        rows.extend(self.remote.of_project(pid).map(|t| t.id));
        rows
    }
}
