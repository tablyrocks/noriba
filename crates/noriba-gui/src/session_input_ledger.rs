//! Whether text may sit on the input line of a terminal's program, so that a
//! delivery can wait for it (#438). Times are passed in by the caller.

use std::time::{Duration, Instant};

/// How soon after an Enter OSC 7501 `working` must arrive to confirm that the
/// input was submitted.
pub(crate) const SUBMIT_WINDOW: Duration = Duration::from_secs(1);

/// How long after the last input a delivery stops waiting for a submit.
pub(crate) const HOLD_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, Default)]
pub(crate) struct InputLedger {
    /// Text may sit on the program's input line.
    present: bool,
    /// When the last input that sets `present` was written.
    last_input_at: Option<Instant>,
    /// An Enter written while `present`; a `working` that follows within
    /// `SUBMIT_WINDOW` clears `present`.
    enter_at: Option<Instant>,
    /// The remote viewer whose keys are all the input since the line was last
    /// known empty; `None` when anything else wrote some of it.
    only_viewer: Option<u64>,
}

impl InputLedger {
    /// Bytes of input were written to the PTY at `now`; `working` is whether
    /// OSC 7501 says the program works.
    pub(crate) fn note_written(&mut self, bytes: &[u8], now: Instant, working: bool) {
        self.note(bytes, now, working, None);
    }

    /// `note_written` for a key of the remote viewer `viewer`.
    pub(crate) fn note_viewer_written(
        &mut self,
        bytes: &[u8],
        now: Instant,
        working: bool,
        viewer: u64,
    ) {
        self.note(bytes, now, working, Some(viewer));
    }

    /// Whether the input that may be present is all keys of `viewer`.
    pub(crate) fn is_only_from(&self, viewer: u64) -> bool {
        self.present && self.only_viewer == Some(viewer)
    }

    fn note(&mut self, bytes: &[u8], now: Instant, working: bool, viewer: Option<u64>) {
        if bytes.is_empty() {
            return;
        }
        // Only a bare CR submits; a line feed or a paste adds to the line.
        if bytes != b"\r" {
            if !self.present || self.only_viewer != viewer {
                self.only_viewer = viewer.filter(|_| !self.present);
            }
            self.present = true;
            self.last_input_at = Some(now);
            self.enter_at = None;
        } else if self.present {
            if working {
                // An Enter while the program works empties its input line.
                self.present = false;
                self.enter_at = None;
            } else {
                self.enter_at = Some(now);
            }
        }
    }

    /// OSC 7501 `working` arrived at `now`.
    pub(crate) fn note_working(&mut self, now: Instant) {
        let submitted = self
            .enter_at
            .is_some_and(|at| now.saturating_duration_since(at) <= SUBMIT_WINDOW);
        if submitted {
            self.present = false;
            self.enter_at = None;
        }
    }

