//! The credential epoch's registry of live transports (spec 5.7, "書き込みの区切り").
//!
//! One `Registry` per (project, credential epoch). Every transport of the epoch (an inbound
//! host connection, a watcher stream, a subscriber stream, a `msg send` stream) registers
//! before its first read or write and checks [`Registry::current`] with the mark it got back
//! before every write. [`Registry::cutover`] ends the epoch: under the lock it advances the
//! mark and closes the registry, then shuts every registered transport down, so no write of
//! the old credential starts after it and no registration of the old epoch slips in behind it.
//! Bytes already handed to the kernel before the shutdown may still reach the peer; that is
//! the `Unknown` / `Written` outcome, not something the registry can recall.

use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Every mark ever handed out (a registry's first one and the one after each cutover) is drawn from this
/// process-global counter, so no two registries, and no two epochs of one, ever share a mark: a transport
/// registered in one epoch can never pass `current` of another epoch's registry.
static NEXT_MARK: AtomicU64 = AtomicU64::new(1);

/// The registry was closed by a cutover: the caller belongs to an epoch that is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Closed;

struct State {
    /// Advances at every cutover; a transport carries the value it registered under.
    mark: u64,
    closed: bool,
    next_id: u64,
    transports: Vec<(u64, TcpStream)>,
}

/// Live transports of one credential epoch.
pub struct Registry {
    state: Arc<Mutex<State>>,
}

/// Keeps one transport registered; dropping it removes the entry, so a long-running app does
/// not grow the list.
pub struct RegistrationGuard {
    state: Arc<Mutex<State>>,
    id: u64,
    mark: u64,
}

fn next_mark() -> u64 {
    NEXT_MARK.fetch_add(1, Ordering::Relaxed)
}

/// Poison recovery as in `guard/`: the state is plain data, and `Drop` must never panic.
fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Registry {
    /// A registry starts from a mark no other registry has used, and every cutover takes a fresh one, so a mark
    /// is never reused, within a registry or across registries.
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                mark: next_mark(),
                closed: false,
                next_id: 0,
                transports: Vec::new(),
            })),
        }
    }

    /// Registers a clone of `s` (call before the first read / write). The guard carries the
    /// mark to pass to [`Registry::current`]; dropping it removes the entry. A closed registry
    /// refuses, and so does a stream that cannot be cloned: a transport the cutover cannot reach
    /// must not run.
    pub fn register(&self, s: &TcpStream) -> Result<RegistrationGuard, Closed> {
        let clone = s.try_clone().map_err(|_| Closed)?;
        let mut st = lock(&self.state);
        if st.closed {
            return Err(Closed);
        }
        let id = st.next_id;
        st.next_id += 1;
        st.transports.push((id, clone));
        Ok(RegistrationGuard {
            state: self.state.clone(),
            id,
            mark: st.mark,
        })
    }

    /// Ends the epoch: under the lock the mark advances, the registry closes and the list is
    /// taken; then, with the lock released, every taken transport is shut down (errors ignored:
    /// the peer may be gone already). Idempotent.
    pub fn cutover(&self) {
        self.cutover_between(|| {});
    }

    /// `cutover` with `between` run after the lock is released and before the shutdowns, so a
    /// test can prove that a registration in that window is already refused.
    fn cutover_between(&self, between: impl FnOnce()) {
        let taken = {
            let mut st = lock(&self.state);
            st.mark = next_mark();
            st.closed = true;
            std::mem::take(&mut st.transports)
        };
        between();
        for (_, t) in taken {
            let _ = t.shutdown(Shutdown::Both);
        }
    }

    /// Whether a write under `mark` may still start: the registry is open and `mark` is the
    /// epoch it hands out. Checked before every body / input / seen write.
    pub fn current(&self, mark: u64) -> bool {
        let st = lock(&self.state);
        !st.closed && st.mark == mark
    }

    /// Entries currently registered (tests).
    #[cfg(any(test, feature = "test-support"))]
    pub fn registered(&self) -> usize {
        lock(&self.state).transports.len()
    }

    /// Shuts down every transport registered now and nothing else: the registry stays open and the mark does
    /// not move. A network drop that ends the connections of a host but not its credential epoch (a cutover
    /// would also close the registry for good), for tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn sever_transports(&self) {
        let clones: Vec<TcpStream> = lock(&self.state)
            .transports
            .iter()
            .filter_map(|(_, t)| t.try_clone().ok())
            .collect();
        for t in clones {
            let _ = t.shutdown(Shutdown::Both);
        }
    }
}

impl Default for Registry {
    fn default() -> Self {
        Self::new()
    }
}

impl RegistrationGuard {
    /// The mark to pass to [`Registry::current`] before each write of this transport.
    pub fn mark(&self) -> u64 {
        self.mark
    }
}

impl Drop for RegistrationGuard {
    fn drop(&mut self) {
        let mut st = lock(&self.state);
        st.transports.retain(|(id, _)| *id != self.id);
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
