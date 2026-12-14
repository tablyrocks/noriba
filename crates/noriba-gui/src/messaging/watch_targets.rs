//! Where the mirror watcher dials (spec 5.4 "`MirrorWatcher` のつなぎ方", 5.7 "送る側" and "枠").
//!
//! `WatchTargets` merges five sources of candidate addresses by `SocketAddrV4` (the roster's `addr`, the guard's
//! verified listeners, the guard's dial hints, mDNS IPv4 records, lookup answers of named peers) and hands out `Dial`s within the connecting
//! slots. It does no I/O and takes no guard counter that a dial does not own: the route / scope check is
//! `dial_lan`'s job at connect time, and the offer plan of a ticketed dial is built by the dial task right
//! before connecting (`ProjectGuard::offer_plan` consumes counters, so it is not called here).
//!
//! - **Candidate.** An address with the sources that name it, the instances that claim it (roster, verified
//!   listener and dial hint give one; an mDNS record does not) and its first-seen order. A candidate is
//!   *ticketed* while the guard holds a ticket of one of its claimants (`ProjectGuard::has_tickets`).
//!   `refresh` rebuilds the sources and claims every time; an address no source names any more is dropped.
//! - **Table cap.** 256 candidates. Over the cap the oldest candidate that is neither ticketed, nor a roster
//!   address, nor a named one goes; only when none is left the newest ones go. Silent-address records live in a
//!   separate map and survive eviction and re-insertion; the attempt stops and address backoff live in the guard.
//! - **Slots.** A `Dial` carries a `SlotToken`: while the `Dial` (or the token taken out of it) lives it holds a
//!   connecting slot, a per-IP slot, the address and, for a ticketed dial, its instance. At most
//!   `MAX_CONNECTING` connecting, of which `TICKETED_RESERVE` only for ticketed candidates; one per IP plus one
//!   more for a ticketed candidate; one per ticketed instance (its newest verified address first); never two to
//!   one `SocketAddrV4`. IPs are served round-robin across calls. Connecting plus live sessions never pass
//!   `MAX_SESSIONS`.
//! - **Bare dials.** They reserve the send budget at selection (the `Dial` carries the `SendLease`; dropping the
//!   `Dial` refunds it). No budget: the candidate is skipped and takes no slot. A bare candidate at a stopped
//!   address (`address_paused`) is dialled only when `take_hourly_retry` grants the shared right (the `Dial` is
//!   then marked `hourly_retry`); a ticketed candidate is dialled at a stopped address.
//! - **Skips for both kinds** (`Round::dialable`, checked before any lease or the hourly right is taken): an
//!   address in flight; a candidate named by an instance with a live session (`set_live`); the remembered second
//!   address of a live instance (`remember_other_address`, forgotten when the instance stops being live); a
//!   silent address (`on_silent`: 5 s doubling to 10 min); an unreachable one (`on_unreachable`: the
//!   `mirror_watch::BACKOFF` ladder), both reset by `on_proved`; and an address in the guard's ticketed
//!   backoff (`address_backoff`). Task 21b calls `set_live`, `remember_other_address`, `on_unreachable`,
//!   `on_silent` and `on_proved` as its sessions and dials end.
//! - **Order.** Per IP: ticketed candidates first, by the freshest claim (roster, then verified listeners newest
//!   first, then hints), then by first-seen order; bare candidates last.

use super::directory::DirectoryRow;
use super::guard::ProjectGuard;
use super::mirror_watch::BACKOFF;
use noriba_messaging::discovery::DiscoveredPeer;
use noriba_messaging::handshake::{InstanceId, SendLease};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddrV4};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Connecting dials at once (before the first hello); half are kept for ticketed candidates.
pub const MAX_CONNECTING: usize = 16;
/// The part of `MAX_CONNECTING` only a ticketed candidate may use.
pub const TICKETED_RESERVE: usize = MAX_CONNECTING / 2;
/// Live sessions plus connecting dials.
pub const MAX_SESSIONS: usize = 32;
/// Candidates kept.
pub const MAX_CANDIDATES: usize = 256;
/// `127.0.0.1:port` candidates one refresh makes from records that name this PC (the per-IP record cap of the
/// peer table does not count them: they carry no address of the record).
pub const MAX_SYNTHESIZED_LOOPBACK: usize = 16;
/// Claimants kept per candidate address.
const MAX_CLAIMS: usize = 4;
/// A silent address (connected, no msg2) waits this long first, then doubles up to `SILENT_MAX`.
const SILENT_FIRST: Duration = Duration::from_secs(5);
const SILENT_MAX: Duration = Duration::from_secs(10 * 60);
/// Records kept in each of the two backoff maps (`silent`, `unreachable`); over it the expired, then the
/// soonest-expiring ones go (`make_room`).
const BACKOFF_RECORD_CAP: usize = 1024;

