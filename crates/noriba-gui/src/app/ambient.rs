//! #148: a frame that only a wake asked for (PTY / messaging `WakeFn`), with
//! nothing new in the active terminal and no deadline due, skips Phase B and
//! is drawn on the shared ambient tick instead (spec §2.1, §2.4).
//!
//! The predicate is pure; `App::defer_ambient_frame` is the `render` glue,
//! kept here so `render.rs` stays under the file size guideline.

use std::time::Instant;

use noriba_terminal::FedChange;

use super::App;
use super::frame_deadlines::DeadlineKind;
use super::frame_stats::FrameKind;
use crate::platform::FrameCause;

/// What Phase A took in this frame, split by whether the user is looking at it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FedSummary {
    /// The active terminal changed (local output, an exit, or an active
    /// remote terminal's state / screen).
    pub active: bool,
    /// Any other terminal changed.
    pub background: bool,
}

impl FedSummary {
    /// Record one local session's pump. A cursor show / hide counts as a
    /// change too: outside a key's echo wait it is visible at once.
    pub(crate) fn note_local(&mut self, is_active: bool, change: FedChange) {
        if change != FedChange::Nothing {
            self.note(is_active);
        }
    }

    /// Record a change of the active terminal or of a background one.
    pub(crate) fn note(&mut self, is_active: bool) {
        if is_active {
            self.active = true;
        } else {
            self.background = true;
        }
    }

    /// Both summaries together.
    pub(crate) fn merge(self, other: FedSummary) -> FedSummary {
        FedSummary {
            active: self.active || other.active,
            background: self.background || other.background,
        }
    }
}

/// Whether a frame may skip Phase B and wait for the ambient tick: only a
/// wake asked for it, nothing in the active terminal changed and no deadline
/// is due. Anything else (an OS paint with no cause, an explicit request,
/// active output, a due deadline) draws at once.
pub(crate) fn may_defer_frame(cause: FrameCause, fed: FedSummary, deadline_due: bool) -> bool {
    cause.wake && !cause.explicit && !fed.active && !deadline_due
}

impl App {
    /// `render`, right after the echo-wait skip: take the frame's cause and,
    /// when the frame may be deferred, arm the ambient tick and report `true`
    /// (the caller returns without drawing). The tick is armed on every
    /// deferral, even with no background output, so a Phase A change that
    /// relied on this frame still reaches the screen within one interval.
    pub(super) fn defer_ambient_frame(
        &mut self,
        fed: FedSummary,
        deadline_due: bool,
        now: Instant,
    ) -> bool {
        let cause = self.window().take_frame_cause();
        if !may_defer_frame(cause, fed, deadline_due) {
            return false;
        }
        self.arm_ambient_deadline(DeadlineKind::AmbientOutput, now);
        self.note_frame(FrameKind::SkippedAmbient, now);
        self.window().end_render();
        true
    }

    /// Phase A saw a change that only background terminals show (a backlog,
    /// an attention change, an unread badge): draw it on the next ambient
    /// tick instead of marking the next frame explicit (spec §2.3).
    pub(super) fn request_ambient_frame(&mut self) {
        self.arm_ambient_deadline(DeadlineKind::AmbientOutput, Instant::now());
    }
}
