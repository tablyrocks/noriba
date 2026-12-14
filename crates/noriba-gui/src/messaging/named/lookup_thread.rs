//! The lookup thread of the named-peer service (#375, spec 5.3 / 4): it owns the UDP socket, answers the queries
//! and probes of named peers, probes every named PC and asks it for the listener port of this PC's projects, and
//! publishes the answers and the states (the PC layer from the probes, the per-tag layer from the queries).
//!
//! Security rules kept here: a datagram is only ever a query or probe (handed to the responder) or an answer or
//! probe answer (handed to the asker), nothing is forwarded and an answer is never answered; names go to no log;
//! no lock is held across a socket call; a failed bind is retried on a back-off and never blocks.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use noriba_messaging::lookup::{
    Asker, AskerEvent, Kind, QUERY_LEN, Query, Responder, Tag, kind_of,
};
use noriba_messaging::named::{NameState, NamedScope};
use noriba_messaging::route::{DialTarget, IfaceV4, NetView, check_route, named_route};

use super::datagram::Datagram;
use super::hub::{LookupNameState, NameStatus, PortState, TagLookup, lock};
use super::service::Shared;

/// The least time between two tails (target / send / publish work) while datagrams keep arriving.
const BUSY_TAIL_GAP: Duration = Duration::from_millis(10);

/// Receive errors in a row after which the socket is dropped and bound again.
const MAX_RECV_ERRORS: u32 = 5;

/// A query or probe that goes unanswered this many times in a row ages an answer out and, for a probe, makes the
/// name's PC state `NoAnswer` (for a query on a reachable PC, the tag `NotThere`).
const NO_ANSWER_AFTER: u32 = 2;

type Key = (Ipv4Addr, Tag);

/// Whether a datagram to `ip:port` may leave now (spec 5.3, v5): the route to a named address is the tunnel (or,
/// for an address of an own subnet, the LAN by the same longest-prefix rule a dial uses). One rule for the
/// queries this PC sends and the answers it gives, so neither goes out of a network where a stranger may hold the
/// same `100.x` address.
fn named_send_ok(
    ip: Ipv4Addr,
    port: u16,
    ifaces: &[IfaceV4],
    net: &dyn NetView,
    scope: &NamedScope,
) -> bool {
    match named_route(SocketAddrV4::new(ip, port), ifaces, net, scope) {
        Some(Ok(DialTarget::Named(_))) => true,
        Some(Ok(lan @ DialTarget::Lan(_))) => check_route(lan, ifaces, net).is_ok(),
        _ => false,
    }
}

struct Bound {
    dgram: Arc<dyn Datagram>,
    port: u16,
}

struct Lookup {
    shared: Arc<Shared>,
    socket: Option<Bound>,
    asker: Asker,
    responder: Responder,
    /// The port each answered (ip, tag) gave. The hub's copy is derived from this.
    answers: BTreeMap<Key, u16>,
    /// Queries sent to an (ip, tag) since it last answered.
    unanswered: HashMap<Key, u32>,
    /// The (ip, tag) pairs that are asked, and the IPs among them (`NoTunnel` is every other resolved IP). Every
    /// routable IP is probed (`probe_ips`, in order) whether or not this PC has a tag.
    targets: Vec<Key>,
    routable: HashSet<Ipv4Addr>,
    probe_ips: Vec<Ipv4Addr>,
    /// This PC's tags at the last refresh, for the per-tag states.
    tags: Vec<Tag>,
    /// The IPs whose last probe was answered, and the probes sent to an IP since it last answered one.
    reachable: HashSet<Ipv4Addr>,
    probe_missed: HashMap<Ipv4Addr, u32>,
    /// The names the resolve thread last published.
    names: Vec<(String, NameState)>,
    /// Consecutive failed receives; a socket that keeps failing is dropped so the bind back-off takes over.
    recv_errors: u32,
    seen_config: u64,
    seen_generation: u64,
    seen_poke: u64,
    seen_signal: u64,
    next_bind: Option<Instant>,
    bind_failures: usize,
    last_targets: Option<Instant>,
    last_tail: Option<Instant>,
    /// What the hub holds for each tag, so it is only written when it changes.
    published: HashMap<Tag, Vec<(SocketAddrV4, String)>>,
    dirty: bool,
}

pub(super) fn run(shared: Arc<Shared>) {
    let mut lookup = Lookup::new(shared);
    while !lookup.shared.shutdown.load(Ordering::Acquire) {
        lookup.turn();
    }
}

