//! #357: the notice for a stored passcode that fails the passcode policy (spec 5.8 "すでに保存されている、決まりに合わない
//! パスコード").
//!
//! Such a project runs no messaging (`ensure_messaging_host` refuses it and ends a running epoch) while its passcode
//! stays in the OS store; the user is told once per project and app run, in Phase A on the UI thread, under
//! `NotifyKey::PasscodePolicy(project)`, when OS notifications are on and the OS will show them. A notice that cannot
//! be shown is dropped, not kept for later. A project whose name collides is told about the collision only (its
//! reason comes first, `no_host_reason_of`); the passcode notice follows once the collision is gone and the passcode
//! still fails, because each reason is taken once per project (`PolicyNotice`).

use std::collections::HashSet;

use super::App;
use super::messaging::passcode_fails_policy;
use crate::os_notify::policy::stored_passcode_command;
use crate::os_notify::{OsNotifyCommand, can_post};
use crate::state::ids::ProjectId;

/// Why a project is told its messaging is off: each reason is told once per project and app run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum PolicyNotice {
    /// Its name matches another project's once case and Unicode forms are ignored.
    NameCollision,
    /// Its stored passcode fails the passcode policy.
    StoredPasscode,
}

impl App {
    /// Phase A: post the not-yet-told stored-passcode notices, once per project and run, with the colliding projects
    /// computed once by the caller. A project is told only when OS notifications are on and the OS will show them;
    /// otherwise its notice is dropped, not kept for later.
    pub(crate) fn sync_stored_passcode_notices_in(&mut self, colliding: &HashSet<ProjectId>) {
        let weak: Vec<(ProjectId, String)> = self
            .state
            .projects
            .iter()
            .filter(|p| !colliding.contains(&p.id))
            .filter(|p| {
                p.passcode
                    .as_set()
                    .is_some_and(|passcode| passcode_fails_policy(passcode, &p.name))
            })
            .map(|p| (p.id, p.name.clone()))
            .collect();
        if weak.is_empty() {
            return;
        }
        let post = can_post(
            self.settings.notification.os_notifications,
            self.window().os_notify_availability(),
        );
        let mut cmds: Vec<OsNotifyCommand> = Vec::new();
        for (pid, name) in weak {
            if self
                .policy_notified
                .insert((pid, PolicyNotice::StoredPasscode))
                && post
            {
                cmds.push(stored_passcode_command(pid, &name));
            }
        }
        if !cmds.is_empty() {
            self.window().apply_os_notifications(cmds);
        }
    }
}
