//! The IPv4 addresses of the named peers (`peers = [...]`) this host has resolved: the only addresses outside
//! the own subnets that a dial may target, and only through a `/32` tunnel source (see `route`).

use std::collections::{BTreeSet, HashMap};
use std::io;
use std::net::{Ipv4Addr, ToSocketAddrs};
use std::time::{Duration, Instant, SystemTime};

/// The most addresses one name may contribute to the scope (a poisoned or wildcard name cannot widen it further).
const MAX_IPS_PER_NAME: usize = 4;

/// How long a failed name keeps its previous good result, and only while the interface address set is unchanged.
const KEEP_FOR: Duration = Duration::from_secs(10 * 60);

/// A wall-vs-monotonic clock disagreement of at least this much is taken as a sleep / wake or a clock step.
const WAKE_THRESHOLD: Duration = Duration::from_secs(30);

/// The resolved IPv4 addresses of the configured named peers. Empty by default: with no scope every dial behaves
/// as it did before named peers existed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NamedScope {
    ips: BTreeSet<Ipv4Addr>,
}

impl NamedScope {
    /// A scope of exactly these addresses.
    pub fn new(ips: impl IntoIterator<Item = Ipv4Addr>) -> Self {
        Self {
            ips: ips.into_iter().collect(),
        }
    }

    /// Whether `ip` is a resolved named-peer address.
    pub fn contains(&self, ip: Ipv4Addr) -> bool {
        self.ips.contains(&ip)
    }

    /// Whether no name has resolved (every dial then behaves as without named peers).
    pub fn is_empty(&self) -> bool {
        self.ips.is_empty()
    }
}

/// Turns a configured name into IPv4 addresses. It may block, so it is only called from the resolve thread.
pub trait Resolver: Send + Sync {
    fn resolve_v4(&self, name: &str) -> io::Result<Vec<Ipv4Addr>>;
}

/// The OS resolver: IPv4 only, in the resolver's order, deduplicated, at most 4. An IPv4 literal skips DNS.
pub struct SystemResolver;

impl Resolver for SystemResolver {
    fn resolve_v4(&self, name: &str) -> io::Result<Vec<Ipv4Addr>> {
        if let Ok(literal) = name.parse::<Ipv4Addr>() {
            return Ok(vec![literal]);
        }
        let mut ips = Vec::new();
        for addr in (name, 0).to_socket_addrs()? {
            if let std::net::IpAddr::V4(v4) = addr.ip()
                && !ips.contains(&v4)
            {
                ips.push(v4);
            }
            if ips.len() == MAX_IPS_PER_NAME {
                break;
            }
        }
        Ok(ips)
    }
}

/// What the UI shows for one configured name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameState {
    /// Not resolved yet. `NameBook::refresh` never returns it: it is what a caller shows before its first refresh
    /// has finished.
    Resolving,
    /// No usable address (resolution failed or only unusable addresses came back), and no result to keep.
    NotFound,
    /// The name resolves to an address of this PC, so it is not a peer and contributes nothing to the scope.
    ThisPc,
    /// The usable IPv4 addresses (1 to 4).
    Resolved(Vec<Ipv4Addr>),
}

/// The last good result of one name: its addresses, when it was obtained and the own address set at that time.
struct Good {
    ips: Vec<Ipv4Addr>,
    when: Instant,
    own_ips: BTreeSet<Ipv4Addr>,
}

/// Resolves the configured names and remembers each name's last good result, so a transient failure does not
/// drop a peer, while a changed network cannot keep a stale (possibly poisoned) answer alive.
#[derive(Default)]
pub struct NameBook {
    good: HashMap<String, Good>,
}

impl NameBook {
    pub fn new() -> Self {
        Self::default()
    }

