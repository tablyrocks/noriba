//! #298: each terminal's sidebar list, as `noriba-cli list set` filled it.
//! Runtime only: never saved. #474: a sharing terminal's title and row labels
//! are sent to a peer that watches it; a row's target (`open`) and inserted
//! text (`insert`) are never sent. A list received that way is held here too,
//! marked `remote`.

use std::collections::HashMap;

use noriba_viewer::list::ListRow;

use crate::state::ids::TerminalId;

/// One terminal's list.
#[derive(Debug, Clone, PartialEq)]
pub struct TerminalList {
    pub title: Option<String>,
    pub rows: Vec<ListRow>,
    /// The pane's row scroll; the build clamps it every frame.
    pub scroll_y: f32,
    /// Changes with every `set`: a click names the list it was aimed at.
    pub rev: u64,
    /// #318: the list only shows (no insert, scroll kept across display-only
    /// replacements).
    pub display_only: bool,
    /// #474: mirrored from another PC: view-only, and only the mirror replaces or removes it.
    pub remote: bool,
}

#[derive(Debug, Default)]
pub struct ListHub {
    per_terminal: HashMap<TerminalId, TerminalList>,
    /// The last revision handed out, across all terminals and clears.
    last_rev: u64,
}

impl ListHub {
    /// Replace `tid`'s list as a whole; the scroll starts at the top. A
    /// normal list: `replace(.., false)`, kept so the existing callers do
    /// not change.
    pub fn set(&mut self, tid: TerminalId, title: Option<String>, rows: Vec<ListRow>) -> u64 {
        self.replace(tid, title, rows, false)
    }

    /// Replace `tid`'s list as a whole. The scroll starts at the top,
    /// except when both the list shown and the new one are display-only:
    /// then it is kept (the build clamps it to the new height).
    pub fn replace(
        &mut self,
        tid: TerminalId,
        title: Option<String>,
        rows: Vec<ListRow>,
        display_only: bool,
    ) -> u64 {
        self.last_rev += 1;
        let rev = self.last_rev;
        let keep = display_only && self.per_terminal.get(&tid).is_some_and(|l| l.display_only);
        let scroll_y = if keep {
            self.per_terminal[&tid].scroll_y
        } else {
            0.0
        };
        self.per_terminal.insert(
            tid,
            TerminalList {
                title,
                rows,
                scroll_y,
                rev,
                display_only,
                remote: false,
            },
        );
        rev
    }

    /// A remote terminal's list: display-only rows with no target and no inserted text. The scroll is kept when a remote list was already shown.
    pub fn replace_remote(
        &mut self,
        tid: TerminalId,
        title: Option<String>,
        labels: Vec<String>,
    ) -> u64 {
        let rows = labels
            .into_iter()
            .map(|label| ListRow {
                label,
                insert: String::new(),
                open: None,
            })
            .collect();
        let rev = self.replace(tid, title, rows, true);
        if let Some(list) = self.per_terminal.get_mut(&tid) {
            list.remote = true;
        }
        rev
    }

    /// `true` when a list was there.
    pub fn clear(&mut self, tid: TerminalId) -> bool {
        self.per_terminal.remove(&tid).is_some()
    }

    /// The terminal is going away.
    pub fn forget(&mut self, tid: TerminalId) {
        self.per_terminal.remove(&tid);
    }

    pub fn get(&self, tid: TerminalId) -> Option<&TerminalList> {
        self.per_terminal.get(&tid)
    }

