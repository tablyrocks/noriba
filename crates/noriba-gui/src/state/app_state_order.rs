//! Display order bookkeeping on `AppState`: moving a project within
//! `AppState::projects` (#239) and a terminal within its project (#476). MRU, the active project and the last-seen terminals
//! are never touched here.

use crate::state::app_state::AppState;
use crate::state::ids::{ProjectId, TerminalId};

impl AppState {
    /// Move `pid` to `to` in the display order (`to` indexes the order
    /// without `pid`, clamped to the end). Returns whether the order changed.
    /// Bumps `display_order_rev` and sets `sidebar_reveal_pending` when it did.
    /// Never touches `project_mru`, `active_project` or `last_active_terminal`.
    pub fn move_project(&mut self, pid: ProjectId, to: usize) -> bool {
        let Some(from) = self.projects.iter().position(|p| p.id == pid) else {
            return false;
        };
        let to = to.min(self.projects.len() - 1);
        if to == from {
            return false;
        }
        let project = self.projects.remove(from);
        self.projects.insert(to, project);
        self.display_order_rev += 1;
        self.sidebar_reveal_pending = true;
        true
    }

    /// One place up (`delta = -1`) or down (`+1`); false at either end.
    pub fn move_project_by(&mut self, pid: ProjectId, delta: isize) -> bool {
        match self.target_index_by(pid, delta) {
            Some(to) => self.move_project(pid, to),
            None => false,
        }
    }

    /// Where `pid` lands when moved by `delta` places, `None` when it cannot
    /// (unknown project, or already at that end). The index is into the order
    /// without `pid`, which equals the final index.
    fn target_index_by(&self, pid: ProjectId, delta: isize) -> Option<usize> {
        let from = self.projects.iter().position(|p| p.id == pid)?;
        let to = from.checked_add_signed(delta)?;
        (to < self.projects.len()).then_some(to)
    }

    /// Whether `pid` can move by `delta` (menu enablement).
    pub fn can_move_project_by(&self, pid: ProjectId, delta: isize) -> bool {
        self.target_index_by(pid, delta).is_some()
    }

    /// #476: where `tid` stands among the terminals of `pid` and how many
    /// there are. `None` for a terminal of another project or another PC.
    pub fn terminal_place(&self, pid: ProjectId, tid: TerminalId) -> Option<(usize, usize)> {
        let terminals = &self.projects.iter().find(|p| p.id == pid)?.terminals;
        let at = terminals.iter().position(|t| t.id == tid)?;
        Some((at, terminals.len()))
    }

    /// #476: move `tid` to `to` within its project (`to` indexes the order
    /// without `tid`, clamped to the end). Returns whether the order changed.
    /// Never touches the active or last-seen terminals, the MRU or
    /// `display_order_rev` (which counts project order changes only). The
    /// active terminal is brought into view when it is the one that moved.
    pub fn move_terminal(&mut self, tid: TerminalId, to: usize) -> bool {
        let Some(terminals) = self
            .projects
            .iter_mut()
            .map(|p| &mut p.terminals)
            .find(|ts| ts.iter().any(|t| t.id == tid))
        else {
            return false;
        };
        let Some(from) = terminals.iter().position(|t| t.id == tid) else {
            return false;
        };
        let to = to.min(terminals.len() - 1);
        if to == from {
            return false;
        }
        let terminal = terminals.remove(from);
        terminals.insert(to, terminal);
        if self.active_terminal == Some(tid) {
            self.ensure_preview_visible(tid);
            self.sidebar_reveal_pending = true;
        }
        true
    }

    /// The index `tid` lands at when moved by `delta` places within its
    /// project, `None` when it cannot.
    fn terminal_index_by(&self, tid: TerminalId, delta: isize) -> Option<usize> {
        let (from, count) = self
            .projects
            .iter()
            .find_map(|p| self.terminal_place(p.id, tid))?;
        from.checked_add_signed(delta).filter(|to| *to < count)
    }

    /// One place left (`delta = -1`) or right (`+1`); false at either end.
    pub fn move_terminal_by(&mut self, tid: TerminalId, delta: isize) -> bool {
        self.terminal_index_by(tid, delta)
            .is_some_and(|to| self.move_terminal(tid, to))
    }

