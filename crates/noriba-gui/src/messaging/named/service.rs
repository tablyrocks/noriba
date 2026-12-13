//! The named-peer service (#375, spec 5.3): a resolve thread that turns the configured names into the scope, and
//! a lookup thread (`lookup_thread`) that owns the UDP socket. Both are detached: `Drop` only sets a flag, so it
//! never blocks the UI thread, and each thread sees the flag within one loop turn.
//!
//! The service never touches a directory, a guard or a host; the watchers read what it writes into the hub.

use std::collections::BTreeSet;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use noriba_messaging::lookup::Tag;
use noriba_messaging::named::{NameBook, NameState, NamedScope, Resolver, WakeDetector};
use noriba_messaging::route::NetView;

use super::datagram::Bind;
use super::hub::{NamedHub, lock};

/// What the settings say about named peers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedConfig {
    pub peers: Vec<String>,
    pub lookup_port: u16,
}

impl From<&noriba_config::network::NetworkSettings> for NamedConfig {
    fn from(n: &noriba_config::network::NetworkSettings) -> Self {
        Self {
            peers: n.peers.clone(),
            lookup_port: n.lookup_port,
        }
    }
}

/// The tags this process asks named peers about.
pub type OwnTags = Arc<dyn Fn() -> Vec<Tag> + Send + Sync>;

/// The listener port that serves a tag.
pub type PortOf = Arc<dyn Fn(&Tag) -> Option<u16> + Send + Sync>;

/// Everything the service takes from the outside, so the tests can run it without a network, DNS or listeners.
pub struct NamedSeams {
    pub resolver: Arc<dyn Resolver>,
    pub net: Arc<dyn NetView>,
    pub bind: Arc<dyn Bind>,
    /// The tags this process asks named peers about (production: `route::own_listener_tags`).
    pub own_tags: OwnTags,
    /// The listener port that serves a tag (production: `route::listener_for_tag`).
    pub port_of: PortOf,
}

/// The timers of the two threads. The settings never change them; the tests shrink them.
#[derive(Debug, Clone, Copy)]
pub struct Intervals {
    /// How often the resolve thread looks at the clock, the interfaces and the config.
    pub resolve_tick: Duration,
    /// How often every name is resolved again.
    pub re_resolve: Duration,
    /// The waits between bind attempts while the port is taken; the last one repeats.
    pub bind_backoff: [Duration; 4],
    /// How long one receive waits for a datagram.
    pub recv_timeout: Duration,
    /// How long the lookup thread waits per turn while there is nothing to do.
    pub idle_turn: Duration,
    /// How often the routes of the targets are worked out again (a change of the scope or config does so at once).
    pub target_refresh: Duration,
}

impl Intervals {
    pub const PRODUCTION: Self = Self {
        resolve_tick: Duration::from_secs(5),
        re_resolve: Duration::from_secs(5 * 60),
        bind_backoff: [
            Duration::from_secs(5),
            Duration::from_secs(10),
            Duration::from_secs(20),
            Duration::from_secs(60),
        ],
        recv_timeout: Duration::from_millis(50),
        idle_turn: Duration::from_millis(500),
        target_refresh: Duration::from_millis(500),
    };
}

/// A counter with a condition variable: a sleeping thread wakes at once when it moves, and a bump that happens
/// between two waits is not lost (each waiter remembers the value it has seen).
pub(super) struct Signal {
    count: Mutex<u64>,
    cv: Condvar,
}

impl Signal {
    fn new() -> Self {
        Self {
            count: Mutex::new(0),
            cv: Condvar::new(),
        }
    }

    pub(super) fn notify(&self) {
        *lock(&self.count) += 1;
        self.cv.notify_all();
    }

    /// Returns at once when the signal moved since `seen`, otherwise after `timeout` or a notify.
    pub(super) fn wait(&self, seen: &mut u64, timeout: Duration) {
        let guard = lock(&self.count);
        if *guard != *seen {
            *seen = *guard;
            return;
        }
        let (guard, _) = self
            .cv
            .wait_timeout(guard, timeout)
            .unwrap_or_else(PoisonError::into_inner);
        *seen = *guard;
    }
}

/// The resolve thread's result, read by the lookup thread.
#[derive(Default)]
pub(super) struct Resolved {
    /// Bumped on every published result.
    pub generation: u64,
    /// Bumped when the lookup thread must ask again at once (a scope change or a wake).
    pub poke: u64,
    pub names: Vec<(String, NameState)>,
}

/// State shared by the two threads and the handle.
pub(super) struct Shared {
    pub hub: Arc<NamedHub>,
    pub seams: NamedSeams,
    pub intervals: Intervals,
    pub shutdown: AtomicBool,
    /// The config and how many times it was set (a change is noticed by comparing the count).
    pub config: Mutex<(NamedConfig, u64)>,
    pub resolved: Mutex<Resolved>,
    pub signal: Signal,
    /// Set by `wake`: the resolve thread resolves again and the lookup thread asks again.
    pub wake_requested: AtomicBool,
}

/// The named-peer service. Dropping it stops both threads without waiting for them.
pub struct NamedPeers {
    shared: Arc<Shared>,
}

