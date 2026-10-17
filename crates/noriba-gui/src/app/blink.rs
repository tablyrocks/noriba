//! Cursor blink phase (v0.5.10). The platform blink tick flips it every
//! `BLINK_INTERVAL`; a key that goes to the shell shows the cursor and
//! holds that phase for one interval, so the caret never disappears while
//! it moves. The tick thread itself is unchanged: ticks inside the hold
//! are ignored.

use std::time::{Duration, Instant};

use super::App;

/// Cursor blink half-period; the same value as both platforms' blink tick
/// (`BLINK_INTERVAL_MS` on Windows, `BLINK_INTERVAL` on macOS).
pub const BLINK_INTERVAL: Duration = Duration::from_millis(400);

/// Whether the cursor is in its visible phase, and until when a key holds
/// it there.
#[derive(Debug, Clone, Copy)]
pub(super) struct BlinkPhase {
    visible: bool,
    hold_until: Option<Instant>,
}

impl BlinkPhase {
    pub(super) fn new() -> Self {
        Self {
            visible: true,
            hold_until: None,
        }
    }

    pub(super) fn visible(&self) -> bool {
        self.visible
    }

    /// Show the cursor and hold it until `now + BLINK_INTERVAL`.
    fn restart(&mut self, now: Instant) {
        self.visible = true;
        self.hold_until = Some(now + BLINK_INTERVAL);
    }

    /// Flip the phase unless a key's hold is still running at `now`.
    fn toggle(&mut self, now: Instant) {
        if let Some(until) = self.hold_until {
            if now < until {
                return;
            }
            self.hold_until = None;
        }
        self.visible = !self.visible;
    }
}

impl App {
    /// Called when a key went to the shell: show the cursor and restart the
    /// blink phase.
    pub fn restart_blink(&mut self, now: Instant) {
        self.blink.restart(now);
    }

    /// Flip the blink phase. Called from the blink-timer tick; the resulting
    /// visibility is applied on the next `render`. A no-op while a key's
    /// hold (`restart_blink`) is running.
    pub fn toggle_blink(&mut self) {
        self.blink.toggle(Instant::now());
    }

    /// Whether the cursor is in its visible blink phase (a modal still
    /// draws it off; see `render`).
    pub fn blink_visible(&self) -> bool {
        self.blink.visible()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noriba_input::KeyEvent;

    #[test]
    fn a_key_restarts_the_blink_visible() {
        let mut app = App::new_test_app().unwrap();
        let _ = app.test_seed_fake_session();
        app.toggle_blink();
        assert!(!app.blink_visible(), "the tick hid the cursor");
        assert!(app.handle_key(KeyEvent::char('a')).sent);
        assert!(app.blink_visible(), "a key sent to the shell shows it");
        app.toggle_blink();
        assert!(
            app.blink_visible(),
            "the next tick inside the hold is ignored"
        );
    }

    #[test]
    fn a_key_that_sends_nothing_keeps_the_phase() {
        let mut app = App::new_test_app().unwrap();
        app.toggle_blink();
        // No terminal: nothing is sent.
        assert!(!app.handle_key(KeyEvent::char('a')).sent);
        assert!(!app.blink_visible());
    }

    #[test]
    fn toggle_is_ignored_until_the_hold_ends() {
        let t0 = Instant::now();
        let mut b = BlinkPhase::new();
        b.toggle(t0);
        assert!(!b.visible());
        b.restart(t0);
        assert!(b.visible());
        b.toggle(t0 + Duration::from_millis(1));
        assert!(b.visible(), "a tick inside the hold changes nothing");
        b.toggle(t0 + BLINK_INTERVAL - Duration::from_millis(1));
        assert!(b.visible(), "nor does the last one before it ends");
    }

    #[test]
    fn toggle_resumes_after_the_hold() {
        let t0 = Instant::now();
        let mut b = BlinkPhase::new();
        b.restart(t0);
        b.toggle(t0 + BLINK_INTERVAL);
        assert!(
            !b.visible(),
            "the first tick at the end of the hold hides it"
        );
        b.toggle(t0 + BLINK_INTERVAL + Duration::from_millis(1));
        assert!(b.visible(), "then it blinks on every tick again");
    }
}
