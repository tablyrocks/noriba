//! Sidebar lists in terminal mirroring (#474): the publisher's record of each sharing terminal's list, and what a
//! subscriber's writer does with a terminal whose list it owes.

use std::collections::HashMap;

use noriba_messaging::mirror::{TerminalUuid, WireList};

/// What the writer does with one dirty terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListTurn {
    /// Not wanted: forget the mark (a later `Wants` marks it again).
    Forget,
    /// Not sharing yet, or not in the list this subscriber was last sent: keep the mark, send nothing now.
    Later,
    Send,
}

pub(crate) fn list_turn(wanted: bool, sharing: bool, listed: bool) -> ListTurn {
    match (wanted, sharing && listed) {
        (false, _) => ListTurn::Forget,
        (true, false) => ListTurn::Later,
        (true, true) => ListTurn::Send,
    }
}

/// The publisher's only copy of each sharing terminal's list: what is sent is always read from here.
#[derive(Default)]
pub(crate) struct ListRecords {
    by_terminal: HashMap<TerminalUuid, (u64, WireList)>,
}

impl ListRecords {
    pub(crate) fn rev(&self, id: &TerminalUuid) -> Option<u64> {
        self.by_terminal.get(id).map(|(rev, _)| *rev)
    }

    pub(crate) fn get(&self, id: &TerminalUuid) -> Option<WireList> {
        self.by_terminal.get(id).map(|(_, list)| list.clone())
    }

    /// `None` removes the record. Returns whether anything changed.
    pub(crate) fn put(&mut self, id: TerminalUuid, list: Option<(u64, WireList)>) -> bool {
        match list {
            Some((rev, _)) if self.rev(&id) == Some(rev) => false,
            Some(record) => {
                self.by_terminal.insert(id, record);
                true
            }
            None => self.by_terminal.remove(&id).is_some(),
        }
    }

    pub(crate) fn clear(&mut self) {
        self.by_terminal.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(label: &str) -> WireList {
        WireList {
            title: None,
            labels: vec![label.into()],
        }
    }

    #[test]
    fn put_reports_a_change_only_when_the_rev_or_the_presence_changed() {
        let mut records = ListRecords::default();
        let id = [1; 16];
        assert!(!records.put(id, None), "nothing to remove");
        assert!(records.put(id, Some((3, list("a")))));
        assert!(!records.put(id, Some((3, list("a")))), "same rev");
        assert!(records.put(id, Some((5, list("b")))), "new rev");
        assert_eq!(records.rev(&id), Some(5));
        assert_eq!(records.get(&id), Some(list("b")));
        assert!(records.put(id, None), "removed");
        assert_eq!((records.rev(&id), records.get(&id)), (None, None));
        assert!(!records.put(id, None));
    }

    #[test]
    fn list_turn_decides_for_all_eight_inputs() {
        use ListTurn::{Forget, Later, Send};
        for (wanted, sharing, listed, expected) in [
            (false, false, false, Forget),
            (false, false, true, Forget),
            (false, true, false, Forget),
            (false, true, true, Forget),
            (true, false, false, Later),
            (true, false, true, Later),
            (true, true, false, Later),
            (true, true, true, Send),
        ] {
            assert_eq!(
                list_turn(wanted, sharing, listed),
                expected,
                "wanted {wanted}, sharing {sharing}, listed {listed}"
            );
        }
    }

    #[test]
    fn records_are_per_terminal_and_clear_drops_them_all() {
        let mut records = ListRecords::default();
        records.put([1; 16], Some((1, list("a"))));
        records.put([2; 16], Some((2, list("b"))));
        assert_eq!(records.get(&[2; 16]), Some(list("b")));
        records.clear();
        assert_eq!((records.rev(&[1; 16]), records.rev(&[2; 16])), (None, None));
    }
}
