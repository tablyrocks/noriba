//! In-memory tickets, replay windows, mirror-bound expiry and verified listeners (spec 5.2 "合い鍵", 5.7).
//!
//! Everything lives in `GuardState` behind the guard's one lock, so "ticket still there, same epoch,
//! window accepts the counter, mark used" (`accept_offer`) and "take the next counter of every copy of an
//! offer plan" (`offer_plan`) are each a single critical section. Nothing here is written to disk.

use super::*;
use noriba_messaging::handshake::PendingTicket;
use noriba_messaging::ticket::ReplayWindow;
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::Duration;
use zeroize::Zeroizing;

/// Tickets kept per peer (spec 5.2 "数").
const PER_PEER: usize = 4;
/// Tickets kept per project: 32 peers x 4.
const PER_PROJECT: usize = 128;
/// Verified listener addresses kept per project (spec 5.7 table caps).
const VERIFIED_CAP: usize = 128;
/// A ticket outlives the peer's last mirror connection by this long, on the wall clock.
const IDLE_LIFETIME: Duration = Duration::from_secs(24 * 60 * 60);

struct Ticket {
    id: [u8; 16],
    /// Boxed so a `Vec` move or `retain` shift moves only the pointer and leaves no unwiped copy of the secret;
    /// dropping the ticket wipes the secret where it lives.
    secret: Box<Zeroizing<[u8; 32]>>,
    peer: InstanceId,
    /// Creation order, never reused: the "oldest" / "newest" of every rule below.
    order: u64,
    /// Set once either side has seen the other prove it holds this ticket.
    used: bool,
    /// The counter the next offer of this ticket carries; starts at 1 and never reaches `u64::MAX`.
    next_counter: u64,
    /// Counters received on this ticket.
    window: ReplayWindow,
    /// `None` while a mirror connection with the peer is alive; otherwise the wall-clock deadline.
    expires_at: Option<SystemTime>,
}

impl Ticket {
    /// A copy of the secret built in place, so no unwiped by-value temporary is left behind.
    fn secret_copy(&self) -> Zeroizing<[u8; 32]> {
        let mut copy = Zeroizing::new([0u8; 32]);
        copy.copy_from_slice(&**self.secret);
        copy
    }
}

struct Verified {
    peer: InstanceId,
    addr: SocketAddrV4,
    order: u64,
}

/// The ticket side of `GuardState`.
#[derive(Default)]
pub(super) struct Tickets {
    /// This host's own instance: a ticket belongs to (own, peer), so a change of it ends every ticket.
    own: Option<InstanceId>,
    next_order: u64,
    list: Vec<Ticket>,
    /// Live mirror connections per peer (either direction) and per IP.
    mirrors: HashMap<InstanceId, u32>,
    ips: HashMap<Ipv4Addr, u32>,
    verified: Vec<Verified>,
}

impl Tickets {
    /// Sets the owner. A different one ends every ticket and the listeners that depended on them.
    fn set_own(&mut self, own: InstanceId) {
        if self.own == Some(own) {
            return;
        }
        self.own = Some(own);
        self.list.clear();
        self.verified.clear();
    }

    /// A credential epoch ends: tickets, verified listeners and the mirror counts (the old epoch's
    /// connections are closed and their "ended" reports are ignored as stale). The owner stays.
    pub(super) fn clear(&mut self) {
        self.list.clear();
        self.verified.clear();
        self.mirrors.clear();
        self.ips.clear();
    }

    /// Whether any mirror connection from `ip` is alive.
    pub(super) fn ip_alive(&self, ip: Ipv4Addr) -> bool {
        self.ips.contains_key(&ip)
    }

    /// Whether `addr` is a verified listener of `peer`. Several peers can be listed at one address (a new
    /// instance claiming it), so this checks the pair, never "the" peer at the address.
    pub(super) fn is_verified(&self, peer: InstanceId, addr: SocketAddrV4) -> bool {
        self.verified
            .iter()
            .any(|v| v.peer == peer && v.addr == addr)
    }

