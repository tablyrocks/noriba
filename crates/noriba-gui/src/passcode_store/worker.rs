//! #332: runs every `PasscodeStore` call on one background thread.
//!
//! A credential store call can block (the macOS keychain shows a dialog), so
//! the UI thread only queues a `StoreJob` and later polls `try_recv` for the
//! `StoreOutcome`. Jobs run one at a time in send order. The worker wakes the
//! UI after each outcome. No passcode is ever logged or printed.

use std::cell::Cell;
use std::collections::HashMap;
use std::fmt;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use noriba_pty::WakeFn;
use uuid::Uuid;

use super::{PasscodeStore, StoreError};

/// One unit of work for the store thread.
pub enum StoreJob {
    /// Boot: load `load_ids` (skipped when empty), then migrate. Nothing is ever deleted at boot (a store entry
    /// with no project stays until its project is deleted through `Remove`).
    Boot {
        load_ids: Vec<Uuid>,
        migrate: Vec<(Uuid, String)>,
    },
    Set {
        id: Uuid,
        seq: u64,
        passcode: String,
    },
    Remove {
        id: Uuid,
        seq: u64,
    },
}

// Written by hand: a derived `Debug` would print passcodes.
impl fmt::Debug for StoreJob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreJob::Boot { load_ids, migrate } => write!(
                f,
                "Boot {{ load_ids: {}, migrate: {} }}",
                load_ids.len(),
                migrate.len()
            ),
            StoreJob::Set { id, seq, .. } => {
                write!(f, "Set {{ id: {id}, seq: {seq}, passcode: <redacted> }}")
            }
            StoreJob::Remove { id, seq } => write!(f, "Remove {{ id: {id}, seq: {seq} }}"),
        }
    }
}

/// What a finished job reports back to the UI thread.
#[derive(Clone, PartialEq, Eq)]
pub enum StoreOutcome {
    Loaded(Result<HashMap<Uuid, String>, StoreError>),
    Migrated(Vec<(Uuid, Result<(), StoreError>)>),
    Saved {
        id: Uuid,
        seq: u64,
        result: Result<(), StoreError>,
    },
    Removed {
        id: Uuid,
        seq: u64,
        result: Result<(), StoreError>,
    },
}

// Written by hand: `Loaded(Ok(..))` holds passcodes.
impl fmt::Debug for StoreOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreOutcome::Loaded(Ok(map)) => write!(f, "Loaded(Ok({} entries))", map.len()),
            StoreOutcome::Loaded(Err(e)) => write!(f, "Loaded(Err({e:?}))"),
            StoreOutcome::Migrated(results) => {
                write!(f, "Migrated(")?;
                f.debug_list()
                    .entries(results.iter().map(|(id, r)| (id, r)))
                    .finish()?;
                write!(f, ")")
            }
            StoreOutcome::Saved { id, seq, result } => {
                write!(f, "Saved {{ id: {id}, seq: {seq}, result: {result:?} }}")
            }
            StoreOutcome::Removed { id, seq, result } => {
                write!(f, "Removed {{ id: {id}, seq: {seq}, result: {result:?} }}")
            }
        }
    }
}

/// Handle to the store thread. Dropping it never joins: the UI thread must
/// never wait on a keychain dialog; the thread ends once its queue closes.
pub struct StoreWorker {
    /// `None` when the thread could not be spawned.
    jobs: Option<Sender<StoreJob>>,
    out_tx: Sender<StoreOutcome>,
    rx: Receiver<StoreOutcome>,
    wake: WakeFn,
    /// Jobs sent whose last outcome has not been sent yet.
    pending: Arc<AtomicUsize>,
}

