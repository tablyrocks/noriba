//! Sidebar lists in terminal mirroring (#474): the publisher's record of each sharing terminal's list, what a
//! subscriber's writer does with a terminal whose list it owes, and the checks a watcher puts a received list through.

use std::collections::HashMap;

use noriba_messaging::mirror::{MAX_KEPT_LABELS, TerminalUuid, WireList};
use noriba_viewer::list::{MAX_LABEL_CHARS, MAX_ROWS, MAX_TITLE_CHARS, check_text};

// The decoder cuts a longer list; what it keeps must still be too long for `checked_list`.
const _: () = assert!(MAX_KEPT_LABELS > MAX_ROWS);

/// What the writer does with one dirty terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListTurn {
    /// Not wanted: forget the mark (a later `Wants` marks it again).
    Forget,
    /// Not sharing yet, or not named as sharing by the terminal list this subscriber was last sent: keep the mark,
    /// send nothing now.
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

/// A peer's list that passed this side's own checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteList {
    pub title: Option<String>,
    pub labels: Vec<String>,
}

/// `None` when the list is empty or any part fails `check_text` or the row cap: a peer's list is taken whole or not at
/// all. The row count is checked before any label is looked at.
pub(crate) fn checked_list(list: WireList) -> Option<RemoteList> {
    let WireList { title, labels } = list;
    if !(1..=MAX_ROWS).contains(&labels.len()) {
        return None;
    }
    for label in &labels {
        check_text(label, MAX_LABEL_CHARS).ok()?;
    }
    if let Some(title) = &title {
        check_text(title, MAX_TITLE_CHARS).ok()?;
    }
    Some(RemoteList { title, labels })
}

#[cfg(test)]
mod tests {
    use super::*;
    use noriba_messaging::mirror::MirrorFrame;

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

    fn wire(title: Option<&str>, labels: &[&str]) -> WireList {
        WireList {
            title: title.map(Into::into),
            labels: labels.iter().map(|l| (*l).into()).collect(),
        }
    }

    #[test]
    fn checked_list_passes_a_list_with_and_without_a_title() {
        for title in [Some("題"), None] {
            assert_eq!(
                checked_list(wire(title, &["a", "日本語"])),
                Some(RemoteList {
                    title: title.map(Into::into),
                    labels: vec!["a".into(), "日本語".into()],
                })
            );
        }
    }

    #[test]
    fn checked_list_takes_each_limit_and_refuses_one_past_it() {
        let rows = |n: usize| wire(None, &vec!["x"; n]);
        assert!(checked_list(rows(MAX_ROWS)).is_some());
        assert_eq!(checked_list(rows(MAX_ROWS + 1)), None);
        assert_eq!(checked_list(rows(0)), None);
        let label = |n: usize| wire(None, &["ok", &"x".repeat(n)]);
        assert!(checked_list(label(MAX_LABEL_CHARS)).is_some());
        assert_eq!(checked_list(label(MAX_LABEL_CHARS + 1)), None);
        let title = |n: usize| wire(Some(&"t".repeat(n)), &["ok"]);
        assert!(checked_list(title(MAX_TITLE_CHARS)).is_some());
        assert_eq!(checked_list(title(MAX_TITLE_CHARS + 1)), None);
    }

    #[test]
    fn a_frame_with_5000_labels_is_cut_by_the_decoder_and_still_refused() {
        let frame = MirrorFrame::List {
            terminal: [5; 16],
            list: Some(wire(None, &vec!["x"; 5000])),
        };
        let Ok(MirrorFrame::List {
            list: Some(decoded),
            ..
        }) = MirrorFrame::decode(&frame.encode())
        else {
            panic!("the frame decodes as a list");
        };
        assert_eq!(decoded.labels.len(), 1024);
        assert_eq!(checked_list(decoded), None);
    }

    #[test]
    fn checked_list_drops_the_whole_list_for_one_blank_or_hidden_text() {
        for bad in [
            "",
            "   ",
            "a\x1bb",
            "a\nb",
            "a\rb",
            "a\tb",
            "a\x7fb",
            "a\u{9b}b",
            "a\u{202e}b",
            "a\u{200b}b",
        ] {
            assert_eq!(
                checked_list(wire(None, &["ok", bad])),
                None,
                "label {bad:?}"
            );
            assert_eq!(
                checked_list(wire(Some(bad), &["ok"])),
                None,
                "title {bad:?}"
            );
        }
    }
}