impl Lookup {
    fn new(shared: Arc<Shared>) -> Self {
        Self {
            shared,
            socket: None,
            asker: Asker::new(),
            responder: Responder::new(),
            answers: BTreeMap::new(),
            unanswered: HashMap::new(),
            targets: Vec::new(),
            routable: HashSet::new(),
            probe_ips: Vec::new(),
            tags: Vec::new(),
            reachable: HashSet::new(),
            probe_missed: HashMap::new(),
            names: Vec::new(),
            recv_errors: 0,
            seen_config: 0,
            seen_generation: 0,
            seen_poke: 0,
            seen_signal: 0,
            next_bind: None,
            bind_failures: 0,
            last_targets: None,
            last_tail: None,
            published: HashMap::new(),
            dirty: true,
        }
    }

    fn turn(&mut self) {
        let now = Instant::now();
        // A session that ended is re-asked at once, whether or not any name is configured (the queue is bounded).
        for lost in self.shared.hub.take_lost() {
            let ip = *lost.ip();
            // The peer may be restarting, so the poked ask is likely to go unanswered. Its answers no longer
            // count as "connected": the ask is scheduled on the short back-off (not the 300 s of a connected
            // peer). The answer goes when that ask is sent and comes back if the peer answers it.
            for key in self
                .answers
                .keys()
                .filter(|(answer_ip, _)| *answer_ip == ip)
            {
                let missed = self.unanswered.entry(*key).or_default();
                *missed = (*missed).max(NO_ANSWER_AFTER - 1);
            }
            // The same for the probe: a PC that was reachable is probed at once, and ages out if it stays silent.
            if self.reachable.contains(&ip) {
                let missed = self.probe_missed.entry(ip).or_default();
                *missed = (*missed).max(NO_ANSWER_AFTER - 1);
            }
            self.asker.poke(Some(ip));
        }
        let (config, config_count) = lock(&self.shared.config).clone();
        if config.peers.is_empty() {
            self.stop();
            self.shared
                .signal
                .wait(&mut self.seen_signal, self.shared.intervals.idle_turn);
            return;
        }
        if config_count != self.seen_config {
            self.seen_config = config_count;
            self.asker.poke(None);
            self.dirty = true;
        }
        {
            let out = lock(&self.shared.resolved);
            if out.generation != self.seen_generation {
                self.seen_generation = out.generation;
                self.names = out.names.clone();
                self.dirty = true;
            }
            if out.poke != self.seen_poke {
                self.seen_poke = out.poke;
                self.asker.poke(None);
                self.dirty = true;
            }
        }
        self.ensure_socket(config.lookup_port, now);
        let received = self.receive(config.lookup_port, now);
        let busy = received
            && self
                .last_tail
                .is_some_and(|t| now.saturating_duration_since(t) < BUSY_TAIL_GAP);
        if !busy {
            self.tail(&config.peers, config.lookup_port, now);
        }
    }

    /// No name is configured: close the socket and forget everything the lookup learned.
    fn stop(&mut self) {
        self.socket = None;
        self.next_bind = None;
        self.bind_failures = 0;
        self.asker = Asker::new();
        self.responder = Responder::new();
        self.answers.clear();
        self.unanswered.clear();
        self.targets.clear();
        self.routable.clear();
        self.probe_ips.clear();
        self.tags.clear();
        self.reachable.clear();
        self.probe_missed.clear();
        self.last_targets = None;
        self.seen_config = 0;
        self.dirty = true;
        self.publish_answers(&[]);
        // The hub ignores a write that equals what it holds, so repeating this every idle turn costs nothing.
        self.shared.hub.set_states(Vec::new(), PortState::Off);
    }

    /// Binds the lookup port (rebinding when the port changed); a refusal is retried on the back-off.
    fn ensure_socket(&mut self, port: u16, now: Instant) {
        if self.socket.as_ref().is_some_and(|b| b.port != port) {
            self.socket = None;
            self.next_bind = None;
            self.bind_failures = 0;
            self.asker.poke(None);
            self.dirty = true;
        }
        if self.socket.is_some() || self.next_bind.is_some_and(|t| now < t) {
            return;
        }
        match self.shared.seams.bind.bind(port) {
            Ok(dgram) => {
                self.socket = Some(Bound { dgram, port });
                self.next_bind = None;
                self.bind_failures = 0;
                self.asker.poke(None);
                tracing::info!(port, "named-peer lookup port bound");
            }
            Err(e) => {
                let backoff = &self.shared.intervals.bind_backoff;
                let wait = backoff[self.bind_failures.min(backoff.len() - 1)];
                self.bind_failures += 1;
                self.next_bind = Some(now + wait);
                tracing::warn!(port, kind = ?e.kind(), "named-peer lookup port bind failed");
            }
        }
        self.dirty = true;
    }

