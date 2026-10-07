//! Spec §7.4: when the page's renderer dies (WebView2 `ProcessFailed` /
//! WKWebView WebContent termination) the page is reloaded once; dying again
//! soon after that reload gives up and the body shows that the document
//! could not be shown. One rule for both OSes.

use std::time::{Duration, Instant};

/// A reloaded page gets this long to show its document again before a
/// crash counts as a new one (and earns another reload).
pub const CRASH_STABLE: Duration = Duration::from_secs(30);

/// Whether a crash at `now` gives up, given when the page was last reloaded
/// after a crash (`None`: never). Only a crash within `CRASH_STABLE` of that
/// reload (the same document crashing it again) gives up. The shell's
/// `ready` is no signal here: it is posted before the document is pushed
/// again, so re-arming on it would let a document that kills the page
/// reload forever.
pub fn crash_gives_up(reloaded_at: Option<Instant>, now: Instant) -> bool {
    reloaded_at.is_some_and(|t| now.saturating_duration_since(t) < CRASH_STABLE)
}

#[cfg(test)]
mod tests {
    use super::{CRASH_STABLE, crash_gives_up};
    use std::time::{Duration, Instant};

    #[test]
    fn a_first_crash_reloads_and_a_quick_second_one_gives_up() {
        let t0 = Instant::now();
        assert!(!crash_gives_up(None, t0));
        assert!(crash_gives_up(Some(t0), t0 + Duration::from_secs(2)));
        assert!(crash_gives_up(
            Some(t0),
            t0 + CRASH_STABLE - Duration::from_millis(1)
        ));
    }

    #[test]
    fn a_crash_long_after_the_reload_reloads_again() {
        let t0 = Instant::now();
        assert!(!crash_gives_up(Some(t0), t0 + CRASH_STABLE));
        assert!(!crash_gives_up(Some(t0), t0 + CRASH_STABLE * 4));
    }
}
