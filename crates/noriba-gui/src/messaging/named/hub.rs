//! The hub of named peers (#375, spec 5.3 / 5.4): one per process, shared through `ProjectNet` / `HostParts`.
//!
//! The resolver and the lookup thread (a later task) write into it; the watchers, `msg send` and the Network tab
//! read from it. It holds no host reference and never reads a directory (the UI thread combines `proved` with
//! the directories). Locks: no two hub mutexes are ever held at once, and the wake never runs under a lock.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddrV4;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use noriba_messaging::handshake::InstanceId;
use noriba_messaging::lookup::Tag;
use noriba_messaging::named::{NameState, NamedScope};
use noriba_pty::WakeFn;

/// The PC layer of one name (spec 5.5, v7): whether that PC's lookup responder can be reached. It is decided by the
/// tagless probe, so it does not depend on any project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LookupNameState {
    /// The name has no address to probe (not resolved yet, not found, or this PC).
    Pending,
    /// No usable tunnel route to the name's addresses, so no probe was sent.
    NoTunnel,
    /// Probes went out and fewer than `NO_ANSWER_AFTER` in a row went unanswered.
    Probing,
    /// Probes went out and nothing answered.
    NoAnswer,
    /// A probe was answered: the lookup responder of that PC runs.
    Reachable,
}

/// One project tag on one name (spec 5.3, v7): what the tag's query has found on that PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagLookup {
    /// No answer yet, or the PC does not answer probes either (so the tag says nothing).
    Pending,
    /// The PC answered the tag's query with a listener port.
    Answered,
    /// The PC answers probes but the tag's query went unanswered `NO_ANSWER_AFTER` times in a row: no project of
    /// that tag runs there.
    NotThere,
}

/// Whether the lookup port is bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortState {
    /// No socket is bound (an empty peer list, or the feature is off).
    Off,
    Listening,
    /// The port cannot be bound (another program, or a range the OS reserves); the bind is retried.
    Unavailable,
}

/// One configured name as the UI shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameStatus {
    pub name: String,
    pub state: NameState,
    /// The PC layer: decided by the probe.
    pub lookup: LookupNameState,
    /// The project layer: one entry per tag this PC serves, empty while the name has no routable address.
    pub tags: Vec<(Tag, TagLookup)>,
}

/// The answers of one tag with a generation number that a watcher compares to know whether it has seen them.
type Answers = (u64, Vec<(SocketAddrV4, String)>);

/// Process-wide state of named peers. Every getter works on a [`NamedHub::disabled`] one.
pub struct NamedHub {
    scope: Mutex<Arc<NamedScope>>,
    answers: Mutex<HashMap<Tag, Answers>>,
    states: Mutex<(Vec<NameStatus>, PortState)>,
    /// Bumped on every change of `states`, so the UI thread can tell whether it has drawn the current ones.
    states_version: AtomicU64,
    proved: Mutex<HashMap<String, HashSet<InstanceId>>>,
    lost: Mutex<Vec<SocketAddrV4>>,
    wake: Option<WakeFn>,
}

/// A lock that a panicking holder cannot poison for everyone else.
pub(super) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl NamedHub {
    fn build(wake: Option<WakeFn>) -> Arc<Self> {
        Arc::new(Self {
            scope: Mutex::new(Arc::new(NamedScope::default())),
            answers: Mutex::new(HashMap::new()),
            states: Mutex::new((Vec::new(), PortState::Off)),
            states_version: AtomicU64::new(0),
            proved: Mutex::new(HashMap::new()),
            lost: Mutex::new(Vec::new()),
            wake,
        })
    }

    /// A hub with an empty scope and no wake: what a project has until named peers are switched on.
    pub fn disabled() -> Arc<Self> {
        Self::build(None)
    }

    /// A hub that calls `wake` (the UI thread's wake) when its states change.
    pub fn new(wake: WakeFn) -> Arc<Self> {
        Self::build(Some(wake))
    }

    /// The current scope: a cheap clone of a snapshot, which later `set_scope` calls do not change.
    pub fn scope(&self) -> Arc<NamedScope> {
        lock(&self.scope).clone()
    }

    /// Replaces the scope; snapshots already handed out by `scope` keep the old one.
    pub fn set_scope(&self, scope: NamedScope) {
        *lock(&self.scope) = Arc::new(scope);
    }

    /// Replaces the answers of `tag` and bumps that tag's generation.
    pub fn set_answers(&self, tag: Tag, answers: Vec<(SocketAddrV4, String)>) {
        let mut all = lock(&self.answers);
        let generation = all.get(&tag).map_or(0, |(g, _)| *g) + 1;
        all.insert(tag, (generation, answers));
    }

    /// The generation and the answers of `tag` (`(0, [])` before the first).
    pub fn answers_for(&self, tag: &Tag) -> (u64, Vec<(SocketAddrV4, String)>) {
        lock(&self.answers).get(tag).cloned().unwrap_or_default()
    }

    /// The name that answered for `addr` under `tag`.
    pub fn name_for(&self, addr: SocketAddrV4, tag: &Tag) -> Option<String> {
        lock(&self.answers)
            .get(tag)?
            .1
            .iter()
            .find(|(a, _)| *a == addr)
            .map(|(_, name)| name.clone())
    }

    /// `instance` proved itself (a full handshake) at an address that came from `name`'s answers.
    pub fn record_proved(&self, name: &str, instance: InstanceId) {
        lock(&self.proved)
            .entry(name.to_owned())
            .or_default()
            .insert(instance);
    }

    /// Forgets the instances proved under names that are no longer in `names`, so a name that is removed and added
    /// again does not show a stale connection.
    pub fn retain_proved(&self, names: &[String]) {
        lock(&self.proved).retain(|name, _| names.contains(name));
    }

    /// The instances proved per name, as a copy: the UI thread combines it with the directories.
    pub fn proved(&self) -> HashMap<String, HashSet<InstanceId>> {
        lock(&self.proved).clone()
    }

    /// A session to `addr` ended: queued for the lookup thread to re-ask that address.
    pub fn session_lost(&self, addr: SocketAddrV4) {
        let mut lost = lock(&self.lost);
        if !lost.contains(&addr) {
            lost.push(addr);
        }
    }

    /// The addresses queued by `session_lost`, emptying the queue.
    pub fn take_lost(&self) -> Vec<SocketAddrV4> {
        std::mem::take(&mut *lock(&self.lost))
    }

    /// How many addresses wait in the lost queue, without taking them (the service tests watch it drain).
    #[cfg(test)]
    pub(super) fn pending_lost(&self) -> usize {
        lock(&self.lost).len()
    }

    /// Stores the states of the names and the port; wakes the UI only when they differ from the stored value.
    pub fn set_states(&self, states: Vec<NameStatus>, port: PortState) {
        let changed = {
            let mut stored = lock(&self.states);
            let next = (states, port);
            if *stored == next {
                false
            } else {
                *stored = next;
                self.states_version.fetch_add(1, Ordering::Release);
                true
            }
        };
        if changed && let Some(wake) = &self.wake {
            wake();
        }
    }

    /// How many times the stored states changed: a reader that remembers it knows whether it has seen the current
    /// states.
    pub fn states_version(&self) -> u64 {
        self.states_version.load(Ordering::Acquire)
    }

    /// The stored name states and port state.
    pub fn states(&self) -> (Vec<NameStatus>, PortState) {
        lock(&self.states).clone()
    }
}
