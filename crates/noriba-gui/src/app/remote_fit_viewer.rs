//! Viewing PC side of fitting a remote terminal to the PC that is using it (#479): which size its host PC is
//! told, and when.

use std::time::{Duration, Instant};

use noriba_messaging::mirror::FitTarget;

use super::App;
use crate::messaging::mirror_watch::PeerKey;
use crate::state::ids::TerminalId;

/// A fit goes out once the wish has been unchanged this long.
pub(crate) const FIT_SETTLE: Duration = Duration::from_millis(300);

/// One fit handed to a watcher: the peer, its terminal and size, and whether a person operated it.
pub(crate) type FitSent = (PeerKey, Option<FitTarget>, bool);

/// A size and the peer whose terminal it is for.
type Wish = (PeerKey, FitTarget);

#[derive(Default)]
pub(super) struct ViewerFit {
    /// The remote terminal the main area shows; `None` for a local one or a minimized window.
    shown: Option<TerminalId>,
    /// A person selected this one; taken up once it is the shown one.
    selected: Option<TerminalId>,
    /// A person operated the shown terminal and its host PC has not been told.
    operated: bool,
    /// The wish as of the last look: a change starts the settle time again.
    wish: Option<Wish>,
    /// When the waiting fit goes out.
    due: Option<Instant>,
    /// The peer holding a size, and that size.
    told: Option<Wish>,
    recorder: Option<Vec<FitSent>>,
}

impl ViewerFit {
    /// Test seam: hand the fits to the host again.
    #[cfg(test)]
    pub(super) fn stop_recording(&mut self) {
        self.recorder = None;
    }

    pub(super) fn due(&self) -> Option<Instant> {
        self.due
    }

    fn waiting(&self) -> bool {
        self.wish.is_some() && (self.operated || self.wish != self.told)
    }
}

impl App {
    /// After the layout pass and in Phase A: follow the shown remote terminal and its size.
    pub(crate) fn sync_viewer_fit(&mut self, now: Instant) {
        let armed = self.viewer_fit.due;
        self.follow_shown_remote();
        let due = if self.viewer_fit.waiting() {
            Some(self.viewer_fit.due.unwrap_or(now + FIT_SETTLE))
        } else {
            None
        };
        match due {
            Some(at) if now >= at => self.send_viewer_fit(self.viewer_fit.operated),
            due => self.viewer_fit.due = due,
        }
        // `sync_remote_fit` re-arms every frame; only a change needs saying here.
        if self.viewer_fit.due != armed {
            self.arm_remote_fit_deadline();
        }
    }

    /// Send a waiting fit at once as operated, before an input; nothing when none waits.
    pub(in crate::app) fn flush_viewer_fit(&mut self) {
        self.follow_shown_remote();
        if self.viewer_fit.waiting() {
            self.send_viewer_fit(true);
            self.arm_remote_fit_deadline();
        }
    }

    /// A person made the active terminal active, or came back to the window: its next fit is theirs.
    pub(in crate::app) fn note_viewer_selected(&mut self) {
        let active = self.state.active_terminal;
        self.viewer_fit.selected = active.filter(|_| self.active_is_remote());
    }

    /// A person pressed the shown remote terminal: its fit goes at once.
    pub(in crate::app) fn press_viewer_fit(&mut self) {
        if self.active_is_remote() {
            self.note_viewer_selected();
            self.flush_viewer_fit();
        }
    }

    /// The window lost the focus: nothing still unsent is a person's any more.
    pub(in crate::app) fn settle_viewer_fit(&mut self) {
        self.viewer_fit.selected = None;
        self.viewer_fit.operated = false;
        if let Some((peer, _)) = &self.viewer_fit.told
            && let Some(host) = self.host_of_peer(peer)
        {
            host.settle_remote_fit(peer);
        }
    }

    /// The window is minimized: released here, since no frame may follow.
    pub(in crate::app) fn release_viewer_fit(&mut self) {
        self.viewer_fit.selected = None;
        self.follow_shown_remote();
        self.arm_remote_fit_deadline();
    }

    /// Releases the size of a terminal no longer shown (or no longer shared), and reads the current wish.
    fn follow_shown_remote(&mut self) {
        let minimized = self.state.window_state.minimized;
        let shown = self
            .state
            .active_terminal
            .filter(|&tid| !minimized && self.state.remote.get(tid).is_some());
        if shown != self.viewer_fit.shown {
            self.viewer_fit.shown = shown;
            self.viewer_fit.operated = false;
            self.viewer_fit.wish = None;
            self.viewer_fit.due = None;
            self.release_told();
        }
        if shown.is_some()
            && let Some(selected) = self.viewer_fit.selected.take()
            && shown == Some(selected)
        {
            self.viewer_fit.operated = true;
            self.viewer_fit.due = None;
        }
        let wish = shown.and_then(|tid| {
            let terminal = self.state.remote.get(tid)?;
            let (cols, lines) = self.remote_fits.layout?;
            let target = FitTarget {
                terminal: terminal.remote_id,
                cols,
                lines,
            };
            terminal
                .shares_screen
                .then(|| (terminal.peer.clone(), target))
        });
        if wish != self.viewer_fit.wish {
            if wish.is_none() {
                self.release_told();
            }
            self.viewer_fit.wish = wish;
            self.viewer_fit.due = None;
        }
    }

    fn release_told(&mut self) {
        if let Some((peer, _)) = self.viewer_fit.told.take() {
            self.hand_fit(peer, None, false);
        }
    }

    fn send_viewer_fit(&mut self, operated: bool) {
        let Some((peer, target)) = self.viewer_fit.wish.clone() else {
            return;
        };
        self.viewer_fit.told = Some((peer.clone(), target));
        self.viewer_fit.operated = false;
        self.viewer_fit.due = None;
        self.hand_fit(peer, Some(target), operated);
    }

    fn hand_fit(&mut self, peer: PeerKey, target: Option<FitTarget>, operated: bool) {
        // The host takes a fit only for a wanted terminal, so the list goes first.
        self.push_wants();
        // A forgotten peer is not named to its watcher again.
        if self.state.remote.peer(&peer).is_none() {
            return;
        }
        match &mut self.viewer_fit.recorder {
            Some(sent) => sent.push((peer, target, operated)),
            None => {
                if let Some(host) = self.host_of_peer(&peer) {
                    host.set_remote_fit(&peer, target, operated);
                }
            }
        }
    }

    fn host_of_peer(&self, peer: &PeerKey) -> Option<&crate::messaging::host::MessagingHost> {
        let project = self.state.remote.peer(peer)?.project;
        self.messaging.get(&project)
    }

    /// Test seam: record `Fit` sends instead of handing them to a host.
    #[doc(hidden)]
    pub fn test_record_remote_fit(&mut self) {
        self.viewer_fit.recorder = Some(Vec::new());
    }

    /// Test seam: the `Fit` sends recorded so far.
    #[doc(hidden)]
    pub fn test_remote_fit_sent(&self) -> Vec<(PeerKey, Option<FitTarget>, bool)> {
        self.viewer_fit.recorder.clone().unwrap_or_default()
    }
}
