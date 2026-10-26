//! Background worker integration for profile auto-detection.

use std::sync::mpsc;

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
            self.invalidate();
        } else if disconnected {
            self.state.detecting_profiles = false;
            self.profile_detect_rx = None;
            self.invalidate();
        }
    }

    /// Persists settings to disk via `mark_settings_dirty`.
    pub fn save_settings(&self) {
        self.mark_settings_dirty();
    }
}
