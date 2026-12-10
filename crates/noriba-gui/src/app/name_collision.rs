//! #357: the notice for projects whose name collides with another project's (spec 5.8 "プロジェクト名の重なり").
//!
//! Such projects run no messaging (`ensure_messaging_host` refuses them and ends a running epoch); the user is told
//! once per project and app run, in Phase A on the UI thread, under `NotifyKey::PasscodePolicy(project)`, when OS
//! notifications are on and the OS will show them. A notice that cannot be shown is dropped, not kept for later,
//! like the mismatch notice. Renaming one of the projects ends the collision; nothing here restores messaging, the
//! next Phase A starts it through the epoch path.

use std::collections::HashSet;

use super::App;
use super::passcode_policy_notice::PolicyNotice;
use crate::os_notify::policy::name_collision_command;
use crate::os_notify::{OsNotifyCommand, can_post};
use crate::state::ids::ProjectId;

impl App {
    /// Phase A: post the not-yet-told collision notices, once per project and run.
    /// Test entry point of [`Self::sync_name_collision_notices_in`], which Phase A calls.
    #[cfg(test)]
    pub(crate) fn sync_name_collision_notices(&mut self) {
        let colliding = self.state.colliding_project_ids();
        self.sync_name_collision_notices_in(&colliding);
    }

    /// Phase A: post the not-yet-told collision notices, once per project and run, with the colliding projects
    /// computed once by the caller. A project is told only when OS notifications are on and the OS will show them;
    /// otherwise its notice is dropped, not kept for later.
    pub(crate) fn sync_name_collision_notices_in(&mut self, colliding: &HashSet<ProjectId>) {
        if colliding.is_empty() {
            return;
        }
        let post = can_post(
            self.settings.notification.os_notifications,
            self.window().os_notify_availability(),
        );
        let mut cmds: Vec<OsNotifyCommand> = Vec::new();
        for project in &self.state.projects {
            if colliding.contains(&project.id)
                && self
                    .policy_notified
                    .insert((project.id, PolicyNotice::NameCollision))
                && post
            {
                cmds.push(name_collision_command(project.id, &project.name));
            }
        }
        if !cmds.is_empty() {
            self.window().apply_os_notifications(cmds);
        }
    }
}