impl StoreWorker {
    /// Spawn thread "noriba-passcode-store"; call `wake` after every outcome is sent.
    pub fn spawn(store: Box<dyn PasscodeStore>, wake: WakeFn) -> Self {
        let (job_tx, job_rx) = channel::<StoreJob>();
        let (out_tx, rx) = channel::<StoreOutcome>();
        let pending = Arc::new(AtomicUsize::new(0));
        let spawned = std::thread::Builder::new()
            .name("noriba-passcode-store".into())
            .spawn({
                let out_tx = out_tx.clone();
                let wake = wake.clone();
                let pending = pending.clone();
                move || {
                    let mut store = store;
                    // Set once a store call panicked: the store is not used
                    // again, but every later job is still answered (with a
                    // failure), so no project stays pending forever.
                    //
                    // Where this applies: in the shipped app the crash panic
                    // hook (crash/panic_hook.rs) runs first, logs the payload,
                    // writes the crash report and ends the process, so a store
                    // panic never reaches this catch. It matters only for a
                    // hook-less run (tests) or a future hook that lets the
                    // thread unwind: defence in depth, not the app's behaviour.
                    let mut broken = false;
                    while let Ok(job) = job_rx.recv() {
                        let shape = redacted(&job);
                        // What this job already answered, by kind.
                        let loaded: Cell<Option<bool>> = Cell::new(None);
                        let migrated = Cell::new(false);
                        let answered = Cell::new(false);
                        let mut emit = |o: StoreOutcome| {
                            answered.set(true);
                            match &o {
                                StoreOutcome::Loaded(r) => loaded.set(Some(r.is_ok())),
                                StoreOutcome::Migrated(_) => migrated.set(true),
                                _ => {}
                            }
                            let _ = out_tx.send(o);
                            wake();
                        };
                        if broken {
                            failed_outcomes(&shape).into_iter().for_each(&mut emit);
                        } else if std::panic::catch_unwind(AssertUnwindSafe(|| {
                            run_job(store.as_mut(), job, &mut emit);
                        }))
                        .is_err()
                        {
                            // Do not log the payload at this site (it could
                            // carry a value); see above for the hook.
                            tracing::warn!("the passcode store panicked; its jobs now fail");
                            broken = true;
                            unanswered_after_panic(
                                &shape,
                                loaded.get(),
                                migrated.get(),
                                answered.get(),
                            )
                            .into_iter()
                            .for_each(&mut emit);
                        }
                        pending.fetch_sub(1, Ordering::SeqCst);
                    }
                }
            });
        let jobs = match spawned {
            Ok(_) => Some(job_tx),
            Err(e) => {
                tracing::warn!("cannot start the passcode store thread: {e}");
                None
            }
        };
        Self {
            jobs,
            out_tx,
            rx,
            wake,
            pending,
        }
    }

    /// Queue a job; a dead worker is logged (no values) and never panics.
    pub fn send(&self, job: StoreJob) {
        let Some(jobs) = &self.jobs else {
            // No thread: answer every job with a failure so callers still settle.
            for outcome in failed_outcomes(&job) {
                let _ = self.out_tx.send(outcome);
                (self.wake)();
            }
            return;
        };
        self.pending.fetch_add(1, Ordering::SeqCst);
        if let Err(e) = jobs.send(job) {
            self.pending.fetch_sub(1, Ordering::SeqCst);
            tracing::warn!("the passcode store thread is gone, failed {:?}", e.0);
            // Answer like the no-thread path so the caller still settles.
            for outcome in failed_outcomes(&e.0) {
                let _ = self.out_tx.send(outcome);
                (self.wake)();
            }
        }
    }

    /// True when every job that was sent has finished (all its outcomes
    /// sent). Always true for a worker without a thread.
    pub fn is_idle(&self) -> bool {
        self.pending.load(Ordering::SeqCst) == 0
    }

    /// One finished outcome, if any (non-blocking).
    pub fn try_recv(&self) -> Option<StoreOutcome> {
        self.rx.try_recv().ok()
    }
}

/// Run one job against the store, handing each outcome to `emit`.
fn run_job(store: &mut dyn PasscodeStore, job: StoreJob, emit: &mut dyn FnMut(StoreOutcome)) {
    match job {
        StoreJob::Boot { load_ids, migrate } => {
            if !load_ids.is_empty() {
                let loaded = store.load(&load_ids);
                let failed = loaded.is_err();
                emit(StoreOutcome::Loaded(loaded));
                if failed {
                    // A failed or denied load means no write this start.
                    return;
                }
            }
            if !migrate.is_empty() {
                // One Deny ends the migration: asking again for each project
                // would show the user one keychain dialog per project.
                let mut denied = false;
                let results = migrate
                    .into_iter()
                    .map(|(id, pass)| {
                        if denied {
                            return (id, Err(StoreError::Denied));
                        }
                        let result = store.set(id, &pass);
                        denied = result == Err(StoreError::Denied);
                        (id, result)
                    })
                    .collect();
                emit(StoreOutcome::Migrated(results));
            }
        }
        StoreJob::Set { id, seq, passcode } => {
            let result = store.set(id, &passcode);
            emit(StoreOutcome::Saved { id, seq, result });
        }
        StoreJob::Remove { id, seq } => {
            let result = store.remove(id);
            emit(StoreOutcome::Removed { id, seq, result });
        }
    }
}

