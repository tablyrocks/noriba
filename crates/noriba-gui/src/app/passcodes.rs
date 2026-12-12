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
use crate::os_notify::{NotifyKey, OsNotifyAvailability, OsNotifyCommand, PASSCODE_STORE_TID};
use crate::passcode_store::{FakeStore, StoreError, StoreJob, StoreOutcome, StoreWorker};
use crate::state::ids::ProjectId;
use crate::state::project::{PasscodeHome, ProjectPasscode};

/// The notification text when the plain-text passcodes could not be moved.
pub(super) const MIGRATION_FAILED_BODY: &str = "Couldn't move project passcodes to the OS credential store. They stay in workspace.toml; noriba tries again at the next start.";

/// The notification text when a typed passcode could not be written.
pub(crate) const SAVE_FAILED_BODY: &str = "Couldn't save the passcode of a project to the OS credential store; it is used until noriba quits, and the previous passcode may come back after a restart. Enter it again in the project settings.";

/// The notification text when a store entry could not be removed.
pub(super) const REMOVE_FAILED_BODY: &str =
    "Couldn't remove a project passcode from the OS credential store.";

impl App {
    /// Send the one boot job: read the passcodes of projects that only have
    /// the marker and move the plain-text ones into the store. It never
    /// deletes a store entry: a workspace that failed to load starts from
    /// defaults, and the entries must survive that. Called once at the end
    /// of `from_parts`.
    pub(super) fn start_passcode_store(&mut self) {
        let mut load_ids = Vec::new();
        let mut migrate = Vec::new();
        for p in &self.state.projects {
            let id = p.id.into_uuid();
            match &p.passcode {
                ProjectPasscode::Loading => {
                    load_ids.push(id);
                }
                ProjectPasscode::Set { value, home } => {
                    if *home == PasscodeHome::File {
                        migrate.push((id, value.clone()));
                    }
                }
                ProjectPasscode::None | ProjectPasscode::Unreadable(_) => {}
            }
        }
        self.passcode_store
            .send(StoreJob::Boot { load_ids, migrate });
    }

    /// Apply every outcome the store worker has finished (non-blocking).
    pub(super) fn sync_passcode_store(&mut self) {
        let mut changed = false;
        while let Some(outcome) = self.passcode_store.try_recv() {
            match outcome {
                StoreOutcome::Loaded(Ok(map)) => changed |= self.apply_loaded(map),
                StoreOutcome::Loaded(Err(e)) => changed |= self.apply_load_failed(e),
                StoreOutcome::Migrated(results) => changed |= self.apply_migrated(results),
                other @ (StoreOutcome::Saved { .. } | StoreOutcome::Removed { .. }) => {
                    changed |= self.apply_store_outcome(other);
                }
            }
        }
        if changed {
            self.invalidate();
        }
    }

    /// The project a store answer is for, only when it still exists and the
    /// answer is the newest job of that project (#332 D4: an older answer is
    /// ignored).
    fn current_passcode_project(&mut self, id: Uuid, seq: u64) -> Option<&mut ProjectPasscode> {
        let p = self
            .state
            .projects
            .iter_mut()
            .find(|p| p.id.into_uuid() == id)?;
        (self.passcode_seq.get(&p.id) == Some(&seq)).then_some(&mut p.passcode)
    }

