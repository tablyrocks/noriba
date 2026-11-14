//! #169: the flood gate for the downloads of one document (spec §4
//! [downloads]). A page may start downloads by itself (a timer, a hidden
//! frame, a scripted click on a `download` link), so without a limit it
//! could fill the download folder unasked.
//!
//! The rule, per document: the first download is allowed. Each later one
//! needs the page to be shown and a press of the user in it (a mouse button
//! or a key) within [`PRESS_WINDOW`]; a press pays for one download only.
//! Everything else is cancelled (the host reports `Blocked{Download}`). A
//! page that is not shown therefore never gets more than its first.
//!
//! Pure: the host passes the time, so the rule is tested without a web view
//! and is the same on every OS.

use std::time::{Duration, Instant};

/// How long after a press of the user a further download of the same
/// document still counts as asked for.
pub const PRESS_WINDOW: Duration = Duration::from_secs(5);

/// The downloads a document has started and the user's last unused press.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DownloadFlood {
    /// The current document already started a download.
    started: bool,
    /// The last press of the user that no download has used yet.
    press: Option<Instant>,
}

impl DownloadFlood {
    /// The user pressed a mouse button or a key in the page at `now`.
    pub fn user_pressed(&mut self, now: Instant) {
        self.press = Some(now);
    }

    /// A new document committed: it gets a first download of its own. A
    /// press made in the old document is not carried over.
    pub fn document_committed(&mut self) {
        *self = Self::default();
    }

    /// Whether a download that starts at `now` may run; `shown`: the page
    /// is the one in front. Counts the download either way.
    pub fn allow(&mut self, shown: bool, now: Instant) -> bool {
        if !std::mem::replace(&mut self.started, true) {
            return true;
        }
        // Used up even when it does not help: a press never pays twice.
        let pressed = self
            .press
            .take()
            .is_some_and(|at| now.saturating_duration_since(at) <= PRESS_WINDOW);
        shown && pressed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn the_first_download_of_a_document_is_allowed_and_later_ones_need_a_press() {
        let t = Instant::now();
        let mut gate = DownloadFlood::default();
        assert!(gate.allow(true, t), "the first is allowed");
        // A timer loop: nothing more without the user.
        for i in 1..20 {
            assert!(!gate.allow(true, at(t, i * 100)), "download {i}");
        }
        gate.user_pressed(at(t, 3000));
        assert!(gate.allow(true, at(t, 3100)), "the user asked for it");
        assert!(!gate.allow(true, at(t, 3200)), "one press, one download");
    }

    #[test]
    fn a_press_is_good_for_the_window_only() {
        let t = Instant::now();
        let mut gate = DownloadFlood::default();
        assert!(gate.allow(true, t));
        gate.user_pressed(t);
        assert!(gate.allow(true, t + PRESS_WINDOW), "the last moment");
        gate.user_pressed(t);
        assert!(!gate.allow(true, t + PRESS_WINDOW + Duration::from_millis(1)));
        // A press that came too late for one download does not wait for the
        // next one either.
        assert!(!gate.allow(true, t + PRESS_WINDOW + Duration::from_millis(2)));
        // A clock that went backwards is no reason to refuse.
        gate.user_pressed(at(t, 100));
        assert!(gate.allow(true, t));
    }

    #[test]
    fn a_page_that_is_not_shown_gets_its_first_download_only() {
        let t = Instant::now();
        let mut gate = DownloadFlood::default();
        assert!(gate.allow(false, t), "the first, even hidden");
        gate.user_pressed(at(t, 10));
        assert!(!gate.allow(false, at(t, 20)), "hidden: never a second");
        // The press was spent on the refused one.
        assert!(!gate.allow(true, at(t, 30)));
    }

    #[test]
    fn a_new_document_starts_over_without_the_old_press() {
        let t = Instant::now();
        let mut gate = DownloadFlood::default();
        assert!(gate.allow(true, t));
        assert!(!gate.allow(true, at(t, 1)));
        gate.user_pressed(at(t, 2));
        gate.document_committed();
        assert!(gate.allow(true, at(t, 3)), "the new document's first");
        assert!(
            !gate.allow(true, at(t, 4)),
            "the old document's press is gone"
        );
    }

    #[test]
    fn the_first_download_leaves_the_press_for_the_second() {
        // One click that starts two files: both run, a third does not.
        let t = Instant::now();
        let mut gate = DownloadFlood::default();
        gate.user_pressed(t);
        assert!(gate.allow(true, at(t, 10)));
        assert!(gate.allow(true, at(t, 20)));
        assert!(!gate.allow(true, at(t, 30)));
    }
}