/// `job` without its passcodes, kept to answer it after a store panic.
fn redacted(job: &StoreJob) -> StoreJob {
    match job {
        StoreJob::Boot { load_ids, migrate } => StoreJob::Boot {
            load_ids: load_ids.clone(),
            migrate: migrate.iter().map(|(id, _)| (*id, String::new())).collect(),
        },
        StoreJob::Set { id, seq, .. } => StoreJob::Set {
            id: *id,
            seq: *seq,
            passcode: String::new(),
        },
        StoreJob::Remove { id, seq } => StoreJob::Remove { id: *id, seq: *seq },
    }
}

/// What a job that panicked half way still owes its caller, by kind: a Boot
/// whose load never answered owes a failed `Loaded` (no migration follows a
/// failed load); one whose load succeeded owes a `Migrated` with every id
/// failed; one that already answered everything owes nothing. A `Set` /
/// `Remove` answers once, at the end, so it owes its failure.
fn unanswered_after_panic(
    shape: &StoreJob,
    loaded: Option<bool>,
    migrated: bool,
    answered: bool,
) -> Vec<StoreOutcome> {
    match shape {
        StoreJob::Boot { load_ids, migrate } => match loaded {
            None if !load_ids.is_empty() => vec![StoreOutcome::Loaded(Err(StoreError::Os(-1)))],
            Some(false) => Vec::new(),
            _ if !migrate.is_empty() && !migrated => vec![StoreOutcome::Migrated(
                migrate
                    .iter()
                    .map(|(id, _)| (*id, Err(StoreError::Os(-1))))
                    .collect(),
            )],
            _ => Vec::new(),
        },
        _ if answered => Vec::new(),
        _ => failed_outcomes(shape),
    }
}

