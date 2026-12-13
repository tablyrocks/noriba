//! The source of "now" shared by the fake agent's loop and the scenario, so
//! tests need no real sleeps to age a limit, a tick or a step.

use std::time::Instant;

/// The loop's source of "now", so tests need no real sleeps to age the idle
/// limit or the tick.
pub(crate) trait Clock {
    fn now(&self) -> Instant;
}

pub(crate) struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}
