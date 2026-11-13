//! Spec §4 [dialogs]: a page's alert / confirm / prompt / beforeunload is
//! shown only for the visible front web pane, a page that fires them in a
//! burst is offered a mute, and a dialog nobody can see is answered for the
//! user with the answer that changes nothing.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::event::{DialogAnswer, DialogKind};

/// Dialogs closer together than this count as a burst.
pub const DIALOG_WINDOW: Duration = Duration::from_secs(10);

/// The third dialog inside [`DIALOG_WINDOW`], and every one after it while
/// the burst lasts, offers the mute.
const BURST: usize = 3;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DialogLimiter {
    recent: VecDeque<Instant>,
    muted_seq: Option<u64>,
    /// The document the burst window belongs to.
    window_seq: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogDisposition {
    Show { offer_mute: bool },
    AutoDismiss,
}

impl DialogLimiter {
    /// Counts a dialog of the document `document_seq` arriving at `now`.
    /// A mute holds only for the document it was given for.
    pub fn on_dialog(&mut self, now: Instant, document_seq: u64) -> DialogDisposition {
        if self.muted_seq == Some(document_seq) {
            return DialogDisposition::AutoDismiss;
        }
        self.muted_seq = None;
        // A burst is the same page's: a new document starts a new window.
        if self.window_seq != Some(document_seq) {
            self.recent.clear();
            self.window_seq = Some(document_seq);
        }
        while self
            .recent
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) >= DIALOG_WINDOW)
        {
            self.recent.pop_front();
        }
        self.recent.push_back(now);
        // Only the last BURST matter: the oldest of them decides the window.
        while self.recent.len() > BURST {
            self.recent.pop_front();
        }
        DialogDisposition::Show {
            offer_mute: self.recent.len() >= BURST,
        }
    }

    /// Auto-dismiss every dialog until the document changes.
    pub fn mute(&mut self, document_seq: u64) {
        self.muted_seq = Some(document_seq);
    }
}

/// Executable-download confirmations one document may ask for; the rest are
/// discarded without asking (a page must not nag the user into a Save).
pub const DOWNLOADS_PER_DOCUMENT: u32 = 3;

/// Counts a document's download confirmations.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DownloadGate {
    seq: Option<u64>,
    asked: u32,
}

impl DownloadGate {
    /// Whether a confirmation may be asked for the document `document_seq`.
    pub fn allow(&mut self, document_seq: u64) -> bool {
        if self.seq != Some(document_seq) {
            self.seq = Some(document_seq);
            self.asked = 0;
        }
        if self.asked >= DOWNLOADS_PER_DOCUMENT {
            return false;
        }
        self.asked += 1;
        true
    }
}

/// Whether a dialog may be put in front of the user right now.
pub fn dialog_shown(is_active_terminal: bool, front_is_web: bool, window_minimized: bool) -> bool {
    is_active_terminal && front_is_web && !window_minimized
}

/// The answer for a dialog that is not shown (or muted): the one that does
/// nothing (`prompt` answers `null`, `beforeunload` lets the page go).
pub fn auto_answer(kind: DialogKind) -> DialogAnswer {
    match kind {
        DialogKind::Alert => DialogAnswer::Ok,
        DialogKind::Confirm | DialogKind::Prompt => DialogAnswer::Cancel,
        DialogKind::BeforeUnload => DialogAnswer::Leave,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_burst_of_timestamps_is_kept() {
        let mut l = DialogLimiter::default();
        let t0 = Instant::now();
        for i in 0..50 {
            l.on_dialog(t0 + Duration::from_millis(i), 1);
        }
        assert_eq!(l.recent.len(), BURST);
        assert_eq!(
            l.on_dialog(t0 + Duration::from_millis(60), 1),
            DialogDisposition::Show { offer_mute: true }
        );
    }
}
