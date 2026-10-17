//! v0.5.10 (spec §5 D): `Window::request_frame_at` on macOS. No thread and
//! no AppKit selector: a delayed GCD main-queue block requests a coalesced
//! redraw at the deadline (the same `after` the sync watchdog uses).

use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use dispatch2::{DispatchQueue, DispatchTime};

use super::redraw::CoalescedRequester;

/// Record `at` as the window's pending deadline unless an earlier (or
/// equal) one is still in the future. `true` = schedule a wake-up for `at`.
/// A pending deadline at or before `now` has fired (or is about to), so it
/// no longer covers a later one.
pub(super) fn claim(pending: &Mutex<Option<Instant>>, at: Instant, now: Instant) -> bool {
    let mut pending = pending.lock().unwrap_or_else(PoisonError::into_inner);
    if pending.is_some_and(|cur| cur > now && cur <= at) {
        return false;
    }
    *pending = Some(at);
    true
}

/// Request a redraw through `requester` at `at` (at once if it has passed).
pub(super) fn redraw_at(requester: CoalescedRequester, at: Instant) {
    let delay = at.saturating_duration_since(Instant::now());
    let Ok(when) = DispatchTime::try_from(delay) else {
        requester.request();
        return;
    };
    if let Err(e) = DispatchQueue::main().after(when, move || requester.request()) {
        tracing::warn!("failed to schedule a deadline frame: {e:?}");
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use super::claim;

    #[test]
    fn claim_keeps_only_the_earliest_future_deadline() {
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        let pending = Mutex::new(None);
        assert!(claim(&pending, t0 + ms(100), t0));
        assert!(!claim(&pending, t0 + ms(150), t0), "a later one is covered");
        assert!(
            !claim(&pending, t0 + ms(100), t0),
            "an equal one is covered"
        );
        assert!(
            claim(&pending, t0 + ms(32), t0),
            "an earlier one is scheduled"
        );
        assert!(
            claim(&pending, t0 + ms(150), t0 + ms(40)),
            "a passed deadline covers nothing"
        );
    }
}
