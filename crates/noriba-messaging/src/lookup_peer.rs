//! The two ends of the NRBL lookup as pure state machines: the [`Responder`] that decides whether to answer
//! a datagram, and the [`Asker`] that schedules queries and accepts only the answers it asked for.
//!
//! There are no sockets, threads or clocks in here: every time comes in as an `Instant` argument, so the
//! rules below (spec §5.3, §4) are testable without sleeping.

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::{Duration, Instant};

use rand::RngCore;

use crate::lookup::{ANSWER_LEN, Answer, QUERY_LEN, Query, Tag};
use crate::named::NamedScope;

/// Token bucket: 32 tokens of burst, refilled at 8 per second. Counted in milli-tokens to stay exact.
const BUCKET_CAPACITY_MILLI: u64 = 32_000;
const REFILL_MILLI_PER_MS: u64 = 8;
const TOKEN_MILLI: u64 = 1_000;

#[derive(Debug, Clone, Copy)]
struct Bucket {
    milli: u64,
    last: Instant,
}

/// Decides whether a lookup datagram gets an answer. Silence is the default.
#[derive(Debug, Default)]
pub struct Responder {
    buckets: HashMap<Ipv4Addr, Bucket>,
}

impl Responder {
    pub fn new() -> Self {
        Self::default()
    }

    /// `None` = stay silent. Answers only when `scope.contains(src)`, the bucket has a token and `port_of(tag)`
    /// is `Some`. The answer is always shorter than the query, so it cannot amplify.
    pub fn decide(
        &mut self,
        src: Ipv4Addr,
        datagram: &[u8],
        scope: &NamedScope,
        port_of: &dyn Fn(&Tag) -> Option<u16>,
        now: Instant,
    ) -> Option<[u8; ANSWER_LEN]> {
        // An out-of-scope source must never reach the bucket table, so the table stays bounded by the scope.
        if !scope.contains(src) {
            return None;
        }
        // A malformed datagram from an in-scope IP spends a token too: the token is taken before decoding.
        if !self.take_token(src, now) {
            return None;
        }
        let q = Query::decode(datagram)?;
        let port = port_of(&q.tag)?;
        Some(
            Answer {
                nonce: q.nonce,
                tag: q.tag,
                port,
            }
            .encode(),
        )
    }

    fn take_token(&mut self, ip: Ipv4Addr, now: Instant) -> bool {
        let b = self.buckets.entry(ip).or_insert(Bucket {
            milli: BUCKET_CAPACITY_MILLI,
            last: now,
        });
        // Clamp the elapsed time first so the multiplication cannot overflow.
        let ms = now
            .saturating_duration_since(b.last)
            .as_millis()
            .min(1_000_000) as u64;
        b.milli = (b.milli + ms * REFILL_MILLI_PER_MS).min(BUCKET_CAPACITY_MILLI);
        if b.milli >= BUCKET_CAPACITY_MILLI {
            // Full: no remainder is owed, so restart the clock here.
            b.last = now;
        } else {
            // Advance by the milliseconds counted, so the sub-millisecond remainder is kept for the next call.
            b.last += Duration::from_millis(ms);
        }
        if b.milli < TOKEN_MILLI {
            return false;
        }
        b.milli -= TOKEN_MILLI;
        true
    }

    /// Drops buckets of IPs that left the scope (keeps the table <= 32 names x 4 IPs).
    pub fn retain(&mut self, scope: &NamedScope) {
        self.buckets.retain(|ip, _| scope.contains(*ip));
    }

    #[cfg(test)]
    pub(crate) fn bucket_count(&self) -> usize {
        self.buckets.len()
    }
}

/// Minimum gap between two queries to the same IP.
const PACING: Duration = Duration::from_millis(50);
/// Seconds between asks while the target is not connected; the last step repeats.
const BACKOFF_SECS: [u64; 6] = [2, 4, 8, 16, 32, 60];
/// Seconds between asks while the target is connected.
const CONNECTED_SECS: u64 = 300;

type Key = (Ipv4Addr, Tag);

#[derive(Debug, Clone, Copy, Default)]
struct Sched {
    /// `None` = due now (a new target, or one poked).
    next: Option<Instant>,
    step: usize,
}

/// What the asker learned from an accepted answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskerEvent {
    Answered { ip: Ipv4Addr, tag: Tag, port: u16 },
}