/// Which sources name a candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sources(u8);

impl Sources {
    pub const DIRECTORY: Sources = Sources(1);
    pub const VERIFIED: Sources = Sources(2);
    pub const HINT: Sources = Sources(4);
    pub const MDNS: Sources = Sources(8);
    /// An address a lookup answer named (#375).
    pub const NAMED: Sources = Sources(16);

    pub fn contains(self, other: Sources) -> bool {
        self.0 & other.0 == other.0
    }

    fn with(self, other: Sources) -> Sources {
        Sources(self.0 | other.0)
    }
}

/// An instance that claims a candidate address; the lower `prio`, the fresher the claim (roster first, then
/// verified listeners newest first, then dial hints newest first).
#[derive(Debug, Clone, Copy)]
struct Claim {
    instance: InstanceId,
    prio: u32,
}

struct Candidate {
    addr: SocketAddrV4,
    /// First-seen order, kept across refreshes while the address stays a candidate.
    order: u64,
    sources: Sources,
    claims: Vec<Claim>,
}

#[derive(Default)]
struct IpSlots {
    bare: usize,
    total: usize,
}

/// The ledger of in-flight dials.
#[derive(Default)]
struct Slots {
    connecting: usize,
    bare: usize,
    by_ip: HashMap<Ipv4Addr, IpSlots>,
    addrs: HashSet<SocketAddrV4>,
    instances: HashSet<InstanceId>,
}

impl Slots {
    /// Whether a dial of this kind to `addr` fits the connecting, reserve and per-IP limits (the address and
    /// the instance are checked by the caller).
    fn can_take(&self, addr: SocketAddrV4, ticketed: bool) -> bool {
        if self.connecting >= MAX_CONNECTING {
            return false;
        }
        let ip = self.by_ip.get(addr.ip());
        let (ip_bare, ip_total) = ip.map_or((0, 0), |s| (s.bare, s.total));
        if ip_total >= 2 {
            return false;
        }
        ticketed || (self.bare < MAX_CONNECTING - TICKETED_RESERVE && ip_bare == 0)
    }

    fn take(&mut self, addr: SocketAddrV4, instance: Option<InstanceId>) {
        let bare = instance.is_none();
        self.connecting += 1;
        self.bare += usize::from(bare);
        let ip = self.by_ip.entry(*addr.ip()).or_default();
        ip.total += 1;
        ip.bare += usize::from(bare);
        self.addrs.insert(addr);
        if let Some(i) = instance {
            self.instances.insert(i);
        }
    }

    fn release(&mut self, addr: SocketAddrV4, instance: Option<InstanceId>) {
        let bare = instance.is_none();
        self.connecting = self.connecting.saturating_sub(1);
        self.bare = self.bare.saturating_sub(usize::from(bare));
        if let Some(ip) = self.by_ip.get_mut(addr.ip()) {
            ip.total = ip.total.saturating_sub(1);
            ip.bare = ip.bare.saturating_sub(usize::from(bare));
            if ip.total == 0 {
                self.by_ip.remove(addr.ip());
            }
        }
        self.addrs.remove(&addr);
        if let Some(i) = instance {
            self.instances.remove(&i);
        }
    }
}

/// Holds the slots of one dial until dropped. Dropping takes the slots lock, so never drop a `Dial` while
/// holding the guard's lock (the order is slots, then guard; see `WatchTargets::next_dials`).
struct SlotToken {
    slots: Arc<Mutex<Slots>>,
    addr: SocketAddrV4,
    instance: Option<InstanceId>,
}

impl Drop for SlotToken {
    fn drop(&mut self) {
        self.slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .release(self.addr, self.instance);
    }
}

