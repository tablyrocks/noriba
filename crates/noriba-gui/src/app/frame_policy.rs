//! Whether the frame `App::render` is about to draw may be partial
//! (v0.5.0-mac.5b final-review fix wave).
//!
//! The dirt the window recorded only describes what was *requested*.
//! `render` itself changes state the requests never announced: Phase A
//! pumps PTY bytes and reaps sessions, and some visuals change with time
//! alone (the bell overlay fade, the MainTerminal header's residual
//! status label). A frame whose dirt says "cursor cell only" must still
//! be full whenever one of those applies, or the change stays off screen
//! until something else repaints it. This record is the single place that
//! decides; `render` feeds it and asks it once per frame.
//!
//! OS-neutral: on Windows every frame is full anyway (D2D has no partial
//! path), so the answer only matters on macOS.

/// What the frames so far imply about the next one.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FramePolicy {
    /// Sticky until a full frame is presented: Phase A changed state that
    /// no request covered (PTY bytes fed, a session reaped), or a frame
    /// failed after taking the recorded dirt. Survives frames that return
    /// early (hidden, `SyncPending`, a frame skipped in a key's echo wait)
    /// because those present nothing.
    force_full_next: bool,
    /// The last presented frame drew a visual that changes with time
    /// alone (bell overlay, status label, hover / gradient / modal
    /// animation), so the next frame may show it changed anywhere.
    last_drew_time_driven: bool,
}

impl FramePolicy {
    /// State changed outside any request: `fed` PTY bytes into a session
    /// (Phase A of `render`, or the paste path), `reaped` an exited
    /// session.
    pub(crate) fn note_changes(&mut self, fed: bool, reaped: bool) {
        if fed || reaped {
            self.force_full_next = true;
        }
    }

    /// State changed outside any request for a reason other than PTY bytes
    /// or a reap (#87: a remote terminal's state or screen arrived).
    pub(crate) fn note_external_change(&mut self) {
        self.force_full_next = true;
    }

    /// Whether the frame about to open must be full regardless of the
    /// recorded dirt.
    pub(crate) fn must_be_full(&self) -> bool {
        self.force_full_next || self.last_drew_time_driven
    }

    /// A frame failed after the dirt was taken (begin, draw or present):
    /// nothing reached the screen, so the next frame repaints everything.
    pub(crate) fn frame_failed(&mut self) {
        self.force_full_next = true;
    }

    /// A frame was presented. `partial` is the path it took; a full frame
    /// covers every pending forced change. `drew_time_driven` is whether
    /// it drew a time-driven visual.
    pub(crate) fn frame_presented(&mut self, partial: bool, drew_time_driven: bool) {
        if !partial {
            self.force_full_next = false;
        }
        self.last_drew_time_driven = drew_time_driven;
    }
}

#[cfg(test)]
mod tests {
    use super::FramePolicy;

    #[test]
    fn fresh_policy_allows_partial() {
        assert!(!FramePolicy::default().must_be_full());
    }

    #[test]
    fn fed_or_reaped_forces_full_until_a_full_present() {
        for (fed, reaped) in [(true, false), (false, true), (true, true)] {
            let mut p = FramePolicy::default();
            p.note_changes(fed, reaped);
            assert!(p.must_be_full());
            p.frame_presented(false, false);
            assert!(!p.must_be_full());
        }
    }

    #[test]
    fn an_external_change_forces_full_until_a_full_present() {
        let mut p = FramePolicy::default();
        p.note_external_change();
        assert!(p.must_be_full());
        p.frame_presented(true, false);
        assert!(p.must_be_full());
        p.frame_presented(false, false);
        assert!(!p.must_be_full());
    }

    #[test]
    fn nothing_changed_in_phase_a_keeps_partial() {
        let mut p = FramePolicy::default();
        p.note_changes(false, false);
        assert!(!p.must_be_full());
    }

    #[test]
    fn forced_state_survives_frames_that_present_nothing() {
        // Hidden / SyncPending renders return before presenting.
        let mut p = FramePolicy::default();
        p.note_changes(true, false);
        p.note_changes(false, false);
        assert!(p.must_be_full());
    }

    #[test]
    fn failure_is_sticky_until_a_full_present() {
        let mut p = FramePolicy::default();
        p.frame_failed();
        assert!(p.must_be_full());
        p.frame_failed();
        assert!(p.must_be_full());
        p.frame_presented(false, false);
        assert!(!p.must_be_full());
    }

    #[test]
    fn a_partial_present_does_not_clear_a_forced_full() {
        let mut p = FramePolicy::default();
        p.frame_failed();
        p.frame_presented(true, false);
        assert!(p.must_be_full());
    }

    #[test]
    fn time_driven_visual_forces_exactly_the_next_frame() {
        let mut p = FramePolicy::default();
        p.frame_presented(true, true);
        assert!(p.must_be_full());
        p.frame_presented(false, false);
        assert!(!p.must_be_full());
    }
}