    /// Whether some peer other than `peer` is listed at `addr` while `peer` is not.
    pub(super) fn held_by_others(&self, peer: InstanceId, addr: SocketAddrV4) -> bool {
        !self.is_verified(peer, addr) && self.verified.iter().any(|v| v.addr == addr)
    }

    /// A peer counts as live while a mirror connection with it is open.
    ///
    /// The reading of spec 5.2 "名簿で生きている相手" for the project-limit eviction, kept on purpose after the
    /// roster arrived (Task 17 ruling): a usable directory entry exists exactly while a mirror session is up and
    /// a stale one has none, so the two agree except while connecting, when no ticket can be made yet.
    fn live(&self, peer: &InstanceId) -> bool {
        self.mirrors.get(peer).is_some_and(|n| *n > 0)
    }

    fn next_order(&mut self) -> u64 {
        self.next_order += 1;
        self.next_order
    }

    /// Removes every expired ticket at once; a removed ticket is never brought back.
    fn expire(&mut self, wall: SystemTime) {
        let before = self.list.len();
        self.list
            .retain(|t| t.expires_at.is_none_or(|deadline| wall < deadline));
        if self.list.len() != before {
            self.prune_verified();
        }
    }

    /// Verified listeners live only while their peer holds a ticket.
    fn prune_verified(&mut self) {
        let list = &self.list;
        self.verified
            .retain(|v| list.iter().any(|t| t.peer == v.peer));
    }

    /// Order of each peer's newest used ticket: the one no eviction may take.
    fn newest_used(&self) -> HashMap<InstanceId, u64> {
        let mut newest: HashMap<InstanceId, u64> = HashMap::new();
        for t in self.list.iter().filter(|t| t.used) {
            let slot = newest.entry(t.peer).or_insert(t.order);
            *slot = (*slot).max(t.order);
        }
        newest
    }

    fn remove(&mut self, order: u64) {
        self.list.retain(|t| t.order != order);
    }

    /// Adds a ticket, evicting by the spec 5.2 "数" rules; the new ticket is dropped (and nothing is
    /// evicted) when the project is full and nothing may be evicted.
    fn install(&mut self, t: PendingTicket, wall: SystemTime) {
        if self.list.iter().any(|x| x.id == t.id) {
            return;
        }
        let newest = self.newest_used();
        let protected = |x: &Ticket| newest.get(&x.peer) == Some(&x.order);

        // Per peer: the oldest without a used mark, else the oldest, never the newest used one.
        let peer_victim = (self.list.iter().filter(|x| x.peer == t.peer).count() >= PER_PEER)
            .then(|| {
                self.list
                    .iter()
                    .filter(|x| x.peer == t.peer && !protected(x))
                    .min_by_key(|x| (x.used, x.order))
                    .map(|x| x.order)
            })
            .flatten();

        // Per project: (1) the oldest of a peer that is not live, (2) the oldest unused one of a live
        // peer; never any peer's newest used ticket. Needed only if the peer eviction left it full.
        let mut project_victim = None;
        if self.list.len() - usize::from(peer_victim.is_some()) >= PER_PROJECT {
            let candidates = || {
                self.list
                    .iter()
                    .filter(|x| !protected(x) && Some(x.order) != peer_victim)
            };
            project_victim = candidates()
                .filter(|x| !self.live(&x.peer))
                .min_by_key(|x| x.order)
                .or_else(|| candidates().filter(|x| !x.used).min_by_key(|x| x.order))
                .map(|x| x.order);
            if project_victim.is_none() {
                // Cannot happen with at most 32 live peers x 4 tickets; if it does, keep what is held.
                return;
            }
        }

        for order in peer_victim.into_iter().chain(project_victim) {
            self.remove(order);
        }
        let mut secret = Box::new(Zeroizing::new([0u8; 32]));
        secret.copy_from_slice(&*t.secret);
        let order = self.next_order();
        let expires_at = (!self.live(&t.peer)).then(|| wall + IDLE_LIFETIME);
        self.list.push(Ticket {
            id: t.id,
            secret,
            peer: t.peer,
            order,
            used: false,
            next_counter: 1,
            window: ReplayWindow::default(),
            expires_at,
        });
        self.prune_verified();
    }