/// One dial `next_dials` chose. Dropping it frees its connecting, per-IP, address and instance slots and
/// refunds a bare dial's send lease; the dial task keeps it until the connection has reached its hello (or
/// failed).
pub struct Dial {
    pub addr: SocketAddrV4,
    /// `Some` for a ticketed dial: the peer whose tickets the dial task offers (`offer_plan`), who is expected
    /// at `addr`. `None` for a bare dial, which expects no instance.
    pub instance: Option<InstanceId>,
    /// The send-budget lease of a bare dial (taken at selection); a ticketed dial has none.
    pub lease: Option<Box<dyn SendLease>>,
    /// The dial uses the shared hourly retry of a stopped address; report it to `on_initiator_end`.
    pub hourly_retry: bool,
    _slot: SlotToken,
}

/// An address that could not be connected to: `failures` runs in a row; the next try is allowed at `until`.
#[derive(Clone, Copy)]
struct Unreachable {
    failures: usize,
    until: Instant,
}

#[derive(Clone, Copy)]
struct Silent {
    delay: Duration,
    until: Instant,
}

/// What `evaluate` decided about one candidate.
enum Verdict {
    /// Not dialled in this call, whatever the slots are.
    Skip,
    /// Would be dialled but the slots are full.
    Blocked,
    Take(Dial),
}

/// Sort key of a candidate within its IP: the freshest claim of a ticketed claimant (`u32::MAX` for a bare
/// candidate, so every ticketed candidate comes before every bare one), then the older candidate.
type DialKey = (u32, u64, SocketAddrV4);

/// What one `next_dials` call knows while it walks the candidates.
struct Round<'a> {
    now: Instant,
    guard: &'a ProjectGuard,
    silent: &'a HashMap<SocketAddrV4, Silent>,
    unreachable: &'a HashMap<SocketAddrV4, Unreachable>,
    live: &'a HashMap<InstanceId, usize>,
    others: &'a HashMap<SocketAddrV4, InstanceId>,
    slots_arc: &'a Arc<Mutex<Slots>>,
    /// Whether the guard holds a ticket of an instance, asked once per call.
    held: HashMap<InstanceId, bool>,
    /// The address each ticketed instance may be dialled at in this call.
    chosen: HashMap<InstanceId, SocketAddrV4>,
    /// The send budget ran out in this call: every later bare candidate is skipped.
    budget_empty: bool,
}

impl Round<'_> {
    fn has_tickets(&mut self, instance: &InstanceId) -> bool {
        let guard = self.guard;
        *self
            .held
            .entry(*instance)
            .or_insert_with(|| guard.has_tickets(instance))
    }

    /// Not skipped outright, whatever the slots are: not in flight, not silent or unreachable, not in the
    /// ticketed address backoff, not the remembered other address of a live instance and not named by a live
    /// instance. Everything that can refuse an address is checked here, before a lease or the hourly right is
    /// taken.
    fn dialable(&self, c: &Candidate, slots: &Slots) -> bool {
        let addr = c.addr;
        !slots.addrs.contains(&addr)
            && !self.others.contains_key(&addr)
            && !c
                .claims
                .iter()
                .any(|cl| self.live.contains_key(&cl.instance))
            && !self.silent.get(&addr).is_some_and(|s| s.until > self.now)
            && !self
                .unreachable
                .get(&addr)
                .is_some_and(|u| u.until > self.now)
            && self.guard.address_backoff(addr).is_none()
    }

    /// Decides one candidate; `slots` is the locked ledger of `slots_arc`.
    fn evaluate(&mut self, c: &Candidate, slots: &mut Slots) -> Verdict {
        let addr = c.addr;
        if !self.dialable(c, slots) {
            return Verdict::Skip;
        }
        let mut ticketed_claims: Vec<Claim> = Vec::new();
        for cl in &c.claims {
            if self.has_tickets(&cl.instance) {
                ticketed_claims.push(*cl);
            }
        }
        ticketed_claims.sort_unstable_by_key(|cl| cl.prio);
        let instance = if ticketed_claims.is_empty() {
            None
        } else {
            // A ticketed address that is not its instance's chosen one is an older address of it: skipped.
            match ticketed_claims
                .iter()
                .find(|cl| self.chosen.get(&cl.instance) == Some(&addr))
            {
                Some(cl) => Some(cl.instance),
                None => return Verdict::Skip,
            }
        };
        if !slots.can_take(addr, instance.is_some()) {
            return Verdict::Blocked;
        }
        let mut lease = None;
        let mut hourly_retry = false;
        if instance.is_none() {
            if self.budget_empty {
                return Verdict::Skip;
            }
            let paused = self.guard.address_paused(addr).is_some();
            let Some(l) = self.guard.try_send_lease() else {
                self.budget_empty = true;
                return Verdict::Skip;
            };
            if paused {
                // Only looked at here: the dial takes the right when it connects (`bare_step`).
                if !self.guard.hourly_retry_due(addr) {
                    drop(l); // refunds the lease
                    return Verdict::Skip;
                }
                hourly_retry = true;
            }
            lease = Some(l);
        }
        slots.take(addr, instance);
        Verdict::Take(Dial {
            addr,
            instance,
            lease,
            hourly_retry,
            _slot: SlotToken {
                slots: Arc::clone(self.slots_arc),
                addr,
                instance,
            },
        })
    }
}

