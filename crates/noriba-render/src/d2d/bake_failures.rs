//! Give-up bookkeeping for the glyph and layer bakes: a bake that keeps
//! failing (e.g. a device that cannot create bitmaps) would otherwise be
//! retried every glyph / layer every frame, each attempt allocating before
//! falling back to a direct draw. After `GIVE_UP_AFTER` failures in a row
//! the cache stops baking until it drops its device resources (a device
//! rebuild replaces the failure state).

/// Consecutive failed bakes after which a cache draws directly until it drops its device resources.
pub(crate) const GIVE_UP_AFTER: u32 = 8;

/// What the caller should log for a failure it just recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FailureNote {
    /// The first failure of the cache's life: warn once.
    First,
    /// This failure made the cache give up: say so once.
    GaveUp,
    /// Already reported.
    Quiet,
}

/// Counts failed bakes in a row (pure).
#[derive(Debug, Default)]
pub(crate) struct BakeFailures {
    consecutive: u32,
    warned: bool,
    gave_up: bool,
}

impl BakeFailures {
    /// Whether the cache gave up baking (draw directly).
    pub(crate) fn gave_up(&self) -> bool {
        self.gave_up
    }

    /// A bake succeeded: the failures were not persistent.
    pub(crate) fn succeeded(&mut self) {
        self.consecutive = 0;
    }

    /// A bake failed; returns what to log.
    pub(crate) fn failed(&mut self) -> FailureNote {
        self.consecutive = self.consecutive.saturating_add(1);
        if !self.gave_up && self.consecutive >= GIVE_UP_AFTER {
            self.gave_up = true;
            return FailureNote::GaveUp;
        }
        if !self.warned {
            self.warned = true;
            return FailureNote::First;
        }
        FailureNote::Quiet
    }
}

#[cfg(test)]
mod tests {
    use super::{BakeFailures, FailureNote, GIVE_UP_AFTER};

    #[test]
    fn gives_up_after_consecutive_failures_and_reports_each_step_once() {
        let mut f = BakeFailures::default();
        assert_eq!(f.failed(), FailureNote::First);
        for _ in 2..GIVE_UP_AFTER {
            assert_eq!(f.failed(), FailureNote::Quiet);
            assert!(!f.gave_up());
        }
        assert_eq!(f.failed(), FailureNote::GaveUp);
        assert!(f.gave_up());
        assert_eq!(f.failed(), FailureNote::Quiet);
        assert!(f.gave_up());
    }

    #[test]
    fn a_success_resets_the_run_but_not_the_first_warning() {
        let mut f = BakeFailures::default();
        for _ in 1..GIVE_UP_AFTER {
            f.failed();
        }
        f.succeeded();
        for _ in 1..GIVE_UP_AFTER {
            assert_eq!(f.failed(), FailureNote::Quiet);
        }
        assert!(!f.gave_up(), "the run restarted after the success");
        assert_eq!(f.failed(), FailureNote::GaveUp);
    }

    #[test]
    fn giving_up_is_permanent() {
        let mut f = BakeFailures::default();
        for _ in 0..GIVE_UP_AFTER {
            f.failed();
        }
        f.succeeded();
        assert!(f.gave_up());
    }
}
