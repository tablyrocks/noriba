//! #169: the flood gate for the downloads of one page (spec §4
//! [downloads]). A page may start downloads by itself (a timer, a hidden
//! frame, a scripted click on a `download` link), so without a limit it
//! could fill the download folder unasked.
//!
//! The rule, per page: one download is allowed. Each later one needs the
//! page to be shown and a press of the user in it (a mouse button or a
//! key) within [`PRESS_WINDOW`]; a press pays for one download only.
//! Everything else is cancelled (the host reports `Blocked{Download}`).
//!
//! The page starts over (one download allowed again) only when somebody
//! asked for what it shows now: noriba itself loaded it (an opened URL, the
//! header's Back / Forward / Reload), or a new document committed for a
//! press of the user in the shown page. A document the page's own script
//! navigated to does not start over, so reloading itself in a loop gets a
//! page nothing, and a page that is not shown never starts over by itself.
//!
//! Pure: the host passes the time, so the rule is tested without a web view
//! and is the same on every OS.

use std::time::{Duration, Instant};

/// How long after a press of the user a further download, or a new
/// document, still counts as asked for.
pub const PRESS_WINDOW: Duration = Duration::from_secs(5);

/// The downloads a page has started and the user's last unused press.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DownloadFlood {
    /// The page already started its one download.
    started: bool,
    /// The last press of the user that nothing has used yet.
    press: Option<Instant>,
    /// noriba started a load whose document has not committed yet.
    host_pending: bool,
}

impl DownloadFlood {
    /// The user pressed a mouse button or a key in the page at `now`.
    pub fn user_pressed(&mut self, now: Instant) {
        self.press = Some(now);
    }

    /// noriba itself started a load in the page (an opened URL, Back,
    /// Forward, Reload): what comes of it was asked for. The page starts
    /// over at once, because a load that turns out to be a download never
    /// commits a document.
    pub fn host_navigated(&mut self) {
        self.started = false;
        self.host_pending = true;
    }

    /// A new document committed at `now`; `shown`: the page is the one in
    /// front. The page starts over when noriba loaded the document, or
    /// when the user pressed in the shown page just before (the press is
    /// used up). Any other commit is the page's own doing.
    pub fn document_committed(&mut self, shown: bool, now: Instant) {
        let by_host = std::mem::take(&mut self.host_pending);
        // Looked at only when it decides: a press is not spent on a load
        // noriba started.
        if by_host || (self.take_press(now) && shown) {
            self.started = false;
        }
    }

    /// Whether a download that starts at `now` may run; `shown`: the page
    /// is the one in front. Counts the download either way.
    pub fn allow(&mut self, shown: bool, now: Instant) -> bool {
        // A load of noriba's that became this download commits nothing.
        self.host_pending = false;
        if !std::mem::replace(&mut self.started, true) {
            return true;
        }
        // Used up even when it does not help: a press never pays twice.
        self.take_press(now) && shown
    }

    /// Use up the last press; `true` when it was made within the window.
    fn take_press(&mut self, now: Instant) -> bool {
        self.press
            .take()
            .is_some_and(|at| now.saturating_duration_since(at) <= PRESS_WINDOW)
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
        // A hidden page does not start over with a document of its own,
        // even for a press.
        gate.user_pressed(at(t, 40));
        gate.document_committed(false, at(t, 50));
        assert!(!gate.allow(true, at(t, 60)));
    }

    #[test]
    fn a_new_document_starts_over_without_the_old_press() {
        // A document the user pressed for: the page starts over, and the
        // press is used up by that.
        let t = Instant::now();
        let mut gate = DownloadFlood::default();
        assert!(gate.allow(true, t));
        assert!(!gate.allow(true, at(t, 1)));
        gate.user_pressed(at(t, 2));
        gate.document_committed(true, at(t, 3));
        assert!(gate.allow(true, at(t, 4)), "the new document's first");
        assert!(
            !gate.allow(true, at(t, 5)),
            "the press that brought the document is gone"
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

    #[test]
    fn a_document_the_page_loaded_by_itself_does_not_start_over() {
        // `location.reload()` in a loop: every document wants its "first".
        let t = Instant::now();
        let mut gate = DownloadFlood::default();
        assert!(gate.allow(true, t));
        for i in 1..20 {
            gate.document_committed(true, at(t, i * 100));
            assert!(!gate.allow(true, at(t, i * 100 + 1)), "document {i}");
        }
        // A press too old to count does not start it over either.
        gate.user_pressed(t);
        gate.document_committed(true, t + PRESS_WINDOW + Duration::from_millis(1));
        assert!(!gate.allow(true, t + PRESS_WINDOW + Duration::from_millis(2)));
    }

    #[test]
    fn a_load_noriba_started_counts_as_asked_for() {
        let t = Instant::now();
        let mut gate = DownloadFlood::default();
        // Two URLs opened one after the other that are both downloads:
        // neither commits a document, both run.
        gate.host_navigated();
        assert!(gate.allow(true, t));
        gate.host_navigated();
        assert!(gate.allow(true, at(t, 1)));
        assert!(!gate.allow(true, at(t, 2)), "the page's own: refused");
        // A load that became a download leaves nothing for a commit the
        // page makes later by itself.
        gate.document_committed(true, at(t, 3));
        assert!(!gate.allow(true, at(t, 4)));
        // The header's Reload: the document starts over, shown or not, and
        // a press made before is still there for a second download.
        gate.user_pressed(at(t, 5));
        gate.host_navigated();
        gate.document_committed(false, at(t, 6));
        assert!(gate.allow(true, at(t, 7)));
        assert!(gate.allow(true, at(t, 8)), "the press was not spent");
        // Only that one commit was noriba's.
        gate.document_committed(true, at(t, 9));
        assert!(!gate.allow(true, at(t, 10)));
    }
}
