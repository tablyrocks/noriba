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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::project::{TerminalSpec, TerminalStatus};
    use crate::state::shell_choice::ShellChoice;

    fn push_terminal(s: &mut AppState, pid: ProjectId) -> TerminalId {
        let tid = TerminalId::new();
        let project = s.projects.iter_mut().find(|p| p.id == pid).unwrap();
        project.terminals.push(TerminalSpec {
            id: tid,
            shell: ShellChoice::PowerShell5,
            name: String::new(),
            cwd: None,
            status: TerminalStatus::Alive,
            profile_id: None,
            command: None,
        });
        tid
    }

    #[test]
    fn cycle_step_returns_to_the_last_seen_terminal_without_touching_the_mru() {
        let (mut s, a) = AppState::seeded();
        let b = s.add_project("b".into());
        let a1 = push_terminal(&mut s, a);
        let _b1 = push_terminal(&mut s, b);
        let b2 = push_terminal(&mut s, b);
        s.set_active_terminal(b2);
        s.set_active_terminal(a1);
        let mru = s.project_mru.clone();

        s.cycle_step(b);

        assert_eq!(s.active_terminal, Some(b2));
        assert_eq!(s.project_mru, mru);
    }

    #[test]
    fn a_closed_background_last_seen_terminal_falls_back_to_the_first() {
        let (mut s, a) = AppState::seeded();
        let b = s.add_project("b".into());
        let a1 = push_terminal(&mut s, a);
        let b1 = push_terminal(&mut s, b);
        let b2 = push_terminal(&mut s, b);
        s.set_active_terminal(b2);
        s.set_active_terminal(a1);

        s.close_terminal(b2);
        s.set_active_project(b);

        assert_eq!(s.active_terminal, Some(b1));
    }

    #[test]
    fn closing_the_active_terminal_remembers_its_replacement_as_last_seen() {
        let (mut s, a) = AppState::seeded();
        let x = s.add_project("x".into());
        let _a1 = push_terminal(&mut s, a);
        let a2 = push_terminal(&mut s, a);
        let a3 = push_terminal(&mut s, a);
        push_terminal(&mut s, x);
        s.set_active_terminal(a2);
        s.sidebar_reveal_pending = false;

        assert_eq!(s.close_terminal(a2), Some(a3));
        assert_eq!(s.active_terminal, Some(a3));
        assert!(s.sidebar_reveal_pending);

        s.set_active_project(x);
        s.set_active_project(a);
        assert_eq!(s.active_terminal, Some(a3));
    }

    #[test]
    fn deleting_the_active_project_activates_the_most_recent_other_project() {
        let (mut s, a) = AppState::seeded();
        let b = s.add_project("b".into());
        let c = s.add_project("c".into());
        push_terminal(&mut s, a);
        let _b1 = push_terminal(&mut s, b);
        let b2 = push_terminal(&mut s, b);
        let c1 = push_terminal(&mut s, c);
        s.set_active_project(a);
        s.set_active_terminal(b2);
        s.set_active_terminal(c1);
        assert_eq!(s.project_mru, vec![c, b, a]);
        s.sidebar_reveal_pending = false;

        s.delete_project_cascade(c);

        assert_eq!(s.active_project, Some(b));
        assert_eq!(s.active_terminal, Some(b2));
        assert_eq!(s.project_mru, vec![b, a]);
        assert_eq!(s.last_active_terminal.get(&b), Some(&b2));
        assert!(s.sidebar_reveal_pending);
    }

    #[test]
    fn deleting_the_active_project_with_an_empty_mru_falls_back_to_display_order() {
        let (mut s, a) = AppState::seeded();
        let b = s.add_project("b".into());
        let a1 = push_terminal(&mut s, a);
        push_terminal(&mut s, b);
        s.active_project = Some(b);
        s.project_mru.clear();

        s.delete_project_cascade(b);

        assert_eq!(s.active_project, Some(a));
        assert_eq!(s.active_terminal, Some(a1));
        assert_eq!(s.project_mru, vec![a]);
    }

    #[test]
    fn deleting_the_last_project_leaves_nothing_active() {
        let (mut s, a) = AppState::seeded();
        push_terminal(&mut s, a);
        s.set_active_project(a);

        s.delete_project_cascade(a);

        assert_eq!(s.active_project, None);
        assert_eq!(s.active_terminal, None);
        assert!(s.project_mru.is_empty());
    }
}