pub struct WatchTargets {
    candidates: HashMap<SocketAddrV4, Candidate>,
    next_order: u64,
    slots: Arc<Mutex<Slots>>,
    silent: HashMap<SocketAddrV4, Silent>,
    /// Addresses that could not be reached (`Io`), on the connection backoff ladder.
    unreachable: HashMap<SocketAddrV4, Unreachable>,
    /// Instances with a Connecting or Usable mirror session, with how many sessions of each are counted.
    live: HashMap<InstanceId, usize>,
    /// Second addresses of a live instance (closed and remembered): left alone while it lives.
    others: HashMap<SocketAddrV4, InstanceId>,
    /// The IP of the last dial handed out: the next call starts after it.
    cursor: Option<Ipv4Addr>,
    /// This PC as an mDNS record can name it (host name, own addresses, own listener port); empty until set.
    local: LocalPc,
}

/// This PC as an mDNS record can name it: what `WatchTargets::refresh` needs to tell a record of a peer on this
/// very PC from one of another PC (spec 5.4 "つなぐアドレスの範囲": a candidate that points at this PC is
/// dialled at `127.0.0.1`; restores the rule of `host.rs:382-384` on main).
#[derive(Clone, Debug, Default)]
pub struct LocalPc {
    /// This PC's host name, as it goes into the TXT `host` of its records and into its `Hello`.
    pub host: String,
    /// The port of this host's own messaging listener: a record on it is this host itself.
    pub listen_port: u16,
    /// The addresses of this PC's interfaces, IPv4 and IPv6 (loopback is recognised without being listed).
    pub addrs: HashSet<IpAddr>,
}

impl LocalPc {
    /// Whether `ip` is this PC: loopback or one of its interface addresses.
    fn owns(&self, ip: &IpAddr) -> bool {
        ip.is_loopback() || self.addrs.contains(ip)
    }

    /// Whether `peer`'s record names this PC: its TXT host equals ours (a same-PC peer may list only adapters we
    /// cannot route to), or any of its addresses, IPv4 or IPv6, is one of ours.
    fn names(&self, peer: &DiscoveredPeer) -> bool {
        (!self.host.is_empty() && peer.host.eq_ignore_ascii_case(&self.host))
            || peer.addresses.iter().any(|a| self.owns(a))
    }
}

impl Default for WatchTargets {
    fn default() -> Self {
        Self::new()
    }
}

/// Makes room in a backoff map before `addr` is inserted: at `BACKOFF_RECORD_CAP`, the expired records go,
/// then the soonest-expiring one.
fn make_room<T>(
    map: &mut HashMap<SocketAddrV4, T>,
    addr: SocketAddrV4,
    now: Instant,
    until: impl Fn(&T) -> Instant,
) {
    if map.len() < BACKOFF_RECORD_CAP || map.contains_key(&addr) {
        return;
    }
    map.retain(|_, r| until(r) > now);
    if map.len() >= BACKOFF_RECORD_CAP
        && let Some(soonest) = map.iter().min_by_key(|(_, r)| until(r)).map(|(a, _)| *a)
    {
        map.remove(&soonest);
    }
}

/// An mDNS address that can never be a peer. Loopback stays: a candidate naming the own PC is dialled at
/// `127.0.0.1` by `dial_lan`, which alone judges scope.
pub(super) fn undialable(ip: Ipv4Addr) -> bool {
    ip.is_unspecified() || ip.is_multicast() || ip.is_broadcast()
}

