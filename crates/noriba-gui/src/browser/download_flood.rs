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
//! asked for the document it shows now: noriba itself loaded it (an opened
//! URL, the header's Back / Forward / Reload), or a new document committed
//! for a press of the user in the shown page. A document the page's own
//! script navigated to does not start over, so reloading itself in a loop
//! gets a page nothing, and a page that is not shown never starts over by
//! itself.
//!
//! A load noriba starts may turn out to be a download (an opened URL of a
//! file): that one download is asked for too. It is a credit of its own,
//! spent only on the download that load itself became: the document still
//! shown while the load is on its way gets nothing from it.
//!
//! Pure: the host passes the time and says which load is whose, so the
//! rule is tested without a web view and is the same on every OS.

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
    /// noriba started a load that has not ended yet: the download it may
    /// become is asked for.
    host_credit: bool,
}

impl DownloadFlood {
    /// The user pressed a mouse button or a key in the page at `now`.
    pub fn user_pressed(&mut self, now: Instant) {
        self.press = Some(now);
    }

    /// noriba itself started a load in the page (an opened URL, Back,
    /// Forward, Reload) that the user asked for. Nothing changes for the
    /// document still shown; see [`Self::allow`] and
    /// [`Self::document_committed`] for what the load gets when it ends.
    pub fn host_navigated(&mut self) {
        self.host_credit = true;
    }

    /// The load noriba started ended without a document or a download of
    /// its own (it failed, was stopped, or only moved inside the document
    /// shown): what it was owed is gone.
    pub fn host_load_ended(&mut self) {
        self.host_credit = false;
    }

    /// A new document committed at `now`; `shown`: the page is the one in
    /// front; `by_host`: it is the document of the load noriba started.
    /// The page starts over for that one, or when the user pressed in the
    /// shown page just before (the press is used up). Any other commit is
    /// the page's own doing.
    pub fn document_committed(&mut self, shown: bool, now: Instant, by_host: bool) {
        // The credit of a load is used by its own document only. A press
        // is looked at only when it decides: it is not spent on a load
        // noriba started.
        if by_host {
            if std::mem::take(&mut self.host_credit) {
                self.started = false;
            }
        } else if self.take_press(now) && shown {
            self.started = false;
        }
    }

    /// Whether a download that starts at `now` may run; `shown`: the page
    /// is the one in front; `of_host_load`: the load noriba started became
    /// this download. Counts the download either way.
    pub fn allow(&mut self, shown: bool, now: Instant, of_host_load: bool) -> bool {
        // The file the user opened: asked for, whatever the page did.
        if of_host_load && std::mem::take(&mut self.host_credit) {
            return true;
        }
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
        assert!(gate.allow(true, t, false), "the first is allowed");
        // A timer loop: nothing more without the user.
        for i in 1..20 {
            assert!(!gate.allow(true, at(t, i * 100), false), "download {i}");
        }
        gate.user_pressed(at(t, 3000));
        assert!(
            gate.allow(true, at(t, 3100), false),
            "the user asked for it"
        );
        assert!(
            !gate.allow(true, at(t, 3200), false),
            "one press, one download"
        );
    }

    #[test]
    fn a_press_is_good_for_the_window_only() {
        let t = Instant::now();
        let mut gate = DownloadFlood::default();
        assert!(gate.allow(true, t, false));
        gate.user_pressed(t);
        assert!(gate.allow(true, t + PRESS_WINDOW, false), "the last moment");
        gate.user_pressed(t);
        assert!(!gate.allow(true, t + PRESS_WINDOW + Duration::from_millis(1), false));
        // A press that came too late for one download does not wait for the
        // next one either.
        assert!(!gate.allow(true, t + PRESS_WINDOW + Duration::from_millis(2), false));
        // A clock that went backwards is no reason to refuse.
        gate.user_pressed(at(t, 100));
        assert!(gate.allow(true, t, false));
    }

    #[test]
    fn a_page_that_is_not_shown_gets_its_first_download_only() {
        let t = Instant::now();
        let mut gate = DownloadFlood::default();
        assert!(gate.allow(false, t, false), "the first, even hidden");
        gate.user_pressed(at(t, 10));
        assert!(
            !gate.allow(false, at(t, 20), false),
            "hidden: never a second"
        );
        // The press was spent on the refused one.
        assert!(!gate.allow(true, at(t, 30), false));
        // A hidden page does not start over with a document of its own,
        // even for a press.
        gate.user_pressed(at(t, 40));
        gate.document_committed(false, at(t, 50), false);
        assert!(!gate.allow(true, at(t, 60), false));
    }

