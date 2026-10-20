//! v0.5.2: the App side of OS notifications (spec §2, §6).

use super::App;
use crate::os_notify::{FrameInput, Label, NotificationText, OsNotifyAvailability, hint_for};
use crate::state::ids::TerminalId;
use crate::state::modal::ModalForm;

impl App {
    /// Phase A, last step of `run_notification_syncs`: feed the planner and
    /// hand its commands to the platform.
    pub(super) fn sync_os_notifications(&mut self, texts: &[(TerminalId, NotificationText)]) {
        let window_active = self.window_active_for_notify();
        let availability = self.window().os_notify_availability();
        let state = &self.state;
        let label = |tid: TerminalId| {
            // #87: a remote terminal is labelled by its name and host.
            let (pid, terminal) = match state.find_terminal(tid) {
                Some(spec) => (state.find_project_of(tid)?, spec.display_name()),
                None => state
                    .remote
                    .get(tid)
                    .map(|r| (r.project, format!("{} ({})", r.name, r.host)))?,
            };
            let project = state.projects.iter().find(|p| p.id == pid)?;
            Some(Label {
                project: project.name.clone(),
                terminal,
                group: pid.into_uuid().to_string(),
            })
        };
        let input = FrameInput {
            waiting: &state.attention,
            texts,
            window_active,
            active_terminal: state.active_terminal,
            enabled: self.settings.notification.os_notifications,
            hide_body: self.settings.notification.os_notifications_hide_body,
            availability,
            label: &label,
        };
        let cmds = self.os_notify.on_frame(&input);
        if !cmds.is_empty() {
            self.window().apply_os_notifications(cmds);
        }
        self.sync_os_notify_hint(availability);
    }

    /// Keep an open Terminal Settings hint in step with `availability`
    /// (the user may answer the macOS prompt or change Windows Settings
    /// while it is open).
    fn sync_os_notify_hint(&mut self, availability: OsNotifyAvailability) {
        let hint = hint_for(availability);
        let mut changed = false;
        for modal in &mut self.state.modal_stack {
            if let ModalForm::TerminalSettings(state) = &mut modal.form
                && state.os_notify_hint != hint
            {
                state.os_notify_hint = hint;
                changed = true;
            }
        }
        if changed {
            self.invalidate();
        }
    }

    /// A click on one of our OS notifications (spec §6).
    pub fn on_os_notification_clicked(&mut self, tid: TerminalId) {
        if self.state.find_terminal(tid).is_none() {
            return;
        }
        self.window().bring_to_front();
        // `jump_to_next_waiting` itself does not look at modals (its callers
        // do); a click does not pass them, so check here.
        if !self.state.modal_stack.is_empty() {
            return;
        }
        if let Some(pid) = self.state.find_project_of(tid) {
            self.state.expanded_projects.insert(pid);
        }
        self.set_active_terminal(tid);
        self.invalidate();
    }

    /// The setting was turned off: remove what this instance shows.
    pub fn os_notify_disable(&mut self) {
        if let Some(cmd) = self.os_notify.disable() {
            self.window().apply_os_notifications(vec![cmd]);
        }
    }
}
