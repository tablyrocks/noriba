use noriba_terminal::SyncOutput;
use std::time::{Duration, Instant};

// The pure predicate is a thin composition over SyncOutput; we
// duplicate the shape here to keep the test independent of App
// internals. The App wraps this in a method that reads terminal
// state.
fn should_skip(so: &SyncOutput, now: Instant, timeout: Duration) -> bool {
    so.started_at().is_some() && !so.watchdog_expired_at(now, timeout)
}

#[test]
fn idle_never_skips() {
    let so = SyncOutput::default();
    let now = Instant::now();
    assert!(!should_skip(&so, now, Duration::from_millis(150)));
}
// (Deeper coverage — active/expired — is already exercised by
// sync_output_watchdog_expires_at_deadline in noriba-terminal.)
