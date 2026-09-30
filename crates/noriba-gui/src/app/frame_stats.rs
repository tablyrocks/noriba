//! Per-kind frame counters behind the `noriba_gui::render` debug log
//! (v0.5.0-mac.5b spec §5-1). Pure: `App::render` records each frame and
//! logs the counts every [`LOG_INTERVAL`]; the only steady-state cost is
//! three integer increments.

use std::time::{Duration, Instant};

/// How often the counts are logged (and reset).
pub(crate) const LOG_INTERVAL: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrameKind {
    Full,
    Partial,
    SkippedHidden,
}

impl FrameKind {
    /// The kind of a frame that was actually presented.
    pub(crate) fn presented(partial: bool) -> Self {
        if partial { Self::Partial } else { Self::Full }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct FrameCounts {
    pub full: u64,
    pub partial: u64,
    pub skipped_hidden: u64,
}

#[derive(Debug)]
pub(crate) struct FrameStats {
    counts: FrameCounts,
    window_start: Instant,
}

impl FrameStats {
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            counts: FrameCounts::default(),
            window_start: now,
        }
    }

    pub(crate) fn record(&mut self, kind: FrameKind) {
        match kind {
            FrameKind::Full => self.counts.full += 1,
            FrameKind::Partial => self.counts.partial += 1,
            FrameKind::SkippedHidden => self.counts.skipped_hidden += 1,
        }
    }

    /// The counts since the last call, once [`LOG_INTERVAL`] has elapsed
    /// (then the window restarts at `now`); `None` before that.
    pub(crate) fn take_if_due(&mut self, now: Instant) -> Option<FrameCounts> {
        if now.saturating_duration_since(self.window_start) < LOG_INTERVAL {
            return None;
        }
        self.window_start = now;
        Some(std::mem::take(&mut self.counts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_each_kind() {
        let t0 = Instant::now();
        let mut s = FrameStats::new(t0);
        s.record(FrameKind::Full);
        s.record(FrameKind::Partial);
        s.record(FrameKind::Partial);
        s.record(FrameKind::SkippedHidden);
        let c = s.take_if_due(t0 + LOG_INTERVAL).expect("due");
        assert_eq!(
            c,
            FrameCounts {
                full: 1,
                partial: 2,
                skipped_hidden: 1
            }
        );
    }

    #[test]
    fn not_due_before_interval_and_resets_after() {
        let t0 = Instant::now();
        let mut s = FrameStats::new(t0);
        s.record(FrameKind::Full);
        assert_eq!(s.take_if_due(t0 + Duration::from_secs(9)), None);
        assert!(s.take_if_due(t0 + LOG_INTERVAL).is_some());
        assert_eq!(
            s.take_if_due(t0 + LOG_INTERVAL + LOG_INTERVAL),
            Some(FrameCounts::default())
        );
    }
}