    /// Resolves every name (names no longer listed are forgotten). A failure keeps the previous good result for
    /// 10 min only while `own_ips` equals the set it was resolved under; its time is not refreshed by the keep.
    /// Returns the scope (the union of all `Resolved` addresses) and the states in the order of `names`.
    pub fn refresh(
        &mut self,
        names: &[String],
        resolver: &dyn Resolver,
        own_ips: &BTreeSet<Ipv4Addr>,
        now: Instant,
    ) -> (NamedScope, Vec<(String, NameState)>) {
        self.good.retain(|name, _| names.contains(name));
        let mut scope_ips = BTreeSet::new();
        let mut states = Vec::with_capacity(names.len());
        for name in names {
            let result = match name.parse::<Ipv4Addr>() {
                Ok(literal) => Ok(vec![literal]),
                Err(_) => resolver.resolve_v4(name),
            };
            let ips = result.map(usable_ips).unwrap_or_default();
            let state = if ips.is_empty() {
                self.keep_or_forget(name, own_ips, now)
            } else if ips
                .iter()
                .any(|ip| own_ips.contains(ip) || ip.is_loopback())
            {
                self.good.remove(name);
                NameState::ThisPc
            } else {
                self.good.insert(
                    name.clone(),
                    Good {
                        ips: ips.clone(),
                        when: now,
                        own_ips: own_ips.clone(),
                    },
                );
                NameState::Resolved(ips)
            };
            if let NameState::Resolved(ips) = &state {
                scope_ips.extend(ips.iter().copied());
            }
            states.push((name.clone(), state));
        }
        (NamedScope::new(scope_ips), states)
    }

    /// After a failed resolution: the previous good result while it is young and the interfaces are unchanged,
    /// otherwise `NotFound` (and the old result is forgotten).
    fn keep_or_forget(
        &mut self,
        name: &str,
        own_ips: &BTreeSet<Ipv4Addr>,
        now: Instant,
    ) -> NameState {
        if let Some(good) = self.good.get(name)
            && now.saturating_duration_since(good.when) < KEEP_FOR
            && good.own_ips == *own_ips
        {
            return NameState::Resolved(good.ips.clone());
        }
        self.good.remove(name);
        NameState::NotFound
    }
}

/// Drops unspecified, broadcast and multicast addresses, then deduplicates (keeping the order) and keeps the
/// first 4.
fn usable_ips(ips: Vec<Ipv4Addr>) -> Vec<Ipv4Addr> {
    let mut out: Vec<Ipv4Addr> = Vec::new();
    for ip in ips {
        if ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast() || out.contains(&ip) {
            continue;
        }
        out.push(ip);
        if out.len() == MAX_IPS_PER_NAME {
            break;
        }
    }
    out
}

/// Detects a sleep / wake (or a clock step) by comparing how far the wall clock and the monotonic clock moved
/// between two observations.
pub struct WakeDetector {
    last_wall: SystemTime,
    last_mono: Instant,
}

impl WakeDetector {
    pub fn new(wall: SystemTime, mono: Instant) -> Self {
        Self {
            last_wall: wall,
            last_mono: mono,
        }
    }

    /// True when `|Δwall − Δmono| >= 30 s` since the previous observation (a backwards wall step counts too).
    /// Always moves the baseline to this observation.
    pub fn observe(&mut self, wall: SystemTime, mono: Instant) -> bool {
        let d_mono = mono.saturating_duration_since(self.last_mono);
        let woke = match wall.duration_since(self.last_wall) {
            Ok(d_wall) => d_wall.abs_diff(d_mono),
            // The wall clock went backwards: the gap is the step back plus the monotonic progress.
            Err(back) => back.duration() + d_mono,
        } >= WAKE_THRESHOLD;
        self.last_wall = wall;
        self.last_mono = mono;
        woke
    }
}

#[cfg(test)]
#[path = "named_tests.rs"]
mod named_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_scope_is_empty_and_contains_nothing() {
        let s = NamedScope::default();
        assert!(s.is_empty());
        assert!(!s.contains(Ipv4Addr::new(100, 120, 19, 84)));
    }

    #[test]
    fn a_scope_contains_exactly_its_addresses() {
        let a = Ipv4Addr::new(100, 120, 19, 84);
        let s = NamedScope::new([a, a, Ipv4Addr::new(100, 99, 0, 1)]);
        assert!(!s.is_empty());
        assert!(s.contains(a));
        assert!(!s.contains(Ipv4Addr::new(100, 120, 19, 85)));
    }
}