    #[test]
    fn a_new_document_starts_over_without_the_old_press() {
        // A document the user pressed for: the page starts over, and the
        // press is used up by that.
        let t = Instant::now();
        let mut gate = DownloadFlood::default();
        assert!(gate.allow(true, t, false));
        assert!(!gate.allow(true, at(t, 1), false));
        gate.user_pressed(at(t, 2));
        gate.document_committed(true, at(t, 3), false);
        assert!(
            gate.allow(true, at(t, 4), false),
            "the new document's first"
        );
        assert!(
            !gate.allow(true, at(t, 5), false),
            "the press that brought the document is gone"
        );
    }

    #[test]
    fn the_first_download_leaves_the_press_for_the_second() {
        // One click that starts two files: both run, a third does not.
        let t = Instant::now();
        let mut gate = DownloadFlood::default();
        gate.user_pressed(t);
        assert!(gate.allow(true, at(t, 10), false));
        assert!(gate.allow(true, at(t, 20), false));
        assert!(!gate.allow(true, at(t, 30), false));
    }

    #[test]
    fn a_document_the_page_loaded_by_itself_does_not_start_over() {
        // `location.reload()` in a loop: every document wants its "first".
        let t = Instant::now();
        let mut gate = DownloadFlood::default();
        assert!(gate.allow(true, t, false));
        for i in 1..20 {
            gate.document_committed(true, at(t, i * 100), false);
            assert!(!gate.allow(true, at(t, i * 100 + 1), false), "document {i}");
        }
        // A press too old to count does not start it over either.
        gate.user_pressed(t);
        gate.document_committed(true, t + PRESS_WINDOW + Duration::from_millis(1), false);
        assert!(!gate.allow(true, t + PRESS_WINDOW + Duration::from_millis(2), false));
    }

    #[test]
    fn a_load_noriba_started_counts_as_asked_for() {
        let t = Instant::now();
        let mut gate = DownloadFlood::default();
        // Two URLs opened one after the other that are both downloads:
        // neither commits a document, both run.
        gate.host_navigated();
        assert!(gate.allow(true, t, true));
        gate.host_navigated();
        assert!(gate.allow(true, at(t, 1), true));
        // The page's own first is still its own; then it is refused.
        assert!(gate.allow(true, at(t, 2), false));
        assert!(
            !gate.allow(true, at(t, 3), false),
            "the page's own: refused"
        );
        // A load that became a download leaves nothing for a commit, and a
        // commit the page makes by itself gets nothing either.
        gate.document_committed(true, at(t, 4), true);
        gate.document_committed(true, at(t, 5), false);
        assert!(!gate.allow(true, at(t, 6), false));
        // The header's Reload: the document starts over, shown or not, and
        // a press made before is still there for a second download.
        gate.user_pressed(at(t, 7));
        gate.host_navigated();
        gate.document_committed(false, at(t, 8), true);
        assert!(gate.allow(true, at(t, 9), false));
        assert!(
            gate.allow(true, at(t, 10), false),
            "the press was not spent"
        );
        // Only that one commit was noriba's.
        gate.document_committed(true, at(t, 11), false);
        assert!(!gate.allow(true, at(t, 12), false));
    }

    #[test]
    fn the_document_still_shown_gets_nothing_from_a_load_noriba_started() {
        // Page A used its one download and keeps trying on a timer. The
        // user opens a file: A's next try is refused, the file is saved.
        let t = Instant::now();
        let mut gate = DownloadFlood::default();
        assert!(gate.allow(true, t, false));
        gate.host_navigated();
        for i in 1..5 {
            assert!(!gate.allow(true, at(t, i), false), "A's try {i}");
        }
        assert!(gate.allow(true, at(t, 10), true), "the opened file");
        assert!(!gate.allow(true, at(t, 11), true), "the credit is spent");
        // The same when the opened URL is a page: A gets nothing while it
        // loads, the new document starts over when it commits.
        gate.host_navigated();
        assert!(!gate.allow(true, at(t, 20), false));
        gate.document_committed(true, at(t, 21), true);
        assert!(gate.allow(true, at(t, 22), false), "the new document's own");
    }

    #[test]
    fn a_load_of_noriba_that_ended_without_a_document_leaves_no_credit() {
        let t = Instant::now();
        let mut gate = DownloadFlood::default();
        assert!(gate.allow(true, t, false));
        // It failed, was stopped, or only moved inside the document.
        gate.host_navigated();
        gate.host_load_ended();
        assert!(!gate.allow(true, at(t, 1), true));
        gate.document_committed(true, at(t, 2), true);
        assert!(!gate.allow(true, at(t, 3), false));
        // A commit that is not the load's own does not use its credit.
        gate.host_navigated();
        gate.document_committed(true, at(t, 4), false);
        assert!(!gate.allow(true, at(t, 5), false));
        gate.document_committed(true, at(t, 6), true);
        assert!(gate.allow(true, at(t, 7), false));
    }
}
