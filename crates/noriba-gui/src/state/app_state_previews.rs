//! #139: whether a project's preview carousel shows, and the per-project hide.
//! They live apart from `app_state.rs` to keep that file under its size guideline.

use crate::state::app_state::AppState;
use crate::state::ids::ProjectId;
use crate::state::project::HiddenRows;

impl AppState {
    /// The previews can be hidden or shown by hand only with two or more rows.
    pub fn previews_toggle_available(&self, pid: ProjectId) -> bool {
        self.terminal_rows(pid).len() >= 2
    }

    /// Whether `pid`'s preview carousel shows (spec section 3.1): two or more
    /// rows, and no hide that was made for exactly this row set.
    pub fn previews_shown(&self, pid: ProjectId) -> bool {
        let rows = self.terminal_rows(pid);
        if rows.len() < 2 {
            return false;
        }
        let hidden = self
            .projects
            .iter()
            .find(|p| p.id == pid)
            .and_then(|p| p.previews_hidden.as_ref());
        hidden != Some(&HiddenRows::of(&rows))
    }

    pub fn active_previews_shown(&self) -> bool {
        self.active_project.is_some_and(|p| self.previews_shown(p))
    }

    /// Hide the previews of `pid`, or show them again. Does nothing (and
    /// returns `false`) when the toggle is not available.
    pub fn toggle_previews_hidden(&mut self, pid: ProjectId) -> bool {
        if !self.previews_toggle_available(pid) {
            return false;
        }
        let rows = self.terminal_rows(pid);
        let Some(project) = self.projects.iter_mut().find(|p| p.id == pid) else {
            return false;
        };
        project.previews_hidden = match project.previews_hidden {
            Some(_) => None,
            None => Some(HiddenRows::of(&rows)),
        };
        true
    }

    /// Drop a hide that was made for another row set (a row added, closed or
    /// swapped). Returns whether a hide was dropped.
    pub fn reset_changed_previews_hidden(&mut self, pid: ProjectId) -> bool {
        let current = HiddenRows::of(&self.terminal_rows(pid));
        let Some(project) = self.projects.iter_mut().find(|p| p.id == pid) else {
            return false;
        };
        match &project.previews_hidden {
            Some(h) if *h != current => {
                project.previews_hidden = None;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ids::TerminalId;
    use crate::state::project::{TerminalSpec, TerminalStatus};
    use crate::state::shell_choice::ShellChoice;

    fn add(state: &mut AppState, pid: ProjectId) -> TerminalId {
        let id = TerminalId::new();
        state
            .projects
            .iter_mut()
            .find(|p| p.id == pid)
            .unwrap()
            .terminals
            .push(TerminalSpec {
                home: None,
                id,
                shell: ShellChoice::platform_default(),
                name: "t".into(),
                cwd: None,
                status: TerminalStatus::Alive,
                messaging: None,
            });
        id
    }

    fn with_rows(n: usize) -> (AppState, ProjectId, Vec<TerminalId>) {
        let (mut state, pid) = AppState::seeded();
        let ids = (0..n).map(|_| add(&mut state, pid)).collect();
        (state, pid, ids)
    }

    fn hidden(state: &AppState, pid: ProjectId) -> Option<HiddenRows> {
        state
            .projects
            .iter()
            .find(|p| p.id == pid)
            .unwrap()
            .previews_hidden
            .clone()
    }

    #[test]
    fn one_row_never_shows_and_cannot_toggle() {
        for n in 0..=1 {
            let (mut state, pid, _) = with_rows(n);
            assert!(!state.previews_shown(pid));
            assert!(!state.previews_toggle_available(pid));
            assert!(!state.toggle_previews_hidden(pid));
            assert_eq!(hidden(&state, pid), None);
        }
    }

    #[test]
    fn two_rows_show_until_toggled_and_back() {
        let (mut state, pid, _) = with_rows(2);
        state.active_project = Some(pid);
        assert!(state.previews_toggle_available(pid));
        assert!(state.previews_shown(pid));
        assert!(state.active_previews_shown());
        assert!(state.toggle_previews_hidden(pid));
        assert!(!state.previews_shown(pid));
        assert!(!state.active_previews_shown());
        assert!(hidden(&state, pid).is_some());
        assert!(state.toggle_previews_hidden(pid));
        assert!(state.previews_shown(pid));
        assert_eq!(hidden(&state, pid), None);
    }

    #[test]
    fn adding_a_row_resets_the_hide() {
        let (mut state, pid, _) = with_rows(2);
        state.toggle_previews_hidden(pid);
        add(&mut state, pid);
        assert!(hidden(&state, pid).is_some());
        assert!(state.reset_changed_previews_hidden(pid));
        assert!(state.previews_shown(pid));
        assert_eq!(hidden(&state, pid), None);
    }

    #[test]
    fn removing_a_row_down_to_two_resets_the_hide() {
        let (mut state, pid, ids) = with_rows(3);
        state.toggle_previews_hidden(pid);
        state
            .projects
            .iter_mut()
            .find(|p| p.id == pid)
            .unwrap()
            .terminals
            .retain(|t| t.id != ids[2]);
        assert!(state.reset_changed_previews_hidden(pid));
        assert!(state.previews_shown(pid));
    }

    #[test]
    fn swapping_a_row_resets_the_hide() {
        let (mut state, pid, ids) = with_rows(2);
        state.toggle_previews_hidden(pid);
        let c = TerminalId::new();
        state
            .projects
            .iter_mut()
            .find(|p| p.id == pid)
            .unwrap()
            .terminals
            .iter_mut()
            .find(|t| t.id == ids[1])
            .unwrap()
            .id = c;
        assert!(state.reset_changed_previews_hidden(pid));
        assert!(state.previews_shown(pid));
    }

    #[test]
    fn the_same_set_in_another_order_keeps_the_hide() {
        let (mut state, pid, _) = with_rows(3);
        state.toggle_previews_hidden(pid);
        state
            .projects
            .iter_mut()
            .find(|p| p.id == pid)
            .unwrap()
            .terminals
            .reverse();
        assert!(!state.reset_changed_previews_hidden(pid));
        assert!(!state.previews_shown(pid));
        assert!(hidden(&state, pid).is_some());
    }

    #[test]
    fn the_hide_is_per_project() {
        let (mut state, a, _) = with_rows(2);
        let b = state.add_project("b".into());
        add(&mut state, b);
        add(&mut state, b);
        state.toggle_previews_hidden(a);
        assert!(!state.previews_shown(a));
        assert!(state.previews_shown(b));
    }
}