impl WatchTargets {
    pub fn new() -> Self {
        Self {
            candidates: HashMap::new(),
            next_order: 0,
            slots: Arc::new(Mutex::new(Slots::default())),
            silent: HashMap::new(),
            unreachable: HashMap::new(),
            live: HashMap::new(),
            others: HashMap::new(),
            cursor: None,
            local: LocalPc::default(),
        }
    }

    /// Tells the table which PC it runs on, so that `refresh` can dial a record of a peer on this PC at
    /// `127.0.0.1` (spec 5.4 "つなぐアドレスの範囲", `今と同じ: host.rs:382-384`; spec 6). The watcher renews
    /// it as the interfaces change.
    pub fn set_local(&mut self, local: LocalPc) {
        self.local = local;
    }

    fn lock_slots(&self) -> std::sync::MutexGuard<'_, Slots> {
        self.slots.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Rebuilds the candidates from the five sources: the roster's `addr`, the guard's verified listeners
    /// (24 h with tickets), its dial hints, the IPv4 addresses of the mDNS records (without a port 0,
    /// unspecified, multicast and broadcast ones) and the addresses `named` lookup answers gave (`NAMED`, never
    /// evicted by the cap like a roster address). The scope check is made at dial time.
    ///
    /// An mDNS record that names this PC (its TXT host is ours, or any address of it, IPv4 or IPv6, is loopback or
    /// one of our interface addresses, see `set_local`): this PC's addresses of the record fold into one
    /// `127.0.0.1:port` candidate (a loopback address of the record already is that candidate), and its other IPv4
    /// addresses stay candidates. So a same-PC peer whose record lists only IPv6 or adapters we cannot route to
    /// is still reached (spec 5.4 "つなぐアドレスの範囲", `今と同じ: host.rs:382-384`, and spec 6). A record on
    /// our own listener port gives nothing. This refines source (4) "the IPv4 addresses of the record" of
    /// spec 5.4.
    ///
    /// When the sources name more than `MAX_CANDIDATES` addresses, the evicted ones come back with the next
    /// refresh as the newest, so the kept set rotates; memory stays bounded and protected candidates stay.
    pub fn refresh(
        &mut self,
        directory: &[DirectoryRow],
        guard: &ProjectGuard,
        mdns: &[DiscoveredPeer],
        named: &[SocketAddrV4],
    ) {
        let mut wanted: Vec<(SocketAddrV4, Sources, Vec<Claim>)> = Vec::new();
        let mut index: HashMap<SocketAddrV4, usize> = HashMap::new();
        let mut add = |addr: SocketAddrV4, source: Sources, instance: Option<(InstanceId, u32)>| {
            let i = *index.entry(addr).or_insert_with(|| {
                wanted.push((addr, Sources::default(), Vec::new()));
                wanted.len() - 1
            });
            let entry = &mut wanted[i];
            entry.1 = entry.1.with(source);
            if let Some((instance, prio)) = instance
                && entry.2.len() < MAX_CLAIMS
                && !entry.2.iter().any(|c| c.instance == instance)
            {
                entry.2.push(Claim { instance, prio });
            }
        };
        let mut prio = 0u32;
        let mut synthesized: HashSet<u16> = HashSet::new();
        for row in directory {
            add(row.addr, Sources::DIRECTORY, Some((row.instance, prio)));
            prio += 1;
        }
        for (instance, addr) in guard.verified_listeners() {
            add(addr, Sources::VERIFIED, Some((instance, prio)));
            prio += 1;
        }
        for (instance, addr) in guard.dial_hints() {
            add(addr, Sources::HINT, Some((instance, prio)));
            prio += 1;
        }
        for peer in mdns {
            if peer.port == 0 {
                continue;
            }
            // A record that names this PC is dialled at 127.0.0.1 once (`LocalPc::names`); its own listener's
            // record is this host itself and gives nothing. A loopback IPv4 address of the record already is that
            // candidate and stays as it is; an interface address of this PC is replaced by it; addresses of the
            // record that are not this PC's stay candidates.
            let on_this_pc = self.local.names(peer);
            let loopback_named = peer
                .addresses
                .iter()
                .any(|a| matches!(a, IpAddr::V4(v4) if v4.is_loopback()));
            if on_this_pc
                && (peer.port == self.local.listen_port
                    || noriba_messaging::route::is_other_project_listener(
                        self.local.listen_port,
                        peer.port,
                    ))
            {
                continue;
            }
            if on_this_pc
                && !loopback_named
                && (synthesized.contains(&peer.port)
                    || synthesized.len() < MAX_SYNTHESIZED_LOOPBACK)
            {
                synthesized.insert(peer.port);
                add(
                    SocketAddrV4::new(Ipv4Addr::LOCALHOST, peer.port),
                    Sources::MDNS,
                    None,
                );
            }
            for ip in &peer.addresses {
                if let IpAddr::V4(v4) = ip
                    && !undialable(*v4)
                    && !(on_this_pc && !v4.is_loopback() && self.local.addrs.contains(ip))
                {
                    add(SocketAddrV4::new(*v4, peer.port), Sources::MDNS, None);
                }
            }
        }
        watch_targets_named::merge(&mut add, named);

        let keep: HashSet<SocketAddrV4> = wanted.iter().map(|w| w.0).collect();
        self.candidates.retain(|addr, _| keep.contains(addr));
        for (addr, sources, claims) in wanted {
            match self.candidates.get_mut(&addr) {
                Some(c) => {
                    c.sources = sources;
                    c.claims = claims;
                }
                None => {
                    self.next_order += 1;
                    let order = self.next_order;
                    self.candidates.insert(
                        addr,
                        Candidate {
                            addr,
                            order,
                            sources,
                            claims,
                        },
                    );
                }
            }
        }
        self.enforce_cap(guard);
    }

