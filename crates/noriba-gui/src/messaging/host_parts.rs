//! What a `MessagingHost` is built from besides its project name and passcode (spec 5.7 "状態の持ち方").
//!
//! The guard (budgets, backoff, tickets, notice counts), the admission counts and the authenticated directory
//! belong to the project and live as long as the app does: `App` keeps one [`ProjectNet`] per project and a host
//! rebuilt for a new name or passcode gets the same ones. The [`Registry`] belongs to one credential epoch, so
//! every host has a registry of its own ([`ProjectNet::host_parts`] makes a fresh one); the rebuilt host's
//! predecessor has its registry cut over.

use std::sync::Arc;

#[cfg(feature = "test-support")]
use noriba_messaging::route::Connector;
use noriba_messaging::route::{NetView, SystemNetView};

use super::admission::{Admission, AdmissionLimits};
use super::directory::Directory;
use super::guard::{Clock, ProjectGuard, SystemClock};
use super::lan_peers::LanPeers;
use super::link_outcomes::LinkOutcomes;
use super::named::NamedHub;
use super::registry::Registry;

/// Per-project state that survives host rebuilds. Clone = the same state.
#[derive(Clone)]
pub struct ProjectNet {
    pub guard: ProjectGuard,
    pub admission: Arc<Admission>,
    pub directory: Arc<Directory>,
    pub net: Arc<dyn NetView>,
    /// The named peers of the process, shared by every project: a disabled hub until `with_named` gives one.
    pub named: Arc<NamedHub>,
    /// The last handshake outcome of each dialled address; cleared when the project's credentials change.
    pub outcomes: LinkOutcomes,
    /// The LAN PCs that advertise this project's tag, written by the watcher; cleared with the credentials.
    pub lan_peers: LanPeers,
    /// A test's connect step (maps a tunnel address to a loopback listener); `None` connects for real.
    #[cfg(feature = "test-support")]
    pub connector: Option<Arc<Connector>>,
}

impl ProjectNet {
    /// The spec's limits, the real clock and the real interface table.
    pub fn new() -> Self {
        Self::with_clock(Arc::new(SystemClock))
    }

    /// `new` on `clock` (the guard's budgets and the directory's expiries are measured on it).
    pub fn with_clock(clock: Arc<dyn Clock>) -> Self {
        Self {
            guard: ProjectGuard::new(clock.clone()),
            admission: Admission::new(AdmissionLimits::default()),
            directory: Arc::new(Directory::new(clock)),
            net: Arc::new(SystemNetView),
            named: NamedHub::disabled(),
            outcomes: LinkOutcomes::new(),
            lan_peers: LanPeers::new(),
            #[cfg(feature = "test-support")]
            connector: None,
        }
    }

    /// This project state with the process-wide named-peers hub: its scope is what every dial of the project
    /// (the watcher's and `msg send`'s) admits besides the own subnets.
    pub fn with_named(mut self, hub: Arc<NamedHub>) -> Self {
        self.named = hub;
        self
    }

    /// The parts of a host for a new credential epoch: this project's state and a registry nobody has used.
    pub fn host_parts(&self) -> HostParts {
        HostParts {
            guard: self.guard.for_host(),
            admission: self.admission.clone(),
            directory: self.directory.clone(),
            net: self.net.clone(),
            named: self.named.clone(),
            outcomes: self.outcomes.clone(),
            lan_peers: self.lan_peers.clone(),
            registry: Arc::new(Registry::new()),
            #[cfg(feature = "test-support")]
            connector: self.connector.clone(),
        }
    }

    /// A project state with `guard` and `limits` and the real clock, for tests that need a guard with larger
    /// budgets or an admission with small limits.
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_tests(guard: ProjectGuard, limits: AdmissionLimits) -> Self {
        Self {
            guard,
            admission: Admission::new(limits),
            directory: Arc::new(Directory::new(Arc::new(SystemClock))),
            net: Arc::new(SystemNetView),
            named: NamedHub::disabled(),
            outcomes: LinkOutcomes::new(),
            lan_peers: LanPeers::new(),
            #[cfg(feature = "test-support")]
            connector: None,
        }
    }
}

impl Default for ProjectNet {
    fn default() -> Self {
        Self::new()
    }
}

/// Everything `MessagingHost::new` takes besides the project name, the passcode and the wake function.
#[derive(Clone)]
pub struct HostParts {
    pub guard: ProjectGuard,
    pub admission: Arc<Admission>,
    /// Fed by the mirror sessions (Tasks 21b / 22), read by `msg list` and `msg send` (Task 23).
    pub directory: Arc<Directory>,
    /// The interface table the route check reads before a dial.
    pub net: Arc<dyn NetView>,
    /// The named peers: its scope is read at every dial.
    pub named: Arc<NamedHub>,
    /// The project's outcome table the watcher records into (shared with its `ProjectNet`).
    pub outcomes: LinkOutcomes,
    /// The project's LAN peer snapshot the watcher writes (shared with its `ProjectNet`).
    pub lan_peers: LanPeers,
    /// The registry of this host's credential epoch: every transport of the host registers with it.
    pub registry: Arc<Registry>,
    /// A test's connect step; see `ProjectNet::connector`.
    #[cfg(feature = "test-support")]
    pub connector: Option<Arc<Connector>>,
}

impl HostParts {
    /// A standalone set with the default limits: a guard with the default budgets, the real clock and a fresh
    /// registry. A project's `App` goes through [`ProjectNet`] instead, so a rebuilt host keeps its guard.
    pub fn standalone() -> Self {
        ProjectNet::new().host_parts()
    }

    /// A standalone set around `guard`, with an admission of `limits` (tests).
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_tests(guard: ProjectGuard, limits: AdmissionLimits) -> Self {
        ProjectNet::for_tests(guard, limits).host_parts()
    }

    /// A standalone set for tests that open many bare sessions from one IP at once (every test peer is
    /// `127.0.0.1`; tickets only arrive with the mirror sessions of Tasks 21b - 23b): 64 guesses in each budget
    /// instead of 5, and admission limits that let 64 connections of one IP in.
    #[cfg(any(test, feature = "test-support"))]
    pub fn many_sessions() -> Self {
        Self::for_tests(
            ProjectGuard::with_budget_cap(Arc::new(SystemClock), 64),
            AdmissionLimits {
                normal: 64,
                per_ip: 64,
                handshake: 64,
                threads: 128,
                ..AdmissionLimits::default()
            },
        )
    }
}
