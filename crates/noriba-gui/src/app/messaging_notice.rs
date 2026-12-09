//! #357: the project mismatch notice, posted from Phase A (spec 5.7 "通知").
//!
//! Background threads only count failed authentications in the project's guard and wake the UI (`on_*_end`
//! returns `true` when a notice became due). Everything that touches the OS happens here, on the UI thread: a
//! notice that is due is taken, posted under `NotifyKey::PasscodeMismatch(project)` when OS notifications are
//! on and the OS will show them, and simply dropped otherwise (the 30 minute interval still applies, so no stale
//! notice is posted later). A notice the interval holds back arms a `DeadlineKind::MessagingNotice` frame
//! deadline at the moment it is due.

use std::time::Instant;

use super::App;
use super::frame_deadlines::DeadlineKind;
use crate::messaging::guard::ProjectGuard;
use crate::os_notify::mismatch::mismatch_command;
use crate::os_notify::{OsNotifyCommand, can_post};
use crate::state::ids::ProjectId;

/// What one Phase A does with the notices of `projects` (id, name, guard): the commands to post, and the
/// earliest moment a held-back notice becomes due. A notice is always taken, so a guard whose notice cannot be
/// shown (`post` false) or whose project is gone has nothing left to show later.
pub(super) fn plan_notices<'a>(
    projects: impl Iterator<Item = (ProjectId, Option<&'a str>, &'a ProjectGuard)>,
    post: bool,
) -> (Vec<OsNotifyCommand>, Option<Instant>) {
    let mut cmds = Vec::new();
    let mut next: Option<Instant> = None;
    for (pid, name, guard) in projects {
        if guard.has_notice()
            && let Some(notice) = guard.take_notice()
            && let (true, Some(name)) = (post, name)
        {
            cmds.push(mismatch_command(pid, name, &notice));
        }
        if let Some(at) = guard.notice_ready_at() {
            next = Some(next.map_or(at, |n| n.min(at)));
        }
    }
    (cmds, next)
}

impl App {
    /// Phase A: post, or drop, the mismatch notice of every project guard that has one due, and keep the
    /// deadline of the next held-back one armed.
    pub(crate) fn sync_messaging_notices(&mut self, now: Instant) {
        if self.messaging_nets.is_empty() {
            self.frame_deadlines.disarm(DeadlineKind::MessagingNotice);
            return;
        }
        let post = can_post(
            self.settings.notification.os_notifications,
            self.window().os_notify_availability(),
        );
        let projects = &self.state.projects;
        let (cmds, next) = plan_notices(
            self.messaging_nets.iter().map(|(pid, net)| {
                let name = projects
                    .iter()
                    .find(|p| p.id == *pid)
                    .map(|p| p.name.as_str());
                (*pid, name, &net.guard)
            }),
            post,
        );
        if !cmds.is_empty() {
            self.window().apply_os_notifications(cmds);
        }
        self.frame_deadlines.disarm(DeadlineKind::MessagingNotice);
        // The deadline itself is asked for, not the earliest: a past deadline of another kind may stay armed
        // while the window is hidden, and asking for that one would spin Phase A.
        if let Some(at) = next
            && self
                .frame_deadlines
                .arm(DeadlineKind::MessagingNotice, at, now)
                .is_some()
        {
            self.window().request_frame_at(at);
        }
    }
}

#[cfg(test)]
#[path = "messaging_notice_tests.rs"]
mod tests;
