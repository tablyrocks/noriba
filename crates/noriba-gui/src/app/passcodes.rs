//! #332: the App side of the passcode store (spec §5.5-§5.7).
//!
//! Every credential store call runs on the `StoreWorker` thread; the UI
//! thread only sends `StoreJob`s here and applies the `StoreOutcome`s the
//! worker queued, once per frame, so a keychain dialog never blocks a frame.
//! No passcode value is formatted into a log line or a notification.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use uuid::Uuid;

use super::App;
use crate::os_notify::{OsNotifyAvailability, OsNotifyCommand, PASSCODE_STORE_TID};
use crate::passcode_store::{FakeStore, StoreError, StoreJob, StoreOutcome, StoreWorker};
use crate::state::project::{PasscodeHome, ProjectPasscode};

/// The notification text when the plain-text passcodes could not be moved.
const MIGRATION_FAILED_BODY: &str = "Couldn't move project passcodes to the OS credential store. They stay in workspace.toml; noriba tries again at the next start.";

impl App {
    /// Send the one boot job: read the passcodes of projects that only have
    /// the marker, move the plain-text ones into the store, then drop store
    /// entries no project owns. Called once at the end of `from_parts`.
    pub(super) fn start_passcode_store(&mut self) {
        let mut load_ids = Vec::new();
        let mut migrate = Vec::new();
        let mut keep = Vec::new();
        for p in &self.state.projects {
            let id = p.id.into_uuid();
            match &p.passcode {
                ProjectPasscode::Loading => {
                    load_ids.push(id);
                    keep.push(id);
                }
                ProjectPasscode::Set { value, home } => {
                    if *home == PasscodeHome::File {
                        migrate.push((id, value.clone()));
                    }
                    keep.push(id);
                }
                ProjectPasscode::None | ProjectPasscode::Unreadable(_) => {}
            }
        }
        self.passcode_store.send(StoreJob::Boot {
            load_ids,
            migrate,
            keep,
        });
    }

    /// Apply every outcome the store worker has finished (non-blocking).
    pub(super) fn sync_passcode_store(&mut self) {
        let mut changed = false;
        while let Some(outcome) = self.passcode_store.try_recv() {
            match outcome {
                StoreOutcome::Loaded(Ok(map)) => changed |= self.apply_loaded(map),
                StoreOutcome::Loaded(Err(e)) => changed |= self.apply_load_failed(e),
                StoreOutcome::Migrated(results) => changed |= self.apply_migrated(results),
                // Task 9 sends Set / Remove; until then nothing waits on them.
                StoreOutcome::Saved { id, .. } => {
                    tracing::debug!(%id, "passcode store: save finished");
                }
                StoreOutcome::Removed { id, .. } => {
                    tracing::debug!(%id, "passcode store: remove finished");
                }
            }
        }
        if changed {
            self.invalidate();
        }
    }

    /// Projects still `Loading` take the stored value, or become `Missing`.
    fn apply_loaded(&mut self, mut map: HashMap<Uuid, String>) -> bool {
        let mut changed = false;
        for p in &mut self.state.projects {
            if p.passcode != ProjectPasscode::Loading {
                continue;
            }
            p.passcode = match map.remove(&p.id.into_uuid()) {
                Some(value) => ProjectPasscode::Set {
                    value,
                    home: PasscodeHome::Store,
                },
                None => ProjectPasscode::Unreadable(StoreError::Missing),
            };
            changed = true;
        }
        changed
    }

    /// A failed load leaves every `Loading` project unreadable. No
    /// notification: a denied dialog is the user's own answer.
    fn apply_load_failed(&mut self, e: StoreError) -> bool {
        tracing::warn!(error = %e.code_text(), "the passcode store could not be read");
        let mut changed = false;
        for p in &mut self.state.projects {
            if p.passcode == ProjectPasscode::Loading {
                p.passcode = ProjectPasscode::Unreadable(e);
                changed = true;
            }
        }
        changed
    }

    /// A migrated project turns `Store` (and is saved without its plain
    /// text); a failed one keeps its plain text and the user is told once.
    fn apply_migrated(&mut self, results: Vec<(Uuid, Result<(), StoreError>)>) -> bool {
        let mut changed = false;
        let mut failed = false;
        for (id, result) in results {
            match result {
                Ok(()) => {
                    let Some(p) = self
                        .state
                        .projects
                        .iter_mut()
                        .find(|p| p.id.into_uuid() == id)
                    else {
                        continue;
                    };
                    // A project that changed meanwhile is left alone.
                    if let ProjectPasscode::Set { home, .. } = &mut p.passcode
                        && *home == PasscodeHome::File
                    {
                        *home = PasscodeHome::Store;
                        changed = true;
                    }
                }
                Err(e) => {
                    failed = true;
                    tracing::warn!(%id, error = %e.code_text(), "passcode migration failed");
                }
            }
        }
        if changed {
            self.mark_dirty();
        }
        if failed {
            self.notify_passcode_store(MIGRATION_FAILED_BODY);
        }
        changed
    }

    /// Say a store problem through the OS notification (log first). Never
    /// carries a project id or a passcode.
    pub(super) fn notify_passcode_store(&mut self, body: &str) {
        tracing::warn!(body, "passcode store problem");
        if self.window().os_notify_availability() != OsNotifyAvailability::Available {
            return;
        }
        self.window()
            .apply_os_notifications(vec![OsNotifyCommand::Post {
                tid: PASSCODE_STORE_TID,
                title: "noriba".to_owned(),
                body: body.to_owned(),
                group: "passcode_store".to_owned(),
            }]);
    }

    /// Test helper: swap in a worker over `store` (the old one is dropped, its
    /// outcomes lost on purpose) and send the boot job from the current
    /// project states.
    #[doc(hidden)]
    pub fn test_use_passcode_store(&mut self, store: FakeStore) {
        self.passcode_store = StoreWorker::spawn(Box::new(store), self.passcode_wake());
        self.start_passcode_store();
    }

    /// Test helper: wait (at most 2 s) for the worker to finish every job,
    /// then apply its outcomes.
    #[doc(hidden)]
    pub fn test_drain_passcode_store(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while !self.passcode_store.is_idle() {
            assert!(
                Instant::now() < deadline,
                "the passcode store worker did not go idle within 2 s"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        self.sync_passcode_store();
    }

    /// The wake closure a new worker uses: the App's, or a no-op in tests.
    fn passcode_wake(&self) -> noriba_pty::WakeFn {
        self.wake_fn
            .clone()
            .unwrap_or_else(|| std::sync::Arc::new(|| {}))
    }
}