    /// Apply a `Saved` / `Removed` outcome; true when the screen changed.
    fn apply_store_outcome(&mut self, outcome: StoreOutcome) -> bool {
        match outcome {
            StoreOutcome::Saved { id, seq, result } => {
                let Some(state) = self.current_passcode_project(id, seq) else {
                    return false;
                };
                let ProjectPasscode::Set { home, .. } = state else {
                    return false;
                };
                if *home != PasscodeHome::Pending {
                    return false;
                }
                match result {
                    Ok(()) => {
                        *home = PasscodeHome::Store;
                    }
                    Err(e) => {
                        *home = PasscodeHome::SessionOnly;
                        tracing::warn!(%id, error = %e.code_text(), "passcode save failed");
                        self.notify_passcode_store(SAVE_FAILED_BODY);
                    }
                }
                self.mark_dirty();
                true
            }
            StoreOutcome::Removed { id, seq, result } => {
                // A deleted project has no entry any more: its failure still counts.
                let exists = self.state.projects.iter().any(|p| p.id.into_uuid() == id);
                if exists && self.current_passcode_project(id, seq).is_none() {
                    return false;
                }
                if let Err(e) = result {
                    tracing::warn!(%id, error = %e.code_text(), "passcode remove failed");
                    self.notify_passcode_store(REMOVE_FAILED_BODY);
                }
                false
            }
            _ => false,
        }
    }

    /// The Project dialog saved `new` (already trimmed; `None` clears). A
    /// `Set` is written through the store, a clear removes the entry only
    /// when the project had a passcode: on macOS a remove on a table that
    /// was never read re-reads it and shows the keychain dialog.
    pub(crate) fn save_passcode(&mut self, pid: ProjectId, new: Option<String>) {
        let Some(p) = self.state.projects.iter_mut().find(|p| p.id == pid) else {
            return;
        };
        let had_passcode = p.passcode != ProjectPasscode::None;
        let job = match new {
            Some(value) => {
                p.passcode = ProjectPasscode::Set {
                    value: value.clone(),
                    home: PasscodeHome::Pending,
                };
                Some((true, value))
            }
            None => {
                p.passcode = ProjectPasscode::None;
                had_passcode.then(|| (false, String::new()))
            }
        };
        if let Some((is_set, passcode)) = job {
            let seq = self.passcode_seq.entry(pid).or_insert(0);
            *seq += 1;
            let seq = *seq;
            let id = pid.into_uuid();
            self.passcode_store.send(if is_set {
                StoreJob::Set { id, seq, passcode }
            } else {
                StoreJob::Remove { id, seq }
            });
        }
        self.mark_dirty();
    }

    /// A project is being deleted: drop its store entry (only when it had a
    /// passcode) and its job counter. Call before it leaves `state.projects`.
    pub(crate) fn forget_passcode(&mut self, pid: ProjectId) {
        let had_passcode = self
            .state
            .projects
            .iter()
            .find(|p| p.id == pid)
            .is_some_and(|p| p.passcode != ProjectPasscode::None);
        if had_passcode {
            let seq = self.passcode_seq.entry(pid).or_insert(0);
            *seq += 1;
            let seq = *seq;
            self.passcode_store.send(StoreJob::Remove {
                id: pid.into_uuid(),
                seq,
            });
        }
        self.passcode_seq.remove(&pid);
    }

    /// Test helper: apply one hand-made outcome as if the worker sent it.
    #[doc(hidden)]
    pub fn test_apply_store_outcome(&mut self, outcome: StoreOutcome) {
        if self.apply_store_outcome(outcome) {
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
                key: NotifyKey::Terminal(PASSCODE_STORE_TID),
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
    /// without applying its outcomes.
    #[doc(hidden)]
    pub fn test_wait_passcode_store_idle(&self) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while !self.passcode_store.is_idle() {
            assert!(
                Instant::now() < deadline,
                "the passcode store worker did not go idle within 2 s"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Test helper: wait (at most 2 s) for the worker to finish every job,
    /// then apply its outcomes.
    #[doc(hidden)]
    pub fn test_drain_passcode_store(&mut self) {
        self.test_wait_passcode_store_idle();
        self.sync_passcode_store();
    }

    /// The wake closure a new worker uses: the App's, or a no-op in tests.
    fn passcode_wake(&self) -> noriba_pty::WakeFn {
        self.wake_fn
            .clone()
            .unwrap_or_else(|| std::sync::Arc::new(|| {}))
    }
}