    /// Drops the oldest unprotected candidates (neither ticketed, nor a roster address, nor a named one) down to the cap; if only
    /// protected ones are left over the cap, the newest of them go.
    fn enforce_cap(&mut self, guard: &ProjectGuard) {
        if self.candidates.len() <= MAX_CANDIDATES {
            return;
        }
        let mut held: HashMap<InstanceId, bool> = HashMap::new();
        let mut ticketed = |c: &Candidate| {
            c.claims.iter().any(|cl| {
                *held
                    .entry(cl.instance)
                    .or_insert_with(|| guard.has_tickets(&cl.instance))
            })
        };
        let mut unprotected: Vec<(u64, SocketAddrV4)> = Vec::new();
        let mut protected: Vec<(u64, SocketAddrV4)> = Vec::new();
        for c in self.candidates.values() {
            let keep = c.sources.contains(Sources::DIRECTORY)
                || c.sources.contains(Sources::NAMED)
                || ticketed(c);
            if keep {
                protected.push((c.order, c.addr));
            } else {
                unprotected.push((c.order, c.addr));
            }
        }
        unprotected.sort_unstable();
        protected.sort_unstable_by_key(|p| Reverse(p.0));
        let excess = self.candidates.len() - MAX_CANDIDATES;
        let victims = unprotected
            .into_iter()
            .map(|(_, a)| a)
            .chain(protected.into_iter().map(|(_, a)| a))
            .take(excess);
        for addr in victims.collect::<Vec<_>>() {
            self.candidates.remove(&addr);
        }
    }