    fn mirror_alive(&mut self, peer: InstanceId, ip: Ipv4Addr, alive: bool, wall: SystemTime) {
        if alive {
            *self.mirrors.entry(peer).or_insert(0) += 1;
            *self.ips.entry(ip).or_insert(0) += 1;
            for t in self.list.iter_mut().filter(|t| t.peer == peer) {
                t.expires_at = None;
            }
            return;
        }
        // An end that matches no start (already cleared by an epoch change) is not counted.
        let Some(n) = self.mirrors.get_mut(&peer) else {
            return;
        };
        *n -= 1;
        let last = *n == 0;
        if last {
            self.mirrors.remove(&peer);
        }
        if let Some(c) = self.ips.get_mut(&ip) {
            *c -= 1;
            if *c == 0 {
                self.ips.remove(&ip);
            }
        }
        if last {
            for t in self.list.iter_mut().filter(|t| t.peer == peer) {
                t.expires_at = Some(wall + IDLE_LIFETIME);
            }
        }
    }

    fn offer_plan(&mut self, peer: &InstanceId) -> Vec<(TicketCopy, u64)> {
        let newest_used = self
            .list
            .iter()
            .filter(|t| t.peer == *peer && t.used)
            .map(|t| t.order)
            .max();
        let mut chosen: Vec<&mut Ticket> =
            self.list.iter_mut().filter(|t| t.peer == *peer).collect();
        // Newest used first, then the rest newest first.
        chosen.sort_by_key(|t| (Some(t.order) != newest_used, std::cmp::Reverse(t.order)));
        chosen
            .into_iter()
            .take(PER_PEER)
            .filter_map(|t| {
                if t.next_counter == u64::MAX {
                    return None; // never wraps
                }
                let counter = t.next_counter;
                t.next_counter += 1;
                let copy = TicketCopy {
                    id: t.id,
                    secret: t.secret_copy(),
                    peer: t.peer,
                };
                Some((copy, counter))
            })
            .collect()
    }

    fn record_verified(&mut self, peer: InstanceId, addr: SocketAddrV4) {
        if !self.list.iter().any(|t| t.peer == peer) {
            return;
        }
        let order = self.next_order();
        if let Some(v) = self
            .verified
            .iter_mut()
            .find(|v| v.peer == peer && v.addr == addr)
        {
            v.order = order;
            return;
        }
        if self.verified.len() >= VERIFIED_CAP {
            // Entries of peers without a live mirror go first, then the oldest of all.
            let victim = self
                .verified
                .iter()
                .enumerate()
                .min_by_key(|(_, v)| (self.live(&v.peer), v.order))
                .map(|(i, _)| i);
            if let Some(i) = victim {
                self.verified.remove(i);
            }
        }
        self.verified.push(Verified { peer, addr, order });
    }
}

impl ProjectGuard {
    /// Sets this host's own instance. A different value drops every ticket and verified listener (the
    /// peers bound theirs to the old one, so they are unusable); the same value changes nothing.
    pub fn set_own_instance(&self, own: InstanceId) {
        let mut g = self.lock();
        g.tickets.set_own(own);
    }

    /// Sets this host's own instance only when the guard has none yet: a host that is built but not installed
    /// must not end the tickets of the installed one (see `set_own_instance`, which the install uses).
    pub fn set_own_instance_if_unset(&self, own: InstanceId) {
        let mut g = self.lock();
        if g.tickets.own.is_none() {
            g.tickets.set_own(own);
        }
    }

