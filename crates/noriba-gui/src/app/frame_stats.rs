//! Per-kind frame counters behind the `noriba_gui::render` log
//! (v0.5.0-mac.5b spec §5-1). Pure: `App::render` records each frame and
//! logs the counts every [`LOG_INTERVAL`]; the only steady-state cost is
//! a few integer increments.
//!
//! The log is opt-in via the env var `NORIBA_FRAME_STATS=1` (read once in
//! [`FrameStats::new`]). The tracing subscriber has no `env-filter`
//! feature, so `RUST_LOG` cannot select this target; the line is emitted
//! at INFO, the subscriber's fixed level, only when enabled.

use std::time::{Duration, Instant};

/// How often the counts are logged (and reset).
pub(crate) const LOG_INTERVAL: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrameKind {
    Full,
    Partial,
    SkippedHidden,
    /// v0.5.10: left undrawn in a key's echo wait (only a cursor show /
    /// hide was taken in, `FrameDeadlines::may_skip_frame`).
    SkippedEchoWait,
    /// #148: left undrawn because only a wake asked for it and nothing in
    /// the active terminal changed; the ambient tick draws it.
    SkippedAmbient,
    /// #397: held back because a lost GPU device's retry is still ahead.
    SkippedDeviceRetry,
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
    pub skipped_echo_wait: u64,
    pub skipped_ambient: u64,
    pub skipped_device_retry: u64,
}

#[derive(Debug)]
pub(crate) struct FrameStats {
    counts: FrameCounts,
    /// Presented frames since start (never reset; read by a test seam).
    presented_total: u64,
    window_start: Instant,
    enabled: bool,
}

impl FrameStats {
    /// Enabled iff the env var `NORIBA_FRAME_STATS` is `"1"`.
    pub(crate) fn new(now: Instant) -> Self {
        let enabled = std::env::var("NORIBA_FRAME_STATS").is_ok_and(|v| v == "1");
        Self::with_enabled(now, enabled)
    }

    pub(crate) fn with_enabled(now: Instant, enabled: bool) -> Self {
        Self {
            counts: FrameCounts::default(),
            presented_total: 0,
            window_start: now,
            enabled,
        }
    }

    pub(crate) fn record(&mut self, kind: FrameKind) {
        if matches!(kind, FrameKind::Full | FrameKind::Partial) {
            self.presented_total += 1;
        }
        match kind {
            FrameKind::Full => self.counts.full += 1,
            FrameKind::Partial => self.counts.partial += 1,
            FrameKind::SkippedHidden => self.counts.skipped_hidden += 1,
            FrameKind::SkippedEchoWait => self.counts.skipped_echo_wait += 1,
            FrameKind::SkippedAmbient => self.counts.skipped_ambient += 1,
            FrameKind::SkippedDeviceRetry => self.counts.skipped_device_retry += 1,
        }
    }

    /// Frames presented (full or partial) since start.
    pub(crate) fn presented_total(&self) -> u64 {
        self.presented_total
    }

    /// The counts since the last call, once [`LOG_INTERVAL`] has elapsed
    /// (then the window restarts at `now`); `None` before that, and always
    /// `None` when disabled.
    pub(crate) fn take_if_due(&mut self, now: Instant) -> Option<FrameCounts> {
        if !self.enabled {
            return None;
        }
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
        let mut s = FrameStats::with_enabled(t0, true);
        s.record(FrameKind::Full);
        s.record(FrameKind::Partial);
        s.record(FrameKind::Partial);
        s.record(FrameKind::SkippedHidden);
        s.record(FrameKind::SkippedEchoWait);
        s.record(FrameKind::SkippedEchoWait);
        assert_eq!(s.presented_total(), 3, "skipped frames present nothing");
        let c = s.take_if_due(t0 + LOG_INTERVAL).expect("due");
        assert_eq!(
            c,
            FrameCounts {
                full: 1,
                partial: 2,
                skipped_hidden: 1,
                skipped_echo_wait: 2,
                skipped_ambient: 0,
                skipped_device_retry: 0,
            }
        );
    }

    #[test]
    fn frame_stats_counts_skipped_ambient() {
        let t0 = Instant::now();
        let mut s = FrameStats::with_enabled(t0, true);
        s.record(FrameKind::SkippedAmbient);
        s.record(FrameKind::SkippedAmbient);
        s.record(FrameKind::Full);
        assert_eq!(s.presented_total(), 1, "a deferred frame presents nothing");
        let c = s.take_if_due(t0 + LOG_INTERVAL).expect("due");
        assert_eq!(
            c,
            FrameCounts {
                full: 1,
                skipped_ambient: 2,
                ..FrameCounts::default()
            }
        );
    }

    #[test]
    fn not_due_before_interval_and_resets_after() {
        let t0 = Instant::now();
        let mut s = FrameStats::with_enabled(t0, true);
        s.record(FrameKind::Full);
        assert_eq!(s.take_if_due(t0 + Duration::from_secs(9)), None);
        assert!(s.take_if_due(t0 + LOG_INTERVAL).is_some());
        assert_eq!(
            s.take_if_due(t0 + LOG_INTERVAL + LOG_INTERVAL),
            Some(FrameCounts::default())
        );
    }

    #[test]
    fn disabled_stats_never_become_due() {
        let t0 = Instant::now();
        let mut s = FrameStats::with_enabled(t0, false);
        s.record(FrameKind::Full);
        assert_eq!(s.take_if_due(t0 + LOG_INTERVAL * 10), None);
    }
}