impl NamedPeers {
    /// Starts the service. With an empty peer list nothing is bound and the hub shows `PortState::Off`.
    pub fn start(hub: Arc<NamedHub>, config: NamedConfig, seams: NamedSeams) -> Self {
        Self::start_inner(hub, config, seams, Intervals::PRODUCTION)
    }

    /// [`NamedPeers::start`] with shrunk timers, for the tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn start_with_intervals(
        hub: Arc<NamedHub>,
        config: NamedConfig,
        seams: NamedSeams,
        intervals: Intervals,
    ) -> Self {
        Self::start_inner(hub, config, seams, intervals)
    }

    fn start_inner(
        hub: Arc<NamedHub>,
        config: NamedConfig,
        seams: NamedSeams,
        intervals: Intervals,
    ) -> Self {
        let shared = Arc::new(Shared {
            hub,
            seams,
            intervals,
            shutdown: AtomicBool::new(false),
            config: Mutex::new((config, 1)),
            resolved: Mutex::new(Resolved::default()),
            signal: Signal::new(),
            wake_requested: AtomicBool::new(false),
        });
        spawn("noriba-named-resolve", &shared, resolve_loop);
        spawn("noriba-named-lookup", &shared, super::lookup_thread::run);
        Self { shared }
    }

    /// Applies new settings: re-resolves now, rebinds when the port changed and asks every peer again.
    pub fn reconfigure(&self, config: NamedConfig) {
        {
            let mut stored = lock(&self.shared.config);
            stored.0 = config;
            stored.1 += 1;
        }
        self.shared.signal.notify();
    }

    /// The system resumed from sleep (or the network changed): resolve again and ask every peer again now.
    pub fn wake(&self) {
        self.shared.wake_requested.store(true, Ordering::Release);
        self.shared.signal.notify();
    }
}

impl Drop for NamedPeers {
    fn drop(&mut self) {
        // The threads are never joined: this runs on the UI thread. They see the flag within one turn.
        self.shared.shutdown.store(true, Ordering::Release);
        self.shared.signal.notify();
    }
}

fn spawn(name: &str, shared: &Arc<Shared>, body: fn(Arc<Shared>)) {
    let shared = shared.clone();
    if let Err(e) = thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || body(shared))
    {
        tracing::warn!(thread = name, error = %e, "could not start a named-peer thread");
    }
}

/// The resolve thread: resolves the names at start, on a reconfigure, on a wake, when the interface addresses
/// change and every `re_resolve`, and publishes the scope and the per-name states.
fn resolve_loop(shared: Arc<Shared>) {
    let mut book = NameBook::new();
    let mut wake = WakeDetector::new(SystemTime::now(), Instant::now());
    let mut seen_signal = 0u64;
    let mut seen_config = 0u64;
    let mut last_resolve: Option<Instant> = None;
    let mut last_own_ips: Option<BTreeSet<Ipv4Addr>> = None;
    let mut last_scope = NamedScope::default();
    let mut last_states: Vec<(String, NameState)> = Vec::new();
    while !shared.shutdown.load(Ordering::Acquire) {
        let now = Instant::now();
        let woke = wake.observe(SystemTime::now(), now)
            | shared.wake_requested.swap(false, Ordering::AcqRel);
        let own_ips: BTreeSet<Ipv4Addr> = shared
            .seams
            .net
            .interfaces()
            .map(|ifaces| ifaces.iter().map(|i| i.ip).collect())
            .unwrap_or_default();
        let (config, config_count) = lock(&shared.config).clone();
        let reconfigured = config_count != seen_config;
        let due = reconfigured
            || woke
            || last_own_ips.as_ref() != Some(&own_ips)
            || last_resolve
                .is_none_or(|t| now.saturating_duration_since(t) >= shared.intervals.re_resolve);
        if due {
            if reconfigured {
                // The names are resolved one after the other and a lookup can block, so a name that was just
                // removed must not keep its addresses in the scope meanwhile: publish the scope of the names
                // that remain (with the addresses they have now), forget what was proved under the others, and
                // only then resolve.
                let kept =
                    NamedScope::new(last_states.iter().flat_map(|(name, state)| match state {
                        NameState::Resolved(ips) if config.peers.contains(name) => ips.clone(),
                        _ => Vec::new(),
                    }));
                shared.hub.set_scope(kept);
                shared.hub.retain_proved(&config.peers);
            }
            // No lock is held here: the resolver may block.
            let (scope, states) =
                book.refresh(&config.peers, &*shared.seams.resolver, &own_ips, now);
            let scope_changed = scope != last_scope;
            // The resolve thread is the only writer of the hub's scope (an empty list gives an empty scope).
            // The scope first, so a lookup thread that sees the new names also sees the scope they belong to.
            shared.hub.set_scope(scope.clone());
            {
                let mut out = lock(&shared.resolved);
                out.names = states.clone();
                out.generation += 1;
                if scope_changed || woke || reconfigured {
                    out.poke += 1;
                }
            }
            last_scope = scope;
            last_states = states;
            seen_config = config_count;
            last_resolve = Some(now);
            last_own_ips = Some(own_ips);
        }
        shared
            .signal
            .wait(&mut seen_signal, shared.intervals.resolve_tick);
    }
}