    /// Back to the initial state.
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    /// `last input + HOLD_TIMEOUT` while input may be present.
    pub(crate) fn hold_until(&self) -> Option<Instant> {
        self.last_input_at
            .filter(|_| self.present)
            .map(|at| at + HOLD_TIMEOUT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// A ledger with unfinished input written at `t0`.
    fn typed(t0: Instant) -> InputLedger {
        let mut ledger = InputLedger::default();
        ledger.note_written(b"a", t0, false);
        ledger
    }

    /// A ledger with input and then an Enter, both written at `t0`.
    fn entered(t0: Instant) -> InputLedger {
        let mut ledger = typed(t0);
        ledger.note_written(b"\r", t0, false);
        ledger
    }

    #[test]
    fn other_input_sets_present() {
        let t0 = Instant::now();
        assert_eq!(typed(t0).hold_until(), Some(t0 + HOLD_TIMEOUT));
    }

    #[test]
    fn enter_without_input_sets_nothing() {
        let t0 = Instant::now();
        let mut ledger = InputLedger::default();
        ledger.note_written(b"\r", t0, false);
        assert_eq!(ledger.hold_until(), None);
    }

    #[test]
    fn a_later_input_moves_the_hold() {
        let t0 = Instant::now();
        let later = t0 + Duration::from_secs(10);
        let mut ledger = typed(t0);
        ledger.note_written(b"b", later, false);
        assert_eq!(ledger.hold_until(), Some(later + HOLD_TIMEOUT));
    }

    #[test]
    fn enter_then_working_within_the_window_clears() {
        let t0 = Instant::now();
        let mut ledger = entered(t0);
        ledger.note_working(t0 + ms(110));
        assert_eq!(ledger.hold_until(), None);
    }

    #[test]
    fn working_exactly_at_the_window_clears() {
        let t0 = Instant::now();
        let mut ledger = entered(t0);
        ledger.note_working(t0 + SUBMIT_WINDOW);
        assert_eq!(ledger.hold_until(), None);
    }

    #[test]
    fn working_after_the_window_does_not_clear() {
        let t0 = Instant::now();
        let mut ledger = entered(t0);
        ledger.note_working(t0 + SUBMIT_WINDOW + ms(1));
        assert_eq!(ledger.hold_until(), Some(t0 + HOLD_TIMEOUT));
    }

    #[test]
    fn working_without_an_enter_does_not_clear() {
        let t0 = Instant::now();
        let mut ledger = typed(t0);
        ledger.note_working(t0);
        assert_eq!(ledger.hold_until(), Some(t0 + HOLD_TIMEOUT));
    }

    #[test]
    fn input_after_the_enter_cancels_the_pending_submit() {
        let t0 = Instant::now();
        let mut ledger = entered(t0);
        ledger.note_written(b"b", t0, false);
        ledger.note_working(t0 + ms(110));
        assert_eq!(ledger.hold_until(), Some(t0 + HOLD_TIMEOUT));
    }

    #[test]
    fn enter_while_working_clears() {
        let t0 = Instant::now();
        let mut ledger = typed(t0);
        ledger.note_written(b"\r", t0, true);
        assert_eq!(ledger.hold_until(), None);
    }

    #[test]
    fn ctrl_c_ctrl_u_backspace_and_esc_only_set() {
        let t0 = Instant::now();
        let held = Some(t0 + HOLD_TIMEOUT);
        for key in [b"\x03", b"\x15", b"\x7f", b"\x1b"] {
            let mut after_text = typed(t0);
            after_text.note_written(key, t0, false);
            assert_eq!(after_text.hold_until(), held, "{key:?} after text");

            let mut alone = InputLedger::default();
            alone.note_written(key, t0, false);
            assert_eq!(alone.hold_until(), held, "{key:?} alone");
        }
    }

    #[test]
    fn a_line_feed_is_other_input() {
        let t0 = Instant::now();
        let mut ledger = InputLedger::default();
        ledger.note_written(b"\n", t0, false);
        assert_eq!(ledger.hold_until(), Some(t0 + HOLD_TIMEOUT));
    }

    #[test]
    fn a_paste_is_other_input() {
        let t0 = Instant::now();
        let mut ledger = InputLedger::default();
        ledger.note_written(b"\x1b[200~hi\x1b[201~", t0, false);
        assert_eq!(ledger.hold_until(), Some(t0 + HOLD_TIMEOUT));
    }

    #[test]
    fn empty_bytes_change_nothing() {
        let t0 = Instant::now();
        let mut ledger = InputLedger::default();
        ledger.note_written(b"", t0, false);
        assert_eq!(ledger.hold_until(), None);

        // A pending submit survives an empty write.
        let mut ledger = entered(t0);
        ledger.note_written(b"", t0 + ms(10), false);
        assert_eq!(ledger.hold_until(), Some(t0 + HOLD_TIMEOUT));
        ledger.note_working(t0 + ms(110));
        assert_eq!(ledger.hold_until(), None);
    }

    #[test]
    fn reset_clears_everything() {
        let t0 = Instant::now();
        let mut ledger = entered(t0);
        ledger.reset();
        ledger.note_working(t0);
        assert_eq!(ledger.hold_until(), None);
        ledger.note_written(b"a", t0, false);
        assert_eq!(ledger.hold_until(), Some(t0 + HOLD_TIMEOUT));
        // The Enter from before the reset is forgotten too.
        ledger.note_working(t0);
        assert_eq!(ledger.hold_until(), Some(t0 + HOLD_TIMEOUT));
    }

    #[test]
    fn a_cr_inside_other_bytes_is_other_input() {
        let t0 = Instant::now();
        for bytes in [&b"\x1b\r"[..], b"a\r", b"\x1b[200~a\rb\x1b[201~"] {
            let mut ledger = InputLedger::default();
            ledger.note_written(bytes, t0, false);
            assert_eq!(ledger.hold_until(), Some(t0 + HOLD_TIMEOUT), "{bytes:?}");
        }
    }

    #[test]
    fn a_second_enter_restarts_the_window() {
        let t0 = Instant::now();
        let second = t0 + Duration::from_secs(5);
        let mut ledger = entered(t0);
        ledger.note_written(b"\r", second, false);
        ledger.note_working(second + ms(110));
        assert_eq!(ledger.hold_until(), None);
    }

    #[test]
    fn a_viewers_keys_alone_are_that_viewers_input() {
        let t0 = Instant::now();
        let mut ledger = InputLedger::default();
        assert!(!ledger.is_only_from(1));
        ledger.note_viewer_written(b"\x1b", t0, false, 1);
        ledger.note_viewer_written(b"\t", t0, false, 1);
        // An Enter adds nothing to the line, whoever writes it.
        ledger.note_written(b"\r", t0, false);
        assert!(ledger.is_only_from(1));
        assert!(!ledger.is_only_from(2));
    }

    #[test]
    fn a_local_write_makes_the_input_mixed_until_the_line_is_empty() {
        let t0 = Instant::now();
        let mut ledger = InputLedger::default();
        ledger.note_viewer_written(b"\x1b", t0, false, 1);
        ledger.note_written(b"a", t0, false);
        ledger.note_viewer_written(b"\x1b", t0, false, 1);
        assert!(!ledger.is_only_from(1));
        // Local input first is just as mixed.
        let mut ledger = typed(t0);
        ledger.note_viewer_written(b"\x1b", t0, false, 1);
        assert!(!ledger.is_only_from(1));
        // A confirmed submit forgets the authors.
        ledger.note_written(b"\r", t0, true);
        assert!(!ledger.is_only_from(1));
        ledger.note_viewer_written(b"\x1b", t0, false, 1);
        assert!(ledger.is_only_from(1));
    }

    #[test]
    fn another_viewers_key_makes_the_input_mixed() {
        let t0 = Instant::now();
        let mut ledger = InputLedger::default();
        ledger.note_viewer_written(b"\x1b", t0, false, 1);
        ledger.note_viewer_written(b"\x1b", t0, false, 2);
        ledger.note_viewer_written(b"\x1b", t0, false, 1);
        assert!(!ledger.is_only_from(1));
        assert!(!ledger.is_only_from(2));
    }

    #[test]
    fn reset_forgets_the_viewer() {
        let t0 = Instant::now();
        let mut ledger = InputLedger::default();
        ledger.note_viewer_written(b"\x1b", t0, false, 1);
        ledger.reset();
        assert!(!ledger.is_only_from(1));
    }

    #[test]
    fn an_unconfirmed_enter_keeps_the_hold_time() {
        let t0 = Instant::now();
        let mut ledger = typed(t0);
        ledger.note_written(b"\r", t0 + Duration::from_secs(10), false);
        assert_eq!(ledger.hold_until(), Some(t0 + HOLD_TIMEOUT));
    }
}
