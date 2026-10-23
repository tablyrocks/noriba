//! One-line notice toasts (v0.5.19, #3): "File not found: ..." and the like.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::state::app_state::{AppState, ToastItem};

/// Notice ids only ever grow, so a hit on a card that has gone never closes
/// a newer notice that reuses its slot.
static NEXT_NOTICE_ID: AtomicU64 = AtomicU64::new(1);

impl AppState {
    /// Show a one-line notice. Shares the toast stack (at most 3): at the
    /// cap the oldest notice makes room, and only when no notice is shown
    /// the oldest toast (`push_toast`), so notices never push out a crash
    /// report while one of their own could go. A notice with the same text
    /// that is already shown is kept as it is. It never expires: the user
    /// closes it with its button.
    pub fn push_notice(&mut self, text: String) {
        let shown = self
            .toasts
            .iter()
            .any(|t| matches!(t, ToastItem::Notice { text: s, .. } if *s == text));
        if !shown
            && self.toasts.len() >= 3
            && let Some(i) = self
                .toasts
                .iter()
                .position(|t| matches!(t, ToastItem::Notice { .. }))
        {
            self.toasts.remove(i);
        }
        let id = NEXT_NOTICE_ID.fetch_add(1, Ordering::Relaxed);
        self.push_toast(ToastItem::Notice { id, text });
    }

    /// Close the notice with this id (a no-op when it is already gone).
    pub fn dismiss_notice(&mut self, id: u64) {
        self.toasts
            .retain(|t| !matches!(t, ToastItem::Notice { id: i, .. } if *i == id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice_ids(state: &AppState) -> Vec<(u64, String)> {
        state
            .toasts
            .iter()
            .filter_map(|t| match t {
                ToastItem::Notice { id, text } => Some((*id, text.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn push_notice_dedupes_the_same_text() {
        let mut state = AppState::empty();
        state.push_notice("File not found: a.md".into());
        state.push_notice("File not found: a.md".into());
        assert_eq!(notice_ids(&state).len(), 1);
        state.push_notice("File not found: b.md".into());
        assert_eq!(notice_ids(&state).len(), 2);
    }

    #[test]
    fn notice_ids_increase() {
        let mut state = AppState::empty();
        state.push_notice("one".into());
        state.push_notice("two".into());
        let ids = notice_ids(&state);
        assert!(ids[0].0 < ids[1].0);
    }

    #[test]
    fn notices_share_the_three_toast_cap() {
        let mut state = AppState::empty();
        state.push_toast(ToastItem::StartupCrash {
            report_filename: "r".into(),
            summary: "s".into(),
            reports_dir: std::path::PathBuf::new(),
        });
        for n in ["a", "b", "c"] {
            state.push_notice(n.into());
        }
        assert_eq!(state.toasts.len(), 3);
        // The oldest notice was dropped, never the startup crash.
        assert!(matches!(state.toasts[0], ToastItem::StartupCrash { .. }));
        let texts: Vec<_> = notice_ids(&state).into_iter().map(|(_, t)| t).collect();
        assert_eq!(texts, ["b", "c"]);
    }

    #[test]
    fn a_notice_drops_the_oldest_toast_only_when_no_notice_is_shown() {
        let mut state = AppState::empty();
        for n in ["r1", "r2", "r3"] {
            state.push_toast(ToastItem::StartupCrash {
                report_filename: n.into(),
                summary: "s".into(),
                reports_dir: std::path::PathBuf::new(),
            });
        }
        state.push_notice("a".into());
        assert_eq!(state.toasts.len(), 3);
        assert!(matches!(
            &state.toasts[0],
            ToastItem::StartupCrash { report_filename, .. } if report_filename == "r2"
        ));
        assert_eq!(notice_ids(&state).len(), 1);
        // The same text again changes nothing.
        state.push_notice("a".into());
        assert_eq!(state.toasts.len(), 3);
        assert_eq!(notice_ids(&state).len(), 1);
    }

    #[test]
    fn dismiss_notice_removes_only_that_notice() {
        let mut state = AppState::empty();
        state.push_notice("a".into());
        state.push_notice("b".into());
        let ids = notice_ids(&state);
        state.dismiss_notice(ids[0].0);
        assert_eq!(notice_ids(&state), vec![ids[1].clone()]);
    }

    #[test]
    fn a_notice_survives_forgetting_a_terminal() {
        let mut state = AppState::empty();
        state.push_notice("a".into());
        state.forget_terminal_notifications(crate::state::ids::TerminalId::new());
        assert_eq!(notice_ids(&state).len(), 1);
    }
}