    /// Adds the ticket a mirror connection made. Dropped unless it was made in the current epoch and an
    /// own instance is set.
    pub fn install_ticket(&self, t: PendingTicket) {
        let mut g = self.lock();
        if t.epoch != g.epoch || g.tickets.own.is_none() {
            return;
        }
        let wall = self.clock.wall();
        g.tickets.expire(wall);
        g.tickets.install(t, wall);
    }

    /// A mirror connection with `peer` (reached or reached from `ip`) started (`alive`) or ended. A ticket
    /// cannot expire while its peer has a live connection; 24 h after the last one ends it does.
    /// A report of a stale epoch changes nothing.
    pub fn mirror_alive(&self, epoch: u64, peer: InstanceId, ip: Ipv4Addr, alive: bool) {
        let mut g = self.lock();
        if g.epoch != epoch {
            return;
        }
        let wall = self.clock.wall();
        let GuardState { tickets, hints, .. } = &mut *g;
        tickets.expire(wall); // an expired ticket is gone before a new mirror could restart its clock
        hints.expire(wall, tickets); // and so is an expired reserve hint (a mirror start never revives it)
        let was_alive = tickets.ip_alive(ip);
        tickets.mirror_alive(peer, ip, alive, wall);
        if !alive && was_alive && !tickets.ip_alive(ip) {
            hints.mirror_ended(ip, wall);
        }
    }

    /// Whether any mirror connection from `ip` is alive (read by the admission's reserve).
    pub fn mirror_alive_ip(&self, ip: Ipv4Addr) -> bool {
        self.lock().tickets.ip_alive(ip)
    }

    /// At most 4 copies for one send / reconnect: the newest used ticket first, then the rest newest first.
    /// Each copy carries its counter, taken here under the guard's lock (two concurrent plans never share
    /// one); a ticket whose counter reached `u64::MAX` is skipped. A stale host's handle gets an empty plan and
    /// takes no counter: nothing of the live epoch is offered on its behalf.
    pub fn offer_plan(&self, peer: &InstanceId) -> Vec<(TicketCopy, u64)> {
        let mut g = self.lock();
        if self.is_pinned_elsewhere(&g) {
            return Vec::new();
        }
        let wall = self.clock.wall();
        g.tickets.expire(wall);
        g.tickets.offer_plan(peer)
    }

    /// Remembers an address `peer` proved by completing a CPace as a mirror listener. Callers install the
    /// ticket first: without a ticket of that peer the address is not kept. A stale epoch is ignored.
    /// Roster and directory removals do not remove it; the peer's last ticket going does. A kept record also
    /// lifts the attempt stop on `addr` (the ticketed address backoff stays).
    pub fn record_verified_listener(&self, epoch: u64, peer: InstanceId, addr: SocketAddrV4) {
        let mut g = self.lock();
        if g.epoch != epoch {
            return;
        }
        let wall = self.clock.wall();
        g.tickets.expire(wall);
        g.tickets.record_verified(peer, addr);
        // `peer` proved this `SocketAddr` by a full CPace: dial hints of other peers there are older claims.
        g.hints.drop_dial_others(peer, addr);
        // A record that was kept is the ground spec 5.4 / 5.7 name for lifting the attempt stop on the address,
        // whatever order the wiring reports the CPace in.
        if g.tickets.is_verified(peer, addr) {
            g.backoff.lift_stop(addr);
        }
    }

    /// Whether a ticket of `peer` is held. Read-only for the caller: no counter is taken and nothing is
    /// consumed (unlike `offer_plan`); expired tickets are removed first, as in the other readers.
    pub fn has_tickets(&self, peer: &InstanceId) -> bool {
        let mut g = self.lock();
        let wall = self.clock.wall();
        g.tickets.expire(wall);
        g.tickets.list.iter().any(|t| t.peer == *peer)
    }