/// Schedules queries per (ip, tag) and accepts only the answers it asked for.
#[derive(Debug, Default)]
pub struct Asker {
    /// `sent_at` is kept for diagnostics or a later expiry; nothing reads it yet (no answer timeout).
    pending: HashMap<Key, ([u8; 8], Instant)>,
    schedule: HashMap<Key, Sched>,
    last_sent: HashMap<Ipv4Addr, Instant>,
}

impl Asker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Due queries for this turn, at most one per IP per 50 ms. Backoff 2,4,8..60 s while `connected(ip, tag)` is
    /// false, 300 s while true. Nonces come from `OsRng`.
    pub fn due(
        &mut self,
        now: Instant,
        targets: &[Key],
        connected: &dyn Fn(Ipv4Addr, &Tag) -> bool,
    ) -> Vec<(Ipv4Addr, [u8; QUERY_LEN])> {
        let mut rng = rand::rngs::OsRng;
        self.due_with(now, targets, connected, &mut || {
            let mut n = [0u8; 8];
            rng.fill_bytes(&mut n);
            n
        })
    }

    /// [`Asker::due`] with the nonce source injected for the tests.
    pub fn due_with(
        &mut self,
        now: Instant,
        targets: &[Key],
        connected: &dyn Fn(Ipv4Addr, &Tag) -> bool,
        nonce: &mut dyn FnMut() -> [u8; 8],
    ) -> Vec<(Ipv4Addr, [u8; QUERY_LEN])> {
        let mut out = Vec::new();
        for &(ip, tag) in targets {
            let s = self.schedule.entry((ip, tag)).or_default();
            if s.next.is_some_and(|t| t > now) {
                continue;
            }
            // A target held back by pacing stays due and goes out on a later call.
            if let Some(&last) = self.last_sent.get(&ip)
                && now.saturating_duration_since(last) < PACING
            {
                continue;
            }
            let n = nonce();
            // A new query for the same (ip, tag) replaces the pending nonce: the old one is refused from now on.
            self.pending.insert((ip, tag), (n, now));
            self.last_sent.insert(ip, now);
            let secs = if connected(ip, &tag) {
                s.step = 0;
                CONNECTED_SECS
            } else {
                let secs = BACKOFF_SECS[s.step];
                s.step = (s.step + 1).min(BACKOFF_SECS.len() - 1);
                secs
            };
            s.next = Some(now + Duration::from_secs(secs));
            out.push((ip, Query { nonce: n, tag }.encode()));
        }
        out
    }

    /// Drops the schedule and pending entries of targets that are gone (a name removed, a tag no longer served).
    pub fn retain(&mut self, targets: &[Key]) {
        let keep: HashSet<Key> = targets.iter().copied().collect();
        self.schedule.retain(|k, _| keep.contains(k));
        self.pending.retain(|k, _| keep.contains(k));
        let ips: HashSet<Ipv4Addr> = targets.iter().map(|(ip, _)| *ip).collect();
        self.last_sent.retain(|ip, _| ips.contains(ip));
    }

    /// Accepts an answer only from `src_ip:lookup_port` for a pending (ip, tag) with the same nonce; clears that
    /// pending entry.
    pub fn accept(
        &mut self,
        src: SocketAddrV4,
        lookup_port: u16,
        datagram: &[u8],
    ) -> Option<AskerEvent> {
        let a = Answer::decode(datagram)?;
        if src.port() != lookup_port {
            return None;
        }
        let key = (*src.ip(), a.tag);
        let (nonce, _) = self.pending.get(&key)?;
        // Compare without an early exit so the time taken does not tell a spoofer how many bytes matched.
        let diff = nonce
            .iter()
            .zip(&a.nonce)
            .fold(0u8, |d, (x, y)| d | (x ^ y));
        if diff != 0 {
            return None;
        }
        self.pending.remove(&key);
        Some(AskerEvent::Answered {
            ip: key.0,
            tag: key.1,
            port: a.port,
        })
    }

    /// Ask again now: on Save, a scope change, a wake or a lost session of `ip`. Resets the backoff to 2 s.
    pub fn poke(&mut self, ip: Option<Ipv4Addr>) {
        for ((target_ip, _), s) in self.schedule.iter_mut() {
            if ip.is_none_or(|i| i == *target_ip) {
                *s = Sched::default();
            }
        }
    }
}
