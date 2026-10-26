//! Background worker integration for profile auto-detection.

use std::sync::mpsc;

use crate::state::modal::ModalForm;

use super::App;

impl App {
    /// Triggers background profile auto-detection.
    ///
    /// If detection is already in progress, this is a no-op.
    /// When triggered, sets `detecting_profiles = true`, spawns a background thread
    /// running probe detection, sends the results through an mpsc channel, and notifies
    /// the UI via `wake_fn`.
    pub fn trigger_profile_detection(&mut self, is_redetect: bool) {
        if self.state.detecting_profiles {
            return;
        }

        tracing::info!(is_redetect, "triggering background profile auto-detection");
        self.state.detecting_profiles = true;
        self.sync_open_shell_picker(true);

        let (tx, rx) = mpsc::channel();
        self.profile_detect_rx = Some(rx);

        let wake = self.wake_fn.clone();

        std::thread::spawn(move || {
            let profiles = crate::detect::detect_profiles();
            let _ = tx.send(profiles);
            if let Some(wake_fn) = wake {
                wake_fn();
            }
        });
    }

    /// Drains any detected profiles sent by the background worker.
    ///
    /// If profiles have arrived, updates `settings.profiles` by merging them with existing profiles,
    /// marks settings dirty, resets `detecting_profiles = false`, and requests an invalidation / repaint.
    pub fn drain_profile_detection(&mut self) {
        let Some(rx) = self.profile_detect_rx.as_ref() else {
            return;
        };

        let mut received = None;
        let mut disconnected = false;

        loop {
            match rx.try_recv() {
                Ok(profiles) => received = Some(profiles),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }

        if let Some(detected) = received {
            self.state.detecting_profiles = false;
            self.profile_detect_rx = None;
            let merged = crate::detect::merge_detected_profiles(&self.settings.profiles, detected);
            self.settings.profiles = merged;
            self.save_settings();
            self.sync_open_shell_picker(false);
            self.invalidate();
        } else if disconnected {
            self.state.detecting_profiles = false;
            self.profile_detect_rx = None;
            self.sync_open_shell_picker(false);
            self.invalidate();
        }
    }

    /// Bring an open ShellPicker in step with detection (spec §3 #7, §6.2):
    /// it shows the current `settings.profiles` and `detecting`. A list
    /// whose length changed also changes the modal's size, so its native
    /// surface is re-declared (`replace_top_modal_surface`) and focus moves
    /// to the first row (the old ordinal named a row of a different list);
    /// otherwise focus is kept. A no-op when the top modal is not the picker.
    fn sync_open_shell_picker(&mut self, detecting: bool) {
        let profiles = self.settings.profiles.clone();
        let Some(top) = self.state.modal_stack.last_mut() else {
            return;
        };
        let ModalForm::ShellPicker {
            profiles: shown,
            detecting: shown_detecting,
            ..
        } = &mut top.form
        else {
            return;
        };
        let resized = shown.len() != profiles.len();
        *shown = profiles;
        *shown_detecting = detecting;
        if resized || top.focused_ordinal >= top.focusable_count() {
            top.focused_ordinal = 0;
        }
        let focus = top.focused_widget_id();
        if resized {
            self.replace_top_modal_surface();
        }
        self.set_focused_widget(focus);
    }

    /// Persists settings to disk via `mark_settings_dirty`.
    pub fn save_settings(&self) {
        self.mark_settings_dirty();
    }
}