    /// Verified listener addresses, newest first (candidate source (2) of spec 5.4).
    pub fn verified_listeners(&self) -> Vec<(InstanceId, SocketAddrV4)> {
        let mut g = self.lock();
        let wall = self.clock.wall();
        g.tickets.expire(wall);
        let mut all: Vec<&Verified> = g.tickets.verified.iter().collect();
        all.sort_by_key(|v| std::cmp::Reverse(v.order));
        all.into_iter().map(|v| (v.peer, v.addr)).collect()
    }

    /// The once-a-minute sweep: removes every expired ticket (and the listeners that depended on it).
    pub fn sweep(&self) {
        let mut g = self.lock();
        let wall = self.clock.wall();
        g.tickets.expire(wall);
        let GuardState { tickets, hints, .. } = &mut *g;
        hints.expire(wall, tickets);
    }

    /// Ids of the tickets held, oldest first.
    #[cfg(any(test, feature = "test-support"))]
    pub fn ticket_ids(&self) -> Vec<[u8; 16]> {
        let g = self.lock();
        let mut all: Vec<&Ticket> = g.tickets.list.iter().collect();
        all.sort_by_key(|t| t.order);
        all.into_iter().map(|t| t.id).collect()
    }

    /// Whether the ticket `id` carries a used mark; `None` when it is not held.
    #[cfg(any(test, feature = "test-support"))]
    pub fn ticket_used(&self, id: &[u8; 16]) -> Option<bool> {
        self.lock()
            .tickets
            .list
            .iter()
            .find(|t| t.id == *id)
            .map(|t| t.used)
    }

    /// The counter the next offer of ticket `id` takes; `None` when it is not held.
    #[cfg(any(test, feature = "test-support"))]
    pub fn send_counter(&self, id: &[u8; 16]) -> Option<u64> {
        self.lock()
            .tickets
            .list
            .iter()
            .find(|t| t.id == *id)
            .map(|t| t.next_counter)
    }

    /// Sets the counter the next offer of ticket `id` takes.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_send_counter(&self, id: &[u8; 16], next: u64) {
        if let Some(t) = self.lock().tickets.list.iter_mut().find(|t| t.id == *id) {
            t.next_counter = next;
        }
    }
}

impl TicketPolicy for ProjectGuard {
    /// The epoch of this handle: the pinned one of a host's handle (so a handshake stamps its session and ticket with
    /// the host's own epoch, never the live one), the live one for the project's own handle.
    fn epoch(&self) -> u64 {
        ProjectGuard::epoch(self)
    }

    fn ticket_for_offer(&self, id: &[u8; 16], peer: &InstanceId) -> Option<(TicketCopy, u64)> {
        let mut g = self.lock();
        let wall = self.clock.wall();
        g.tickets.expire(wall);
        g.tickets.own?;
        if self.is_pinned_elsewhere(&g) {
            return None;
        }
        let epoch = g.epoch;
        let t = g
            .tickets
            .list
            .iter()
            .find(|t| t.id == *id && t.peer == *peer)?;
        let copy = TicketCopy {
            id: t.id,
            secret: t.secret_copy(),
            peer: t.peer,
        };
        Some((copy, epoch))
    }

    fn accept_offer(&self, id: &[u8; 16], epoch: u64, counter: u64) -> bool {
        let mut g = self.lock();
        if g.epoch != epoch || self.is_pinned_elsewhere(&g) {
            return false;
        }
        let wall = self.clock.wall();
        g.tickets.expire(wall);
        let Some(t) = g.tickets.list.iter_mut().find(|t| t.id == *id) else {
            return false;
        };
        if !t.window.accept(counter) {
            return false;
        }
        t.used = true;
        true
    }

    fn mark_used(&self, id: &[u8; 16], epoch: u64) {
        let mut g = self.lock();
        if g.epoch != epoch || self.is_pinned_elsewhere(&g) {
            return;
        }
        if let Some(t) = g.tickets.list.iter_mut().find(|t| t.id == *id) {
            t.used = true;
        }
    }
}