    /// The dials to start now: see the module docs for the rules. `live_sessions` counts the mirror sessions
    /// that are up; the connecting dials are counted by `WatchTargets` itself (its live `Dial`s).
    ///
    /// Lock order: this holds the slots lock while it calls the guard (and refunds a lease under it), so the
    /// order is slots, then guard. Never take the slots lock (drop a `Dial`, call `connecting`) while holding
    /// the guard's lock.
    pub fn next_dials(
        &mut self,
        now: Instant,
        guard: &ProjectGuard,
        live_sessions: usize,
    ) -> Vec<Dial> {
        if live_sessions >= MAX_SESSIONS {
            return Vec::new();
        }
        let slots_arc = Arc::clone(&self.slots);
        let mut slots = slots_arc.lock().unwrap_or_else(PoisonError::into_inner);
        let mut round = Round {
            now,
            guard,
            silent: &self.silent,
            unreachable: &self.unreachable,
            live: &self.live,
            others: &self.others,
            slots_arc: &slots_arc,
            held: HashMap::new(),
            chosen: HashMap::new(),
            budget_empty: false,
        };

        // Per IP, the candidates in dial order: ticketed first, then the fresher claim, then the older one.
        // Per ticketed instance, its best address (the freshest claim that is not skipped outright).
        let mut by_ip: BTreeMap<Ipv4Addr, Vec<DialKey>> = BTreeMap::new();
        let mut per_instance: HashMap<InstanceId, Vec<(u32, u64, &Candidate)>> = HashMap::new();
        for c in self.candidates.values() {
            let mut best: Option<u32> = None;
            for cl in &c.claims {
                if round.has_tickets(&cl.instance) {
                    best = Some(best.map_or(cl.prio, |b| b.min(cl.prio)));
                    per_instance
                        .entry(cl.instance)
                        .or_default()
                        .push((cl.prio, c.order, c));
                }
            }
            by_ip.entry(*c.addr.ip()).or_default().push((
                best.unwrap_or(u32::MAX),
                c.order,
                c.addr,
            ));
        }
        for (instance, mut list) in per_instance {
            list.sort_unstable_by_key(|l| (l.0, l.1));
            if slots.instances.contains(&instance) {
                continue;
            }
            if let Some((_, _, c)) = list.into_iter().find(|l| round.dialable(l.2, &slots)) {
                round.chosen.insert(instance, c.addr);
            }
        }
        let mut queues: Vec<(Ipv4Addr, VecDeque<SocketAddrV4>)> = by_ip
            .into_iter()
            .map(|(ip, mut list)| {
                list.sort_unstable();
                (ip, list.into_iter().map(|k| k.2).collect())
            })
            .collect();
        let start = self
            .cursor
            .and_then(|cur| queues.iter().position(|(ip, _)| *ip > cur))
            .unwrap_or(0);
        queues.rotate_left(start);

        let mut out: Vec<Dial> = Vec::new();
        loop {
            let mut progress = false;
            for (ip, queue) in &mut queues {
                if live_sessions + slots.connecting >= MAX_SESSIONS {
                    break;
                }
                while let Some(addr) = queue.front().copied() {
                    let Some(c) = self.candidates.get(&addr) else {
                        queue.pop_front();
                        continue;
                    };
                    match round.evaluate(c, &mut slots) {
                        Verdict::Skip => {
                            queue.pop_front();
                        }
                        Verdict::Blocked => break,
                        Verdict::Take(dial) => {
                            queue.pop_front();
                            self.cursor = Some(*ip);
                            out.push(dial);
                            progress = true;
                            break;
                        }
                    }
                }
            }
            if !progress {
                break;
            }
        }
        out
    }

    /// `addr` connected but no msg2 came: it waits 5 s, doubling to 10 min with every repeat, before it is
    /// dialled again (an old address with a silent peer must not hold the connecting slots).
    pub fn on_silent(&mut self, addr: SocketAddrV4, now: Instant) {
        make_room(&mut self.silent, addr, now, |s| s.until);
        let delay = self
            .silent
            .get(&addr)
            .map_or(SILENT_FIRST, |s| (s.delay * 2).min(SILENT_MAX));
        self.silent.insert(
            addr,
            Silent {
                delay,
                until: now + delay,
            },
        );
    }

    /// A Connecting or Usable mirror session of `instance` starts (`live`) or ends. Sessions are counted per
    /// instance, because one ends after a newer one of the same instance has started: while any is counted, none
    /// of its addresses (roster, verified, hint) is dialled, bare or ticketed. Only when the last one ends are
    /// the second addresses remembered for it forgotten. Task 21b calls this when a session starts and ends.
    pub fn set_live(&mut self, instance: InstanceId, live: bool) {
        if live {
            *self.live.entry(instance).or_insert(0) += 1;
            return;
        }
        let Some(n) = self.live.get_mut(&instance) else {
            return;
        };
        *n -= 1;
        if *n == 0 {
            self.live.remove(&instance);
            self.others.retain(|_, i| *i != instance);
        }
    }

    /// A second address of the live `instance` was closed and remembered (spec 5.4 "同じ相手への接続の選び方"):
    /// it is left alone while the instance lives. Ignored when the instance is not live. Task 21b calls this
    /// when it closes such a connection.
    pub fn remember_other_address(&mut self, addr: SocketAddrV4, instance: InstanceId) -> bool {
        if self.live.contains_key(&instance) {
            self.others.insert(addr, instance);
            return true;
        }
        false
    }

    /// `addr` could not be connected to (`Io`: unreachable, EOF): it waits as the mirror connection does
    /// (`mirror_watch::BACKOFF`: 5 s, 10 s, 20 s, then 60 s) before it is dialled again. Task 21b calls this
    /// for an `Io` end of a dial.
    pub fn on_unreachable(&mut self, addr: SocketAddrV4, now: Instant) {
        make_room(&mut self.unreachable, addr, now, |u| u.until);
        let failures = self.unreachable.get(&addr).map_or(0, |u| u.failures) + 1;
        let wait = BACKOFF[(failures - 1).min(BACKOFF.len() - 1)];
        self.unreachable.insert(
            addr,
            Unreachable {
                failures,
                until: now + wait,
            },
        );
    }