    /// Waits up to one receive timeout for a datagram and handles it. True when one arrived.
    fn receive(&mut self, port: u16, now: Instant) -> bool {
        let timeout = self.shared.intervals.recv_timeout;
        let Some(dgram) = self.socket.as_ref().map(|b| b.dgram.clone()) else {
            self.shared.signal.wait(&mut self.seen_signal, timeout);
            return false;
        };
        // One byte more than a query: a longer datagram shows as longer than any valid one and is dropped.
        let mut buf = [0u8; QUERY_LEN + 1];
        match dgram.recv_from(&mut buf, timeout) {
            Ok(Some((n, src))) => {
                self.recv_errors = 0;
                self.handle(&*dgram, &buf[..n], src, port, now);
                true
            }
            Ok(None) => {
                self.recv_errors = 0;
                false
            }
            Err(_) => {
                // The socket is unusable for now: wait instead of spinning, and after a few failures in a row
                // drop it so that the bind back-off takes over.
                self.recv_errors += 1;
                if self.recv_errors >= MAX_RECV_ERRORS {
                    self.socket = None;
                    self.recv_errors = 0;
                    // The bind back-off sequence goes on from where it was: a socket that keeps failing right
                    // after a successful bind must not restart it at the shortest wait.
                    let backoff = &self.shared.intervals.bind_backoff;
                    let wait = backoff[self.bind_failures.min(backoff.len() - 1)];
                    self.bind_failures += 1;
                    self.next_bind = Some(now + wait);
                    self.dirty = true;
                    tracing::warn!(
                        port,
                        "named-peer lookup socket dropped after receive errors"
                    );
                }
                self.shared.signal.wait(&mut self.seen_signal, timeout);
                false
            }
        }
    }

    /// A query or probe goes to the responder, an answer or probe answer to the asker, anything else is dropped.
    fn handle(
        &mut self,
        dgram: &dyn Datagram,
        datagram: &[u8],
        src: SocketAddrV4,
        port: u16,
        now: Instant,
    ) {
        match kind_of(datagram) {
            Some(Kind::Query | Kind::Probe) => {
                let scope = self.shared.hub.scope();
                let port_of = &*self.shared.seams.port_of;
                if let Some(answer) =
                    self.responder
                        .decide(*src.ip(), datagram, &scope, port_of, now)
                {
                    // Only where a query of ours would go too, judged now; an unreadable interface table is no
                    // route (fail closed). A failed send is nothing to act on: the asker simply does not hear back.
                    let net = &*self.shared.seams.net;
                    if net
                        .interfaces()
                        .is_ok_and(|ifaces| named_send_ok(*src.ip(), port, &ifaces, net, &scope))
                    {
                        let _ = dgram.send_to(&answer, src);
                    }
                }
            }
            Some(Kind::Answer | Kind::ProbeAnswer) => {
                match self.asker.accept(src, port, datagram) {
                    Some(AskerEvent::Answered {
                        ip,
                        tag,
                        port: peer_port,
                    }) if peer_port != 0 => {
                        self.answers.insert((ip, tag), peer_port);
                        self.unanswered.remove(&(ip, tag));
                        self.dirty = true;
                    }
                    Some(AskerEvent::ProbeAnswered { ip }) => {
                        // A PC that was silent and answers again: the queries that went unanswered meanwhile say
                        // nothing about its projects (spec 5.3), so they are forgotten (answers stay) and the tags are
                        // asked at once instead of after the back-off.
                        if self.reachable.insert(ip) {
                            self.unanswered.retain(|(k_ip, _), _| *k_ip != ip);
                            self.asker.poke(Some(ip));
                        }
                        self.probe_missed.remove(&ip);
                        self.dirty = true;
                    }
                    _ => {}
                }
            }
            None => {}
        }
    }

