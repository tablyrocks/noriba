//! One-line notices (v0.5.19, #3): "File not found: ..." and the like.
//! #213: shown as a temporary header status label, not as a toast card.

use std::time::{Duration, Instant};

use crate::state::app_state::{ActiveNotice, AppState, ToastItem};

/// How long a notice stays in the header.
pub const NOTICE_DURATION: Duration = Duration::from_secs(4);

impl AppState {
    /// Show a one-line notice in the active terminal's header for
    /// `NOTICE_DURATION`. A newer notice replaces the shown one.
    pub fn push_notice(&mut self, text: String) {
        self.active_notice = Some(ActiveNotice {
            text,
            expires_at: Instant::now() + NOTICE_DURATION,
        });
    }

    /// The notice text still valid at `now` (expired ones are not shown).
    pub fn notice_text_at(&self, now: Instant) -> Option<&str> {
        self.active_notice
            .as_ref()
            .filter(|n| now < n.expires_at)
            .map(|n| n.text.as_str())
    }

    /// Close the notice toast with this id (a no-op when it is already gone).
    pub fn dismiss_notice(&mut self, id: u64) {
        self.toasts
            .retain(|t| !matches!(t, ToastItem::Notice { id: i, .. } if *i == id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_notice_sets_active_notice_not_a_toast() {
        let mut state = AppState::empty();
        state.push_notice("File not found: a.md".into());
        assert!(state.toasts.is_empty());
        let n = state.active_notice.as_ref().expect("an active notice");
        assert_eq!(n.text, "File not found: a.md");
        assert!(n.expires_at > Instant::now());
    }

    #[test]
    fn a_newer_notice_replaces_the_older() {
        let mut state = AppState::empty();
        state.push_notice("one".into());
        state.push_notice("two".into());
        assert_eq!(state.notice_text_at(Instant::now()), Some("two"));
    }

    #[test]
    fn the_notice_is_hidden_once_expired() {
        let mut state = AppState::empty();
        state.push_notice("a".into());
        let at = state.active_notice.as_ref().unwrap().expires_at;
        assert_eq!(
            state.notice_text_at(at - Duration::from_millis(1)),
            Some("a")
        );
        assert_eq!(state.notice_text_at(at), None);
    }

    #[test]
    fn a_notice_survives_forgetting_a_terminal() {
        let mut state = AppState::empty();
        state.push_notice("a".into());
        state.forget_terminal_notifications(crate::state::ids::TerminalId::new());
        assert!(state.notice_text_at(Instant::now()).is_some());
    }
}
