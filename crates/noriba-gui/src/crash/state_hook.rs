//! `StateSnapshotSource` trait + `Weak`-based registry (spec §4.5).
//!
//! `App::new` registers an `Arc<dyn StateSnapshotSource>` once (opt-in, when
//! `include_pty_output` or `include_action_history` is set); the registry
//! only holds a `Weak` so it never keeps the `App` state alive past its
//! normal lifetime. The crash writer calls `try_snapshot` from a panic /
//! SEH context, so it must never block — `try_lock` is used instead of
//! `lock` to avoid deadlocking against a thread that panicked while already
//! holding the registry mutex.

use noriba_config::crash_report::StateSnapshot;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use super::CrashConfig;

pub trait StateSnapshotSource: Send + Sync {
    fn snapshot(&self, cfg: &CrashConfig) -> StateSnapshot;
}

static REGISTRY: OnceLock<Mutex<Option<Weak<dyn StateSnapshotSource>>>> = OnceLock::new();

/// Registers the process-wide state snapshot source. Call once per
/// `App::new` when state snapshots are opted into; only a `Weak` reference
/// is retained, so dropping `hook` makes `try_snapshot` return `None`.
pub fn register(hook: &Arc<dyn StateSnapshotSource>) {
    let mu = REGISTRY.get_or_init(|| Mutex::new(None));
    // Poison-tolerant for consistency with `try_snapshot`'s panic-context
    // callers, though poisoning here (pre-panic init path) is unlikely
    // (v0.4.8 final review, I2).
    *mu.lock().unwrap_or_else(|p| p.into_inner()) = Some(Arc::downgrade(hook));
}

/// Intended for the crash writer only (kept `pub` rather than `pub(crate)`
/// so integration tests in `tests/state_hook.rs` can exercise it directly).
/// Returns `None` if no source was registered, the registered `Arc` has been
/// dropped, or the registry mutex is already held (e.g. by a thread that
/// panicked while snapshotting).
pub fn try_snapshot(cfg: &CrashConfig) -> Option<StateSnapshot> {
    let mu = REGISTRY.get()?;
    let guard = mu.try_lock().ok()?;
    let weak = guard.as_ref()?;
    let arc = weak.upgrade()?;
    Some(arc.snapshot(cfg))
}