    /// The work of one turn after the receive: routes, queries and the states the hub shows.
    fn tail(&mut self, peers: &[String], port: u16, now: Instant) {
        let refresh = self.shared.intervals.target_refresh;
        if self.dirty
            || self
                .last_targets
                .is_none_or(|t| now.saturating_duration_since(t) >= refresh)
        {
            self.refresh_targets(peers, port);
            self.last_targets = Some(now);
            self.dirty = false;
            self.publish_all(peers);
        }
        if let Some(dgram) = self.socket.as_ref().map(|b| b.dgram.clone()) {
            let (answers, unanswered) = (&self.answers, &self.unanswered);
            let (reachable, probe_missed) = (&self.reachable, &self.probe_missed);
            // The probe goes first, so a PC with many tags is not left without its state while the queries wait out
            // the 50 ms spacing. Like the query, the one that will age the state out is scheduled as not answered.
            let mut due = self.asker.due_probes(now, &self.probe_ips, &|ip| {
                let missed = probe_missed.get(&ip).copied().unwrap_or(0);
                reachable.contains(&ip) && missed + 1 < NO_ANSWER_AFTER
            });
            // The ask that will age an answer out (it is the NO_ANSWER_AFTER-th unanswered one) is scheduled as
            // not connected, so once the answer drops the next ask already follows the short back-off.
            due.extend(self.asker.due(now, &self.targets, &|ip, tag| {
                let missed = unanswered.get(&(ip, *tag)).copied().unwrap_or(0);
                answers.contains_key(&(ip, *tag)) && missed + 1 < NO_ANSWER_AFTER
            }));
            // The route is judged again right before each send: the target table below can be 500 ms old, and
            // older after a sleep. One read of the interfaces serves the whole tail; unreadable means no send.
            let shared = self.shared.clone();
            let scope = shared.hub.scope();
            let net = &*shared.seams.net;
            let ifaces = if due.is_empty() {
                None
            } else {
                net.interfaces().ok()
            };
            for (ip, datagram) in due {
                if !ifaces
                    .as_ref()
                    .is_some_and(|i| named_send_ok(ip, port, i, net, &scope))
                {
                    // Not sent and not counted as unanswered; the next turn rebuilds the targets.
                    self.dirty = true;
                    continue;
                }
                self.count_sent(ip, &datagram);
                let _ = dgram.send_to(&datagram, SocketAddrV4::new(ip, port));
                self.dirty = true;
            }
        }
        self.last_tail = Some(now);
    }

    /// Counts a query or probe that is about to leave as unanswered until its answer comes.
    fn count_sent(&mut self, ip: Ipv4Addr, datagram: &[u8]) {
        match kind_of(datagram) {
            Some(Kind::Query) => {
                if let Some(q) = Query::decode(datagram) {
                    let key = (ip, q.tag);
                    let missed = self.unanswered.entry(key).or_default();
                    *missed += 1;
                    // A peer that stopped answering loses its answer (so the watchers stop dialling a stale port)
                    // and, no longer "connected", falls back to the short back-off.
                    if *missed >= NO_ANSWER_AFTER {
                        self.answers.remove(&key);
                    }
                }
            }
            Some(Kind::Probe) => {
                let missed = self.probe_missed.entry(ip).or_default();
                *missed += 1;
                // A PC that stopped answering probes is no longer reachable, and its probe falls back to the
                // short back-off.
                if *missed >= NO_ANSWER_AFTER {
                    self.reachable.remove(&ip);
                }
            }
            _ => {}
        }
    }

    /// The IPs of the configured, resolved names that a tunnel (or the own LAN) reaches: each is probed, and asked
    /// once per tag of this PC.
    fn refresh_targets(&mut self, peers: &[String], port: u16) {
        let scope = self.shared.hub.scope();
        let net = &*self.shared.seams.net;
        let ifaces = net.interfaces().unwrap_or_default();
        let tags = (self.shared.seams.own_tags)();
        let mut routable = HashSet::new();
        let mut probe_ips = Vec::new();
        let mut targets = Vec::new();
        for ip in self.name_ips(peers) {
            if named_send_ok(ip, port, &ifaces, net, &scope) && routable.insert(ip) {
                probe_ips.push(ip);
                targets.extend(tags.iter().map(|t| (ip, *t)));
            }
        }
        let keep: HashSet<Key> = targets.iter().copied().collect();
        self.asker.retain(&targets);
        self.asker.retain_probes(&probe_ips);
        self.responder.retain(&scope);
        self.answers.retain(|k, _| keep.contains(k));
        self.unanswered.retain(|k, _| keep.contains(k));
        self.reachable.retain(|ip| routable.contains(ip));
        self.probe_missed.retain(|ip, _| routable.contains(ip));
        self.targets = targets;
        self.routable = routable;
        self.probe_ips = probe_ips;
        self.tags = tags;
    }

