//! Failed-authentication counts and the one notice per 30 minutes (spec 5.7 "通知").
//!
//! The counts live in `GuardState`, so they outlive a rebuilt host. Background threads only add to them (the
//! `on_*_end` calls) and wake the UI when the counts start to qualify (a notice becomes due, shown at once or
//! held back by the 30 minutes); the OS notification itself is posted by the UI thread. Monotonic time
//! (`Instant`) measures the 30 minutes: it is short, and a sleep only makes it run slower.

use super::*;
use noriba_messaging::handshake::{HandshakeError, HandshakeFailure};
use std::net::Ipv4Addr;
use std::time::Duration;

/// At most one notice per project in this long, and the window a count stays in.
pub const NOTICE_INTERVAL: Duration = Duration::from_secs(30 * 60);
/// `Abandoned` ends needed (without a `BadTag`) before a notice is worth showing.
pub const ABANDONED_NOTICE_COUNT: u32 = 3;

/// What the user is told. `ip` is the first source counted in the window; `count` is the number of counted
/// ends (every `BadTag` and `Abandoned` for `Verified`, the `Abandoned` ones for `Unverified`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MismatchNotice {
    /// At least one `BadTag`: a peer with another passcode, or a tampered connection.
    Verified { ip: Ipv4Addr, count: u32 },
    /// Only `Abandoned` ends: connections that never got far enough to say, perhaps passcode guessing.
    Unverified { ip: Ipv4Addr, count: u32 },
}

/// Which kind of end is counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Counted {
    BadTag,
    Abandoned,
}

/// What a responder end adds, if anything (spec 5.7 "通知"). A full CPace (`tags_verified`: Ta was right) is no
/// failed guess. A bare `BadTag` and a bare `Abandoned` are guess-like; a ticketed `BadTag` is a sign of tampering
/// (the offer proof was right, the rest was not); a ticketed `Abandoned` is not counted (a copied msg1 is no guess).
/// Nothing else is: `Protocol`, `Io`, `Refused`, `Rejected` and the stalls are not authentication failures.
pub(super) fn counted_by_responder(f: &HandshakeFailure) -> Option<Counted> {
    if f.tags_verified {
        return None;
    }
    match f.error {
        HandshakeError::BadTag => Some(Counted::BadTag),
        HandshakeError::Abandoned if !f.ticketed => Some(Counted::Abandoned),
        _ => None,
    }
}

/// What an initiator end adds, if anything: a bare `BadTag` unless it is the result of an hourly retry (a neighbour
/// project of the same name would otherwise notify every hour), and any ticketed `BadTag`. An initiator
/// `Abandoned` is not a counted end.
pub(super) fn counted_by_initiator(f: &HandshakeFailure, hourly_retry: bool) -> Option<Counted> {
    if f.tags_verified {
        return None;
    }
    match (f.error, f.ticketed) {
        (HandshakeError::BadTag, true) => Some(Counted::BadTag),
        (HandshakeError::BadTag, false) if !hourly_retry => Some(Counted::BadTag),
        _ => None,
    }
}

/// The notification side of `GuardState`.
///
/// A count lives in a window that starts at its first counted end. A count that cannot make a notice (fewer than
/// `ABANDONED_NOTICE_COUNT` `Abandoned`, no `BadTag`) is dropped when the window is over, so far-apart ends do not
/// add up; a count that can is kept until it is taken, even if the 30 minutes since the last notice are not over.
#[derive(Default)]
pub(super) struct Notify {
    window_start: Option<Instant>,
    bad_tags: u32,
    abandoned: u32,
    /// The source of the first counted end in the window.
    first_ip: Option<Ipv4Addr>,
    last_posted: Option<Instant>,
}

impl Notify {
    /// The counts go (an epoch change); the time of the last notice stays, so a repeated epoch change cannot make
    /// a notice every time.
    pub(super) fn clear(&mut self) {
        self.reset_counts();
    }

    fn reset_counts(&mut self) {
        self.window_start = None;
        self.bad_tags = 0;
        self.abandoned = 0;
        self.first_ip = None;
    }

    fn qualifies(&self) -> bool {
        self.bad_tags >= 1 || self.abandoned >= ABANDONED_NOTICE_COUNT
    }

    /// The end of the 30 minutes since the last notice, if it is still ahead.
    fn held_until(&self, now: Instant) -> Option<Instant> {
        self.last_posted
            .map(|t| t + NOTICE_INTERVAL)
            .filter(|until| *until > now)
    }

    fn has_notice(&self, now: Instant) -> bool {
        self.qualifies() && self.held_until(now).is_none()
    }

    /// Add one counted end from `ip` (`None`: not counted). `true` when the counts just became able to make a
    /// notice (nothing qualified before, something does now), whether it can be shown at once or is held back by
    /// the 30 minutes: the UI is woken then, takes it, or arms a deadline at `ready_at`. Further ends while a
    /// notice already qualifies return `false`.
    pub(super) fn record(&mut self, now: Instant, ip: Ipv4Addr, counted: Option<Counted>) -> bool {
        let Some(counted) = counted else {
            return false;
        };
        let was_qualifying = self.qualifies();
        if !was_qualifying
            && self
                .window_start
                .is_some_and(|start| now.duration_since(start) >= NOTICE_INTERVAL)
        {
            self.reset_counts();
        }
        if self.window_start.is_none() {
            self.window_start = Some(now);
            self.first_ip = Some(ip);
        }
        let n = match counted {
            Counted::BadTag => &mut self.bad_tags,
            Counted::Abandoned => &mut self.abandoned,
        };
        *n = n.saturating_add(1);
        !was_qualifying && self.qualifies()
    }

    fn take(&mut self, now: Instant) -> Option<MismatchNotice> {
        if !self.has_notice(now) {
            return None;
        }
        let ip = self.first_ip?;
        let notice = if self.bad_tags >= 1 {
            MismatchNotice::Verified {
                ip,
                count: self.bad_tags.saturating_add(self.abandoned),
            }
        } else {
            MismatchNotice::Unverified {
                ip,
                count: self.abandoned,
            }
        };
        self.reset_counts();
        self.last_posted = Some(now);
        Some(notice)
    }

    fn ready_at(&self, now: Instant) -> Option<Instant> {
        self.qualifies()
            .then(|| self.held_until(now).unwrap_or(now))
    }
}

impl ProjectGuard {
    /// The notice to show now, at most one per `NOTICE_INTERVAL` per project (also across rebuilt hosts, which
    /// share the guard); taking it empties the counts. The UI thread calls it in Phase A.
    pub fn take_notice(&self) -> Option<MismatchNotice> {
        let now = self.clock.now();
        self.lock().notify.take(now)
    }

    /// Whether `take_notice` would return a notice now.
    pub fn has_notice(&self) -> bool {
        let now = self.clock.now();
        self.lock().notify.has_notice(now)
    }

    /// When a counted notice can be shown: now, or the end of the 30 minutes since the last notice when that is
    /// still ahead. `None` when nothing qualifies. The wiring arms a frame deadline at it, so a notice held back
    /// by the interval is not lost when no further end wakes the UI.
    pub fn notice_ready_at(&self) -> Option<Instant> {
        let now = self.clock.now();
        self.lock().notify.ready_at(now)
    }
}

#[cfg(test)]
#[path = "tests/notify_tests.rs"]
mod notify_tests;