    /// Whether `addr` waits on the connection backoff after an `Io` end (`on_unreachable`) at `now`.
    pub fn is_unreachable(&self, addr: SocketAddrV4, now: Instant) -> bool {
        self.unreachable.get(&addr).is_some_and(|u| u.until > now)
    }

    /// How many `Io` ends the connection backoff of `addr` has counted (0: none).
    pub fn unreachable_failures(&self, addr: SocketAddrV4) -> usize {
        self.unreachable.get(&addr).map_or(0, |u| u.failures)
    }

    /// Whether `addr` waits after a connect that got no msg2 (`on_silent`) at `now`.
    pub fn is_silent(&self, addr: SocketAddrV4, now: Instant) -> bool {
        self.silent.get(&addr).is_some_and(|s| s.until > now)
    }

    /// A CPace succeeded at `addr`: its silence and unreachable records are forgotten.
    pub fn on_proved(&mut self, addr: SocketAddrV4) {
        self.silent.remove(&addr);
        self.unreachable.remove(&addr);
    }

    /// Candidates in the table.
    pub fn candidate_count(&self) -> usize {
        self.candidates.len()
    }

    /// The sources that name `addr`, if it is a candidate.
    pub fn sources_of(&self, addr: SocketAddrV4) -> Option<Sources> {
        self.candidates.get(&addr).map(|c| c.sources)
    }

    /// Dials in flight (their `Dial` is alive).
    pub fn connecting(&self) -> usize {
        self.lock_slots().connecting
    }

    /// Dials in flight to an address `skip` does not name (the host's own listener): every one counts, whoever
    /// claims the address, because the list grace waits for any of them (spec 5.4).
    pub fn dials_in_flight(&self, skip: &dyn Fn(SocketAddrV4) -> bool) -> usize {
        let in_flight = self.lock_slots().addrs.clone();
        in_flight.into_iter().filter(|a| !skip(*a)).count()
    }

    /// The candidates nobody has authenticated, for the footer of `msg list` (spec 5.4). Read-only: it takes no
    /// lease, no slot and no hourly right. A candidate counts unless `skip` names its address (the roster holds
    /// it, or it is this host's own listener) or a source proved it (the roster or the guard's verified
    /// listeners). Each counted candidate falls in at most one bucket, first match wins: a dial in flight
    /// (`connecting`), an attempt stop (`attempt_stop`), or an empty send budget that no stop explains
    /// (`budget_wait`); the rest are only in `total`.
    ///
    /// Lock order: the slots lock is released before the guard is asked.
    pub fn unauthenticated_summary(
        &self,
        guard: &ProjectGuard,
        skip: &dyn Fn(SocketAddrV4) -> bool,
    ) -> CandidateSummary {
        let in_flight = self.lock_slots().addrs.clone();
        let budget_empty = guard.send_budget_empty();
        let mut s = CandidateSummary::default();
        for c in self.candidates.values() {
            if c.sources.contains(Sources::DIRECTORY)
                || c.sources.contains(Sources::VERIFIED)
                || skip(c.addr)
            {
                continue;
            }
            s.total += 1;
            if in_flight.contains(&c.addr) {
                s.connecting += 1;
            } else if guard.address_paused(c.addr).is_some() {
                s.attempt_stop += 1;
            } else if budget_empty {
                s.budget_wait += 1;
            }
        }
        s
    }
}

/// What `unauthenticated_summary` counted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CandidateSummary {
    /// Candidates no one has authenticated.
    pub total: usize,
    /// Of them: the address has an attempt stop.
    pub attempt_stop: usize,
    /// Of them: waiting for the send budget.
    pub budget_wait: usize,
    /// Of them: a dial is in flight.
    pub connecting: usize,
}

#[path = "watch_targets_named.rs"]
mod watch_targets_named;

#[cfg(test)]
#[path = "watch_targets_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "watch_targets_summary_tests.rs"]
mod summary_tests;

#[cfg(test)]
#[path = "watch_targets_local_tests.rs"]
mod local_tests;