/// The failure answer for `job`, used when no store call can run (no thread,
/// a dead thread, or a store that panicked). Holds no passcode.
fn failed_outcomes(job: &StoreJob) -> Vec<StoreOutcome> {
    let err = StoreError::Os(-1);
    match job {
        StoreJob::Boot { load_ids, migrate } => {
            let mut out = Vec::new();
            if !load_ids.is_empty() {
                out.push(StoreOutcome::Loaded(Err(err)));
            } else if !migrate.is_empty() {
                out.push(StoreOutcome::Migrated(
                    migrate.iter().map(|(id, _)| (*id, Err(err))).collect(),
                ));
            }
            out
        }
        StoreJob::Set { id, seq, .. } => vec![StoreOutcome::Saved {
            id: *id,
            seq: *seq,
            result: Err(err),
        }],
        StoreJob::Remove { id, seq } => vec![StoreOutcome::Removed {
            id: *id,
            seq: *seq,
            result: Err(err),
        }],
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use super::*;
    use crate::passcode_store::{FakeCall, FakeStore};

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn counting_wake() -> (WakeFn, Arc<AtomicUsize>) {
        let n = Arc::new(AtomicUsize::new(0));
        let n2 = n.clone();
        let wake: WakeFn = Arc::new(move || {
            n2.fetch_add(1, Ordering::SeqCst);
        });
        (wake, n)
    }

    fn recv(w: &StoreWorker) -> StoreOutcome {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(o) = w.try_recv() {
                return o;
            }
            assert!(Instant::now() < deadline, "no outcome within 2 s");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Wait until the store has seen `n` calls (for jobs that send no outcome).
    fn wait_calls(store: &FakeStore, n: usize) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while store.calls().len() < n {
            assert!(Instant::now() < deadline, "store calls did not arrive");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn boot_loads_then_migrates_in_order() {
        let store = FakeStore::new().with_entry(id(1), "old");
        let (wake, wakes) = counting_wake();
        let w = StoreWorker::spawn(Box::new(store.clone()), wake);
        w.send(StoreJob::Boot {
            load_ids: vec![id(1)],
            migrate: vec![(id(2), "a".into()), (id(3), "b".into())],
        });
        let first = recv(&w);
        assert!(matches!(first, StoreOutcome::Loaded(Ok(ref m)) if m.len() == 1));
        let second = recv(&w);
        match second {
            StoreOutcome::Migrated(r) => {
                assert_eq!(r, vec![(id(2), Ok(())), (id(3), Ok(()))]);
            }
            other => panic!("expected Migrated, got {other:?}"),
        }
        wait_calls(&store, 3);
        assert_eq!(
            store.calls(),
            vec![
                FakeCall::Load(1),
                FakeCall::Set(id(2)),
                FakeCall::Set(id(3))
            ]
        );
        assert!(wakes.load(Ordering::SeqCst) >= 2);
    }

    #[test]
    fn boot_with_failed_load_skips_migration() {
        let store = FakeStore::new();
        store.fail_next_load(StoreError::Denied);
        let (wake, _) = counting_wake();
        let w = StoreWorker::spawn(Box::new(store.clone()), wake);
        w.send(StoreJob::Boot {
            load_ids: vec![id(1)],
            migrate: vec![(id(2), "a".into())],
        });
        assert_eq!(recv(&w), StoreOutcome::Loaded(Err(StoreError::Denied)));
        // A later job proves the Boot is finished before we read the calls.
        w.send(StoreJob::Remove { id: id(9), seq: 1 });
        assert!(matches!(recv(&w), StoreOutcome::Removed { .. }));
        assert_eq!(
            store.calls(),
            vec![FakeCall::Load(1), FakeCall::Remove(id(9))]
        );
    }

    #[test]
    fn a_denied_migration_write_stops_the_boot_and_fails_every_remaining_id() {
        let store = FakeStore::new();
        // The fake records only writes that went through, so the first write
        // being refused leaves no call; a second attempt would show as a Set.
        store.fail_next_write(StoreError::Denied);
        let (wake, _) = counting_wake();
        let w = StoreWorker::spawn(Box::new(store.clone()), wake);
        w.send(StoreJob::Boot {
            load_ids: vec![],
            migrate: vec![
                (id(1), "a".into()),
                (id(2), "b".into()),
                (id(3), "c".into()),
            ],
        });
        assert_eq!(
            recv(&w),
            StoreOutcome::Migrated(vec![
                (id(1), Err(StoreError::Denied)),
                (id(2), Err(StoreError::Denied)),
                (id(3), Err(StoreError::Denied)),
            ])
        );
        assert!(store.calls().is_empty(), "{:?}", store.calls());
        assert!(store.entries().is_empty());
    }

    #[test]
    fn a_non_denied_migration_error_keeps_the_per_id_behaviour() {
        let store = FakeStore::new();
        store.fail_next_write(StoreError::Os(5));
        let (wake, _) = counting_wake();
        let w = StoreWorker::spawn(Box::new(store.clone()), wake);
        w.send(StoreJob::Boot {
            load_ids: vec![],
            migrate: vec![(id(1), "a".into()), (id(2), "b".into())],
        });
        assert_eq!(
            recv(&w),
            StoreOutcome::Migrated(vec![(id(1), Err(StoreError::Os(5))), (id(2), Ok(()))])
        );
        assert_eq!(store.calls(), vec![FakeCall::Set(id(2))]);
    }

    #[test]
    fn boot_never_deletes_anything() {
        let store = FakeStore::new().with_entry(id(7), "orphan");
        let (wake, _) = counting_wake();
        let w = StoreWorker::spawn(Box::new(store.clone()), wake);
        w.send(StoreJob::Boot {
            load_ids: vec![],
            migrate: vec![],
        });
        // A later job proves the Boot is finished before we read the calls.
        w.send(StoreJob::Set {
            id: id(1),
            seq: 1,
            passcode: "pw".into(),
        });
        assert!(matches!(recv(&w), StoreOutcome::Saved { .. }));
        assert_eq!(store.calls(), vec![FakeCall::Set(id(1))]);
        assert!(store.entries().contains_key(&id(7)));
    }

    #[test]
    fn boot_without_load_ids_does_not_call_load() {
        let store = FakeStore::new();
        let (wake, _) = counting_wake();
        let w = StoreWorker::spawn(Box::new(store.clone()), wake);
        w.send(StoreJob::Boot {
            load_ids: vec![],
            migrate: vec![(id(2), "a".into())],
        });
        assert!(matches!(recv(&w), StoreOutcome::Migrated(_)));
        wait_calls(&store, 1);
        let calls = store.calls();
        assert!(!calls.iter().any(|c| matches!(c, FakeCall::Load(_))));
        assert!(w.try_recv().is_none(), "no Loaded outcome");
    }

    #[test]
    fn boot_with_nothing_to_migrate_sends_no_migrated() {
        let store = FakeStore::new().with_entry(id(1), "a");
        let (wake, _) = counting_wake();
        let w = StoreWorker::spawn(Box::new(store.clone()), wake);
        w.send(StoreJob::Boot {
            load_ids: vec![id(1)],
            migrate: vec![],
        });
        assert!(matches!(recv(&w), StoreOutcome::Loaded(Ok(_))));
        // A later job proves the Boot is finished before we read the calls.
        w.send(StoreJob::Remove { id: id(9), seq: 1 });
        assert!(matches!(recv(&w), StoreOutcome::Removed { .. }));
        assert_eq!(
            store.calls(),
            vec![FakeCall::Load(1), FakeCall::Remove(id(9))]
        );
    }

    #[test]
    fn jobs_run_in_send_order() {
        let store = FakeStore::new();
        let (wake, _) = counting_wake();
        let w = StoreWorker::spawn(Box::new(store.clone()), wake);
        w.send(StoreJob::Set {
            id: id(1),
            seq: 1,
            passcode: "pw".into(),
        });
        w.send(StoreJob::Remove { id: id(1), seq: 2 });
        assert!(matches!(recv(&w), StoreOutcome::Saved { seq: 1, .. }));
        assert!(matches!(recv(&w), StoreOutcome::Removed { seq: 2, .. }));
        assert!(store.entries().is_empty());
    }

    #[test]
    fn failed_set_reports_the_error() {
        let store = FakeStore::new();
        store.fail_next_write(StoreError::Os(5));
        let (wake, _) = counting_wake();
        let w = StoreWorker::spawn(Box::new(store), wake);
        w.send(StoreJob::Set {
            id: id(1),
            seq: 7,
            passcode: "pw".into(),
        });
        assert_eq!(
            recv(&w),
            StoreOutcome::Saved {
                id: id(1),
                seq: 7,
                result: Err(StoreError::Os(5))
            }
        );
    }

    #[test]
    fn debug_never_prints_passcodes() {
        let secret = "hunter2-secret";
        let jobs = [
            StoreJob::Boot {
                load_ids: vec![id(1)],
                migrate: vec![(id(2), secret.into())],
            },
            StoreJob::Set {
                id: id(1),
                seq: 1,
                passcode: secret.into(),
            },
            StoreJob::Remove { id: id(1), seq: 2 },
        ];
        for job in &jobs {
            assert!(!format!("{job:?}").contains(secret));
            assert!(!format!("{job:#?}").contains(secret));
        }
        let mut map = HashMap::new();
        map.insert(id(1), secret.to_string());
        let loaded = StoreOutcome::Loaded(Ok(map));
        assert!(!format!("{loaded:?}").contains(secret));
        assert_eq!(format!("{loaded:?}"), "Loaded(Ok(1 entries))");
        let migrated = StoreOutcome::Migrated(vec![(id(2), Ok(()))]);
        assert!(!format!("{migrated:?}").contains(secret));
    }

    #[test]
    fn is_idle_is_true_only_when_every_sent_job_has_finished() {
        let store = FakeStore::new();
        let (wake, _) = counting_wake();
        let w = StoreWorker::spawn(Box::new(store), wake);
        assert!(w.is_idle(), "nothing sent yet");
        w.send(StoreJob::Remove { id: id(1), seq: 1 });
        w.send(StoreJob::Remove { id: id(2), seq: 2 });
        let deadline = Instant::now() + Duration::from_secs(2);
        while !w.is_idle() {
            assert!(Instant::now() < deadline, "worker never went idle");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(matches!(recv(&w), StoreOutcome::Removed { seq: 1, .. }));
        assert!(matches!(recv(&w), StoreOutcome::Removed { seq: 2, .. }));
    }

    #[test]
    fn dropping_the_worker_does_not_block() {
        let (wake, _) = counting_wake();
        let w = StoreWorker::spawn(Box::new(FakeStore::new()), wake);
        w.send(StoreJob::Remove { id: id(1), seq: 1 });
        drop(w);
    }

    #[test]
    fn a_worker_without_a_thread_answers_with_failures() {
        let (wake, wakes) = counting_wake();
        let (out_tx, rx) = channel();
        let w = StoreWorker {
            jobs: None,
            out_tx,
            rx,
            wake,
            pending: Arc::new(AtomicUsize::new(0)),
        };
        assert!(w.is_idle());
        w.send(StoreJob::Set {
            id: id(1),
            seq: 3,
            passcode: "pw".into(),
        });
        assert_eq!(
            w.try_recv(),
            Some(StoreOutcome::Saved {
                id: id(1),
                seq: 3,
                result: Err(StoreError::Os(-1))
            })
        );
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        assert!(w.is_idle(), "no thread: always idle");
    }

    #[test]
    fn a_worker_whose_thread_has_ended_answers_with_failures() {
        let (wake, wakes) = counting_wake();
        let (out_tx, rx) = channel();
        let (job_tx, job_rx) = channel::<StoreJob>();
        drop(job_rx);
        let w = StoreWorker {
            jobs: Some(job_tx),
            out_tx,
            rx,
            wake,
            pending: Arc::new(AtomicUsize::new(0)),
        };
        w.send(StoreJob::Set {
            id: id(1),
            seq: 4,
            passcode: "pw".into(),
        });
        assert_eq!(
            w.try_recv(),
            Some(StoreOutcome::Saved {
                id: id(1),
                seq: 4,
                result: Err(StoreError::Os(-1))
            })
        );
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        assert!(w.is_idle(), "a dead thread leaves nothing pending");
    }

    /// A store whose `set` panics, to prove the worker survives it.
    struct PanickingStore;

    impl PasscodeStore for PanickingStore {
        fn load(&mut self, _: &[Uuid]) -> Result<HashMap<Uuid, String>, StoreError> {
            Ok(HashMap::new())
        }
        fn set(&mut self, _: Uuid, _: &str) -> Result<(), StoreError> {
            panic!("store panic (test)");
        }
        fn remove(&mut self, _: Uuid) -> Result<(), StoreError> {
            Ok(())
        }
    }

    #[test]
    fn a_store_that_panics_fails_that_job_and_the_worker_goes_idle() {
        let (wake, wakes) = counting_wake();
        let w = StoreWorker::spawn(Box::new(PanickingStore), wake);
        w.send(StoreJob::Set {
            id: id(1),
            seq: 5,
            passcode: "pw".into(),
        });
        assert_eq!(
            recv(&w),
            StoreOutcome::Saved {
                id: id(1),
                seq: 5,
                result: Err(StoreError::Os(-1))
            }
        );
        let deadline = Instant::now() + Duration::from_secs(2);
        while !w.is_idle() {
            assert!(Instant::now() < deadline, "worker never went idle");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(wakes.load(Ordering::SeqCst) >= 1);
        // A later job still settles, with a failure, and never runs the store.
        w.send(StoreJob::Remove { id: id(2), seq: 6 });
        assert_eq!(
            recv(&w),
            StoreOutcome::Removed {
                id: id(2),
                seq: 6,
                result: Err(StoreError::Os(-1))
            }
        );
        let deadline = Instant::now() + Duration::from_secs(2);
        while !w.is_idle() {
            assert!(Instant::now() < deadline, "worker never went idle");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn a_boot_that_panics_in_the_migration_still_answers_migrated_with_failures() {
        let (wake, _) = counting_wake();
        let w = StoreWorker::spawn(Box::new(PanickingStore), wake);
        w.send(StoreJob::Boot {
            load_ids: vec![id(1)],
            migrate: vec![(id(2), "a".into()), (id(3), "b".into())],
        });
        assert!(matches!(recv(&w), StoreOutcome::Loaded(Ok(_))));
        assert_eq!(
            recv(&w),
            StoreOutcome::Migrated(vec![
                (id(2), Err(StoreError::Os(-1))),
                (id(3), Err(StoreError::Os(-1)))
            ])
        );
        let deadline = Instant::now() + Duration::from_secs(2);
        while !w.is_idle() {
            assert!(Instant::now() < deadline, "worker never went idle");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(w.try_recv().is_none(), "nothing else is answered");
    }
}