    /// The resolved addresses of the names that are still configured, in order and without repeats.
    fn name_ips(&self, peers: &[String]) -> Vec<Ipv4Addr> {
        let mut ips = Vec::new();
        for (name, state) in &self.names {
            if let NameState::Resolved(list) = state
                && peers.contains(name)
            {
                for ip in list {
                    if !ips.contains(ip) {
                        ips.push(*ip);
                    }
                }
            }
        }
        ips
    }

    fn publish_all(&mut self, peers: &[String]) {
        let mut rows: Vec<(SocketAddrV4, Tag, String)> = Vec::new();
        for (&(ip, tag), &peer_port) in &self.answers {
            if let Some(name) = self.name_of(peers, ip) {
                rows.push((SocketAddrV4::new(ip, peer_port), tag, name));
            }
        }
        self.publish_answers(&rows);
        let names = peers
            .iter()
            .map(|name| {
                let state = self
                    .names
                    .iter()
                    .find(|(n, _)| n == name)
                    .map_or(NameState::Resolving, |(_, s)| s.clone());
                let lookup = self.lookup_state(&state);
                let tags = self.tag_states(&state);
                NameStatus {
                    name: name.clone(),
                    state,
                    lookup,
                    tags,
                }
            })
            .collect();
        let port_state = if self.socket.is_some() {
            PortState::Listening
        } else {
            PortState::Unavailable
        };
        self.shared.hub.set_states(names, port_state);
    }

    /// The first configured name that resolved to `ip`.
    fn name_of(&self, peers: &[String], ip: Ipv4Addr) -> Option<String> {
        self.names.iter().find_map(|(name, state)| match state {
            NameState::Resolved(ips) if ips.contains(&ip) && peers.contains(name) => {
                Some(name.clone())
            }
            _ => None,
        })
    }

    /// The PC layer of a name: decided by the probes of its routable addresses, whatever the projects are.
    fn lookup_state(&self, state: &NameState) -> LookupNameState {
        let NameState::Resolved(ips) = state else {
            return LookupNameState::Pending;
        };
        let routable: Vec<Ipv4Addr> = ips
            .iter()
            .copied()
            .filter(|ip| self.routable.contains(ip))
            .collect();
        if routable.is_empty() {
            return LookupNameState::NoTunnel;
        }
        if routable.iter().any(|ip| self.reachable.contains(ip)) {
            return LookupNameState::Reachable;
        }
        let silent = routable.iter().any(|ip| {
            self.probe_missed
                .get(ip)
                .is_some_and(|n| *n >= NO_ANSWER_AFTER)
        });
        if silent {
            LookupNameState::NoAnswer
        } else {
            LookupNameState::Probing
        }
    }

    /// The project layer of a name: per tag of this PC, `Answered` when an address answered the tag, `NotThere`
    /// when a reachable address left the tag's query unanswered `NO_ANSWER_AFTER` times, else `Pending`.
    fn tag_states(&self, state: &NameState) -> Vec<(Tag, TagLookup)> {
        let NameState::Resolved(ips) = state else {
            return Vec::new();
        };
        let routable: Vec<Ipv4Addr> = ips
            .iter()
            .copied()
            .filter(|ip| self.routable.contains(ip))
            .collect();
        if routable.is_empty() {
            return Vec::new();
        }
        self.tags
            .iter()
            .map(|tag| {
                let lookup = if routable
                    .iter()
                    .any(|ip| self.answers.contains_key(&(*ip, *tag)))
                {
                    TagLookup::Answered
                } else if routable.iter().any(|ip| {
                    self.reachable.contains(ip)
                        && self
                            .unanswered
                            .get(&(*ip, *tag))
                            .is_some_and(|n| *n >= NO_ANSWER_AFTER)
                }) {
                    TagLookup::NotThere
                } else {
                    TagLookup::Pending
                };
                (*tag, lookup)
            })
            .collect()
    }

    /// Writes the answers of each tag to the hub, only where they changed; a tag that has no answer left is emptied.
    fn publish_answers(&mut self, rows: &[(SocketAddrV4, Tag, String)]) {
        let mut next: HashMap<Tag, Vec<(SocketAddrV4, String)>> = HashMap::new();
        for (addr, tag, name) in rows {
            next.entry(*tag).or_default().push((*addr, name.clone()));
        }
        for (tag, list) in &next {
            if self.published.get(tag) != Some(list) {
                self.shared.hub.set_answers(*tag, list.clone());
            }
        }
        for tag in self.published.keys() {
            if !next.contains_key(tag) {
                self.shared.hub.set_answers(*tag, Vec::new());
            }
        }
        self.published = next;
    }
}