    /// Whether `tid` can move by `delta` (menu enablement).
    pub fn can_move_terminal_by(&self, tid: TerminalId, delta: isize) -> bool {
        self.terminal_index_by(tid, delta).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::shell_choice::ShellChoice;

    /// Display order [a, b, c]; `a` is the default project.
    fn three() -> (AppState, ProjectId, ProjectId, ProjectId) {
        let (mut s, a) = AppState::seeded();
        let b = s.add_project("b".into());
        let c = s.add_project("c".into());
        (s, a, b, c)
    }

    fn order(s: &AppState) -> Vec<ProjectId> {
        s.projects.iter().map(|p| p.id).collect()
    }

    #[test]
    fn moves_up_down_to_the_front_and_to_the_end() {
        let (mut s, a, b, c) = three();
        assert!(s.move_project(c, 1));
        assert_eq!(order(&s), vec![a, c, b]);
        assert!(s.move_project(a, 2));
        assert_eq!(order(&s), vec![c, b, a]);
        assert!(s.move_project(a, 0));
        assert_eq!(order(&s), vec![a, c, b]);
        assert!(s.move_project(a, 2));
        assert_eq!(order(&s), vec![c, b, a]);
    }

    #[test]
    fn the_same_place_changes_nothing() {
        let (mut s, a, b, c) = three();
        let rev = s.display_order_rev;
        s.sidebar_reveal_pending = false;
        assert!(!s.move_project(b, 1));
        assert!(!s.move_project(a, 0));
        assert!(!s.move_project(c, 2));
        assert_eq!(order(&s), vec![a, b, c]);
        assert_eq!(s.display_order_rev, rev);
        assert!(!s.sidebar_reveal_pending);
    }

    #[test]
    fn a_target_past_the_end_moves_to_the_end() {
        let (mut s, a, b, c) = three();
        assert!(s.move_project(a, 99));
        assert_eq!(order(&s), vec![b, c, a]);
    }

    #[test]
    fn an_unknown_project_is_refused() {
        let (mut s, a, b, c) = three();
        let rev = s.display_order_rev;
        s.sidebar_reveal_pending = false;
        assert!(!s.move_project(ProjectId::new(), 0));
        assert!(!s.move_project_by(ProjectId::new(), 1));
        assert!(!s.can_move_project_by(ProjectId::new(), 1));
        assert!(s.delete_project_cascade(ProjectId::new()).is_empty());
        assert_eq!(order(&s), vec![a, b, c]);
        assert_eq!(s.display_order_rev, rev);
        assert!(!s.sidebar_reveal_pending);
    }

    #[test]
    fn a_move_leaves_the_mru_active_project_and_last_seen_alone() {
        let (mut s, a, b, c) = three();
        s.set_active_project(b);
        s.set_active_project(c);
        s.last_active_terminal
            .insert(a, crate::state::ids::TerminalId::new());
        let mru = s.project_mru.clone();
        let active = s.active_project;
        let active_terminal = s.active_terminal;
        let last = s.last_active_terminal.clone();

        assert!(s.move_project(c, 0));

        assert_eq!(s.project_mru, mru);
        assert_eq!(s.active_project, active);
        assert_eq!(s.active_terminal, active_terminal);
        assert_eq!(s.last_active_terminal, last);
    }

    #[test]
    fn a_move_requests_a_reveal_and_bumps_the_revision_once() {
        let (mut s, _a, b, _c) = three();
        let rev = s.display_order_rev;
        s.sidebar_reveal_pending = false;
        assert!(s.move_project(b, 0));
        assert!(s.sidebar_reveal_pending);
        assert_eq!(s.display_order_rev, rev + 1);
        assert!(s.move_project(b, 2));
        assert_eq!(s.display_order_rev, rev + 2);
    }

    #[test]
    fn the_default_project_moves_like_any_other() {
        let (mut s, a, b, c) = three();
        assert!(s.projects[0].is_default);
        assert!(s.move_project_by(a, 1));
        assert_eq!(order(&s), vec![b, a, c]);
    }

    #[test]
    fn move_project_by_is_false_at_both_ends_and_correct_in_the_middle() {
        let (mut s, a, b, c) = three();
        let rev = s.display_order_rev;
        assert!(!s.move_project_by(a, -1));
        assert!(!s.move_project_by(c, 1));
        assert_eq!(order(&s), vec![a, b, c]);
        assert_eq!(s.display_order_rev, rev);

        assert!(s.move_project_by(b, 1));
        assert_eq!(order(&s), vec![a, c, b]);
        assert!(s.move_project_by(b, -1));
        assert_eq!(order(&s), vec![a, b, c]);
        assert!(s.move_project_by(b, -1));
        assert_eq!(order(&s), vec![b, a, c]);
    }

    #[test]
    fn can_move_project_by_agrees_with_move_project_by() {
        let (s, a, b, c) = three();
        assert!(!s.can_move_project_by(a, -1));
        assert!(s.can_move_project_by(a, 1));
        assert!(s.can_move_project_by(b, -1));
        assert!(s.can_move_project_by(b, 1));
        assert!(s.can_move_project_by(c, -1));
        assert!(!s.can_move_project_by(c, 1));

        let (s, only) = AppState::seeded();
        assert!(!s.can_move_project_by(only, -1));
        assert!(!s.can_move_project_by(only, 1));
    }

    /// One project with three terminals, the first active.
    fn three_terminals() -> (AppState, Vec<TerminalId>) {
        let (mut s, pid) = AppState::seeded();
        for name in ["a", "b", "c"] {
            s.projects[0]
                .terminals
                .push(crate::state::project::TerminalSpec::plant(
                    ShellChoice::Wsl {
                        distribution: Some(name.into()),
                    },
                    None,
                ));
        }
        let ids: Vec<_> = s.projects[0].terminals.iter().map(|t| t.id).collect();
        s.set_active_terminal(ids[0]);
        assert_eq!(s.terminal_place(pid, ids[2]), Some((2, 3)));
        (s, ids)
    }

    fn terminals(s: &AppState) -> Vec<TerminalId> {
        s.projects[0].terminals.iter().map(|t| t.id).collect()
    }

    #[test]
    fn move_terminal_changes_the_order_and_nothing_else() {
        let (mut s, t) = three_terminals();
        let (rev, mru) = (s.display_order_rev, s.project_mru.clone());
        assert!(s.move_terminal(t[2], 0));
        assert_eq!(terminals(&s), [t[2], t[0], t[1]]);
        assert!(s.move_terminal(t[2], 99), "past the end goes last");
        assert_eq!(terminals(&s), t);
        assert!(!s.move_terminal(t[1], 1), "its own place");
        assert!(!s.move_terminal(TerminalId::new(), 0));
        assert_eq!(s.active_terminal, Some(t[0]));
        assert_eq!((s.display_order_rev, s.project_mru.clone()), (rev, mru));
        // The index shortcuts follow the order.
        s.move_terminal(t[2], 0);
        s.select_terminal_by_index(1);
        assert_eq!(s.active_terminal, Some(t[2]));
    }

    #[test]
    fn move_terminal_by_is_false_at_both_ends_and_agrees_with_can_move() {
        let (mut s, t) = three_terminals();
        assert!(!s.can_move_terminal_by(t[0], -1) && !s.move_terminal_by(t[0], -1));
        assert!(!s.can_move_terminal_by(t[2], 1) && !s.move_terminal_by(t[2], 1));
        assert!(!s.can_move_terminal_by(TerminalId::new(), 1));
        assert!(s.can_move_terminal_by(t[1], 1) && s.move_terminal_by(t[1], 1));
        assert_eq!(terminals(&s), [t[0], t[2], t[1]]);
    }

    #[test]
    fn only_a_move_of_the_active_terminal_scrolls_to_it() {
        let (mut s, t) = three_terminals();
        s.preview_visible_count = 1;
        s.preview_scroll_offset = 0;
        s.sidebar_reveal_pending = false;
        assert!(s.move_terminal(t[1], 2));
        assert!(!s.sidebar_reveal_pending && s.preview_scroll_offset == 0);
        assert!(s.move_terminal(t[0], 2));
        assert!(s.sidebar_reveal_pending && s.preview_scroll_offset == 2);
    }

    #[test]
    fn a_reordered_project_survives_snapshot_and_restore() {
        let (mut s, t) = three_terminals();
        assert!(s.move_terminal(t[2], 0));
        let round = AppState::from_workspace(&crate::state::persist::snapshot(&s));
        assert_eq!(terminals(&round), [t[2], t[0], t[1]]);
    }
}