    pub fn set_scroll_y(&mut self, tid: TerminalId, y: f32) {
        if let Some(list) = self.per_terminal.get_mut(&tid) {
            list.scroll_y = y;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noriba_viewer::list::ListOpen;

    fn row(label: &str) -> ListRow {
        ListRow {
            label: label.into(),
            insert: label.into(),
            open: Some(ListOpen::Url {
                url: "https://example.com/".into(),
            }),
        }
    }

    #[test]
    fn set_replaces_the_whole_list_resets_the_scroll_and_bumps_the_rev() {
        let mut hub = ListHub::default();
        let t = TerminalId::new();
        let first = hub.set(t, Some("A".into()), vec![row("a"), row("b")]);
        hub.set_scroll_y(t, 40.0);
        let second = hub.set(t, None, vec![row("c")]);
        assert!(second > first);
        let list = hub.get(t).unwrap();
        assert_eq!(list.rows, vec![row("c")]);
        assert_eq!(list.title, None);
        assert_eq!(list.scroll_y, 0.0);
        assert_eq!(list.rev, second);
        assert!(!list.display_only);
    }

    #[test]
    fn display_only_to_display_only_keeps_the_scroll() {
        let mut hub = ListHub::default();
        let t = TerminalId::new();
        let first = hub.replace(t, None, vec![row("a"), row("b")], true);
        hub.set_scroll_y(t, 40.0);
        let second = hub.replace(t, None, vec![row("c")], true);
        let list = hub.get(t).unwrap();
        assert_eq!(list.scroll_y, 40.0);
        assert!(list.display_only);
        assert!(second > first);
        assert_eq!(list.rev, second);
    }

    #[test]
    fn any_other_replacement_resets_the_scroll() {
        let t = TerminalId::new();
        // normal -> display-only
        let mut hub = ListHub::default();
        hub.replace(t, None, vec![row("a")], false);
        hub.set_scroll_y(t, 40.0);
        hub.replace(t, None, vec![row("a")], true);
        assert_eq!(hub.get(t).unwrap().scroll_y, 0.0);
        // display-only -> normal
        let mut hub = ListHub::default();
        hub.replace(t, None, vec![row("a")], true);
        hub.set_scroll_y(t, 40.0);
        hub.replace(t, None, vec![row("a")], false);
        assert_eq!(hub.get(t).unwrap().scroll_y, 0.0);
        // display-only, clear, display-only
        let mut hub = ListHub::default();
        hub.replace(t, None, vec![row("a")], true);
        hub.set_scroll_y(t, 40.0);
        assert!(hub.clear(t));
        hub.replace(t, None, vec![row("a")], true);
        assert_eq!(hub.get(t).unwrap().scroll_y, 0.0);
    }

    #[test]
    fn a_rev_is_never_reused_after_a_clear() {
        let mut hub = ListHub::default();
        let t = TerminalId::new();
        let first = hub.set(t, None, vec![row("a")]);
        assert!(hub.clear(t));
        assert!(!hub.clear(t));
        assert!(hub.get(t).is_none());
        assert!(hub.set(t, None, vec![row("a")]) > first);
    }

    #[test]
    fn lists_are_per_terminal_and_forget_drops_one() {
        let mut hub = ListHub::default();
        let (a, b) = (TerminalId::new(), TerminalId::new());
        hub.set(a, None, vec![row("a")]);
        hub.set(b, None, vec![row("b")]);
        hub.forget(a);
        assert!(hub.get(a).is_none());
        assert_eq!(hub.get(b).unwrap().rows, vec![row("b")]);
        hub.set_scroll_y(a, 10.0); // a missing terminal: nothing happens
    }

    #[test]
    fn replace_remote_marks_the_list_and_keeps_the_scroll_across_updates() {
        let mut hub = ListHub::default();
        let t = TerminalId::new();
        let first = hub.replace_remote(t, Some("A".into()), vec!["a".into(), "b".into()]);
        hub.set_scroll_y(t, 40.0);
        let second = hub.replace_remote(t, None, vec!["c".into()]);
        assert!(second > first);
        let list = hub.get(t).unwrap();
        assert!(list.remote && list.display_only);
        assert_eq!(list.scroll_y, 40.0);
        assert_eq!(list.rev, second);
        assert_eq!(list.title, None);
        assert_eq!(
            list.rows,
            vec![ListRow {
                label: "c".into(),
                insert: String::new(),
                open: None,
            }]
        );
    }

    #[test]
    fn a_remote_list_after_a_clear_starts_at_the_top() {
        let mut hub = ListHub::default();
        let t = TerminalId::new();
        hub.replace_remote(t, None, vec!["a".into()]);
        hub.set_scroll_y(t, 40.0);
        assert!(hub.clear(t));
        hub.replace_remote(t, None, vec!["a".into()]);
        assert_eq!(hub.get(t).unwrap().scroll_y, 0.0);
    }

    #[test]
    fn set_and_replace_are_not_remote() {
        let mut hub = ListHub::default();
        let t = TerminalId::new();
        hub.set(t, None, vec![row("a")]);
        assert!(!hub.get(t).unwrap().remote);
        hub.replace_remote(t, None, vec!["a".into()]);
        hub.replace(t, None, vec![row("a")], true);
        assert!(!hub.get(t).unwrap().remote);
    }
}
