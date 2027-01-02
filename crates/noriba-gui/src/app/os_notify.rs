//! v0.5.2: the App side of OS notifications (spec §2, §6).

use super::App;
use crate::os_notify::{
    CRASH_REPORT_TID, ClickAction, FrameInput, Label, NotificationText, NotifyKey,
    OsNotifyAvailability, hint_for,
};
use crate::state::ids::TerminalId;
use crate::state::modal::ModalForm;
use crate::state::remote::os_icon;

impl App {
    /// Phase A, last step of `run_notification_syncs`: feed the planner and
    /// hand its commands to the platform.
    pub(super) fn sync_os_notifications(&mut self, texts: &[(TerminalId, NotificationText)]) {
        let window_active = self.window_active_for_notify();
        let availability = self.window().os_notify_availability();
        let state = &self.state;
        let label = |tid: TerminalId| {
            // #87: a remote terminal is labelled by its OS, host and name.
            let pid = state.project_of_any(tid)?;
            let name = state.display_name_of_any(tid)?;
            let terminal = match state.remote.get(tid) {
                Some(r) => format!("{} {} · {name}", os_icon(r.os), r.host),
                None => name,
            };
            let project = state.projects.iter().find(|p| p.id == pid)?;
            Some(Label {
                project: project.name.clone(),
                terminal,
                group: pid.into_uuid().to_string(),
            })
        };
        let completions = std::mem::take(&mut self.pending_completions);
        let started = std::mem::take(&mut self.pending_command_starts);
        let input = FrameInput {
            waiting: &state.attention,
            texts,
            completions: &completions,
            started: &started,
            startup_crash: self.pending_startup_crash,
            window_active,
            active_terminal: state.active_terminal,
            enabled: self.settings.notification.os_notifications,
            hide_body: self.settings.notification.os_notifications_hide_body,
            availability,
            label: &label,
        };
        let cmds = self.os_notify.on_frame(&input);
        if self.os_notify.is_posted(CRASH_REPORT_TID) {
            self.pending_startup_crash = false;
        }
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

    /// A click on one of our OS notifications, by key (#357): a terminal's goes to
    /// `on_os_notification_clicked`; a project-scoped one only brings noriba forward and never looks a
    /// terminal up (its id is a project id).
    pub fn on_os_notification_key_clicked(&mut self, key: NotifyKey) {
        match key.click_action() {
            ClickAction::OpenTerminal(tid) => self.on_os_notification_clicked(tid),
            ClickAction::BringForward => self.window().bring_to_front(),
        }
    }

    /// A click on one of our OS notifications (spec §6).
    pub fn on_os_notification_clicked(&mut self, tid: TerminalId) {
        if tid == CRASH_REPORT_TID {
            let reports_dir = crate::crash::default_reports_dir();
            self.window().open_reports_folder(&reports_dir);
            return;
        }
        self.activate_from_outside(tid);
    }

    /// #144: a click from outside the window (an OS notification, a tray
    /// popup row) on terminal `tid`: bring noriba forward, then make `tid`
    /// active unless a modal is open. A terminal that is gone does nothing.
    pub fn activate_from_outside(&mut self, tid: TerminalId) {
        if self.state.project_of_any(tid).is_none() {
            return;
        }
        self.window().bring_to_front();
        // `jump_to_next_waiting` itself does not look at modals (its callers
        // do); a click does not pass them, so check here.
        if !self.state.modal_stack.is_empty() {
            return;
        }
        self.set_active_terminal(tid);
        self.note_user_selected();
        self.invalidate();
    }

    /// The setting was turned off: remove what this instance shows.
    pub fn os_notify_disable(&mut self) {
        if let Some(cmd) = self.os_notify.disable() {
            self.window().apply_os_notifications(vec![cmd]);
        }
    }
}
