//! The authenticated roster of other PCs' terminals (spec 5.4 "認証済みの名簿").
//!
//! One entry per peer `instance`, fed only by mirror connections whose CPace handshake passed. mDNS never
//! writes here, and a `msg send` failure never changes a live entry.
//!
//! - **Sessions.** `claim` hands out a session number (monotonic across the directory) and holds the
//!   instance as `Connecting` before our hello goes out; it is refused while a `Connecting` or `Usable`
//!   entry exists. Every later write (`set_terminals`, `gone`, `end`, `remove_on_wrong_peer`) acts only when
//!   its `session` is the entry's current one, so the late result of an older connection changes nothing. The
//!   one exception is `remove_on_wrong_peer`, which is keyed by the session of the *data* a row shows
//!   (`data_session`, see below). `set_terminals` returns `false` and `is_current` tells when a session is no
//!   longer current (its entry was dropped by the `sweep` cap, replaced, or went `Stale`); Task 21b closes
//!   the connection then, as for the 10 s deadline.
//! - **Claim over a `Stale` entry.** The entry becomes `Connecting` with the new session. Reading of the
//!   spec's "それまでは、同じ instance の古い項目の一覧と期限を残す": until the first list of the new session
//!   arrives, the old `terminals`, `addr`, `host` and `stale_since` stay as they were and the entry is still
//!   listed as a stale row (a `Connecting` entry without older data is never a row). If that `Connecting`
//!   session ends, only the claim is released: the old data and its 150 s clock stay, not extended. The new
//!   connection's own address and host are kept aside and replace the old ones with the first list.
//!   Each entry also keeps `data_session`, the session whose first list produced the data a row shows; a
//!   claim and the release of one leave it alone, and `DirectoryRow.session` is that value. A `WrongPeer`
//!   about a row therefore removes exactly the data it was about: a stale entry is removed, stale data under
//!   a claim is dropped (the claim stays), and data of a newer session is never touched.
//! - **Epochs.** The directory follows the project guard's credential epoch. `begin_epoch` (called when the
//!   guard advances) drops every entry, so a row the old credentials authenticated is neither listed nor a
//!   dial candidate, and `claim_in` refuses a claim of an earlier epoch (a dial that began before the switch
//!   and finished after it). The old sessions' late writes find no entry and change nothing.
//! - **Deadlines.** The 10 s "first list after hello" deadline is enforced by the connection (Task 21b)
//!   from `connecting_since`; this type closes nothing. `sweep` only drops entries (150 s stale, 64 cap).
//! - **Wake-ups.** `generation` rises on every change of rows or states; `wait_past` sleeps on a condvar and
//!   checks the generation under the lock, so a change between `generation()` and the wait is not missed.
//!
//! Locking: one mutex, never held across I/O; poison is recovered (every write leaves the map consistent
//! before it can panic), as in `guard` and `admission`.

use super::guard::Clock;
use super::mirror_watch::{MAX_TERMINALS_PER_PEER, clean_host};
use noriba_messaging::discovery::{txt_value, validate_role};
use noriba_messaging::handshake::InstanceId;
use noriba_messaging::mirror::wire::TerminalUuid;
use std::collections::HashMap;
use std::net::SocketAddrV4;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Terminals kept per entry: the remote view's own cap, `MAX_TERMINALS_PER_PEER`.
pub const MAX_TERMINALS_PER_ENTRY: usize = MAX_TERMINALS_PER_PEER;
/// `Stale` entries are removed after this long.
pub const STALE_TTL: Duration = Duration::from_secs(150);
/// `Connecting` and `Stale` entries kept together; `Usable` entries do not count.
pub const MAX_CONNECTING_AND_STALE: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryState {
    /// Handshake done and the instance held; no list yet. Not a row (unless it still carries stale data).
    Connecting,
    /// Hello and first list arrived.
    Usable,
    /// The connection ended; kept for `STALE_TTL`.
    Stale,
}

#[derive(Debug, Clone)]
pub struct DirectoryEntry {
    pub session: u64,
    pub state: EntryState,
    pub addr: SocketAddrV4,
    pub host: String,
    /// `(terminal, role)`; `None` until a first list (or older stale data) exists.
    pub terminals: Option<Vec<(TerminalUuid, String)>>,
    pub stale_since: Option<Instant>,
    pub connecting_since: Option<Instant>,
    /// The `Connecting` session's own address and host, applied with its first list.
    claim: Option<(SocketAddrV4, String)>,
    /// The session whose list the entry shows (the generation of its data). Set by a session's first list;
    /// unchanged by a later `claim` and by the release of one.
    data_session: u64,
}

/// `claim` was refused: a `Connecting` or `Usable` connection to this instance exists, or the claim's epoch
/// is over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlreadyConnected;

/// One listed entry (`Usable` or `Stale`), for `msg list` and the destination choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryRow {
    pub instance: InstanceId,
    /// The generation of the data this row shows (for `remove_on_wrong_peer`); not the session of a claim
    /// that is only waiting for its first list over this stale data.
    pub session: u64,
    /// `true` = `Usable`; `false` = `Stale` (also a `Connecting` entry that still carries stale data).
    pub live: bool,
    pub host: String,
    pub addr: SocketAddrV4,
    pub terminals: Vec<(TerminalUuid, String)>,
}

struct State {
    entries: HashMap<InstanceId, DirectoryEntry>,
    next_session: u64,
    generation: u64,
    /// The guard's credential epoch this directory belongs to.
    epoch: u64,
}

pub struct Directory {
    clock: Arc<dyn Clock>,
    state: Mutex<State>,
    changed: Condvar,
}

/// A role that is not one valid token keeps its terminal, without a role: the remote view keeps a terminal
/// whatever its role (`app/remote.rs`, `t.role = txt_value(&s.role)`), and `msg` selects by role only for a
/// token `validate_role` accepts.
fn clean_role(raw: &str) -> String {
    let role = txt_value(raw);
    if validate_role(&role).is_ok() {
        role
    } else {
        String::new()
    }
}

fn clean_list(list: Vec<(TerminalUuid, String)>) -> Vec<(TerminalUuid, String)> {
    list.into_iter()
        .take(MAX_TERMINALS_PER_ENTRY)
        .map(|(id, role)| (id, clean_role(&role)))
        .collect()
}

impl DirectoryEntry {
    /// A row exists for `Usable`, and for `Stale` data (also under a `Connecting` claim).
    fn is_row(&self) -> bool {
        self.state == EntryState::Usable || (self.stale_since.is_some() && self.terminals.is_some())
    }
}

impl Directory {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock,
            state: Mutex::new(State {
                entries: HashMap::new(),
                next_session: 1,
                generation: 0,
                epoch: 0,
            }),
            changed: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Record a change of rows or states and wake the waiters.
    fn bump(&self, s: &mut State) {
        s.generation += 1;
        self.changed.notify_all();
    }

    #[cfg(test)]
    fn entry(&self, peer: InstanceId) -> Option<DirectoryEntry> {
        self.lock().entries.get(&peer).cloned()
    }

    /// The credential epoch moved on to `epoch`: every entry of the old one goes (no old-epoch row is listed
    /// or dialled) and the waiters wake. A call with the epoch already current changes nothing.
    pub fn begin_epoch(&self, epoch: u64) {
        let mut s = self.lock();
        if s.epoch == epoch {
            return;
        }
        s.epoch = epoch;
        s.entries.clear();
        self.bump(&mut s);
    }

    /// `claim_in` for the directory's current epoch (tests and callers that hold no epoch of their own).
    pub fn claim(
        &self,
        peer: InstanceId,
        addr: SocketAddrV4,
        host: &str,
    ) -> Result<u64, AlreadyConnected> {
        let epoch = self.lock().epoch;
        self.claim_in(epoch, peer, addr, host)
    }

    /// Hold `peer` as `Connecting` before our hello goes out; the session is the key of every later write.
    /// Refused (as `AlreadyConnected`) also when `epoch` is older than the directory's: the connection was made
    /// under credentials that have since ended. A newer `epoch` makes the directory adopt it, dropping the
    /// entries of the older one.
    pub fn claim_in(
        &self,
        epoch: u64,
        peer: InstanceId,
        addr: SocketAddrV4,
        host: &str,
    ) -> Result<u64, AlreadyConnected> {
        let now = self.clock.now();
        let host = clean_host(host);
        let mut s = self.lock();
        if epoch < s.epoch {
            return Err(AlreadyConnected);
        }
        if epoch > s.epoch {
            // A cutover that did not call `begin_epoch` (the guard advanced on its own): adopt the new epoch.
            s.epoch = epoch;
            s.entries.clear();
            self.bump(&mut s);
        }
        let session = s.next_session;
        match s.entries.get_mut(&peer) {
            Some(e) if e.state != EntryState::Stale => return Err(AlreadyConnected),
            Some(e) => {
                // Over a stale entry: its list, addr, host and clock stay until the first list.
                e.session = session;
                e.state = EntryState::Connecting;
                e.connecting_since = Some(now);
                e.claim = Some((addr, host));
            }
            None => {
                s.entries.insert(
                    peer,
                    DirectoryEntry {
                        session,
                        state: EntryState::Connecting,
                        addr,
                        host: host.clone(),
                        terminals: None,
                        stale_since: None,
                        connecting_since: Some(now),
                        claim: Some((addr, host)),
                        data_session: session,
                    },
                );
            }
        }
        s.next_session += 1;
        self.bump(&mut s);
        Ok(session)
    }

    /// The first list (an empty one too) makes the entry `Usable`; later ones replace the list.
    ///
    /// Returns `false` when `session` is no longer current (the entry is gone, for instance dropped by the
    /// `sweep` cap, or belongs to another session, or is `Stale`); nothing is written then. Task 21b closes
    /// the connection on `false`, as it does for the 10 s first-list deadline; it is the only enforcement of
    /// the `sweep` cap against a live `Connecting` session.
    #[must_use = "a false result means the connection must be closed"]
    pub fn set_terminals(
        &self,
        peer: InstanceId,
        session: u64,
        list: Vec<(TerminalUuid, String)>,
    ) -> bool {
        let list = clean_list(list);
        let mut s = self.lock();
        let Some(e) = s.entries.get_mut(&peer) else {
            return false;
        };
        if e.session != session || e.state == EntryState::Stale {
            return false;
        }
        let changed = match e.state {
            EntryState::Connecting => {
                if let Some((addr, host)) = e.claim.take() {
                    e.addr = addr;
                    e.host = host;
                }
                e.state = EntryState::Usable;
                e.data_session = session;
                e.stale_since = None;
                e.connecting_since = None;
                true
            }
            _ => e.terminals.as_ref() != Some(&list),
        };
        e.terminals = Some(list);
        if changed {
            self.bump(&mut s);
        }
        true
    }

    /// Is `session` still the entry's live (`Connecting` or `Usable`) session? `false` once the entry was
    /// dropped, replaced or went `Stale`; Task 21b closes the connection then.
    pub fn is_current(&self, peer: InstanceId, session: u64) -> bool {
        self.lock()
            .entries
            .get(&peer)
            .is_some_and(|e| e.session == session && e.state != EntryState::Stale)
    }

    /// The peer's `Hello` named its host, which is only known after the claim: it goes to the session's own
    /// data (the claim's host while `Connecting`, applied with the first list; the entry's while `Usable`).
    /// Cleaned like `claim`'s host. Nothing happens when `session` is not the entry's current live one.
    pub fn set_host(&self, peer: InstanceId, session: u64, host: &str) {
        let host = clean_host(host);
        let mut s = self.lock();
        let Some(e) = s.entries.get_mut(&peer) else {
            return;
        };
        if e.session != session {
            return;
        }
        let changed = match (e.state, e.claim.as_mut()) {
            (EntryState::Connecting, Some(claim)) => {
                claim.1 = host;
                false
            }
            (EntryState::Usable, _) if e.host != host => {
                e.host = host;
                true
            }
            _ => return,
        };
        if changed {
            self.bump(&mut s);
        }
    }

    /// `Gone`: drop one terminal from the list of the current session.
    pub fn gone(&self, peer: InstanceId, session: u64, terminal: TerminalUuid) {
        let mut s = self.lock();
        let Some(e) = s.entries.get_mut(&peer) else {
            return;
        };
        if e.session != session || e.state != EntryState::Usable {
            return;
        }
        let Some(list) = e.terminals.as_mut() else {
            return;
        };
        let before = list.len();
        list.retain(|(id, _)| *id != terminal);
        if list.len() != before {
            self.bump(&mut s);
        }
    }

    /// The connection of `session` ended: `Usable` goes `Stale` (from now); `Connecting` only releases its
    /// claim, leaving older stale data and its clock as they were, or removing an entry with none.
    pub fn end(&self, peer: InstanceId, session: u64) {
        let now = self.clock.now();
        let mut s = self.lock();
        let Some(e) = s.entries.get_mut(&peer) else {
            return;
        };
        if e.session != session {
            return;
        }
        match e.state {
            EntryState::Usable => {
                e.state = EntryState::Stale;
                e.stale_since = Some(now);
            }
            EntryState::Connecting if e.is_row() => {
                e.state = EntryState::Stale;
                e.connecting_since = None;
                e.claim = None;
            }
            EntryState::Connecting => {
                s.entries.remove(&peer);
            }
            EntryState::Stale => return,
        }
        self.bump(&mut s);
    }

    /// A `msg send` found another instance at the address of a row's data. `session` is the row's session,
    /// the generation of that data (`data_session`), not the entry's current session:
    /// - `Stale` with that data: the entry is removed.
    /// - `Connecting` that still carries that stale data: only the stale data goes (the step `sweep` takes at
    ///   150 s); the claim stays and its first list still makes the entry `Usable`.
    /// - anything else, and every `Usable` entry: nothing (a send failure never changes a live entry; a late
    ///   result about older data never touches newer data).
    pub fn remove_on_wrong_peer(&self, peer: InstanceId, session: u64) {
        let mut s = self.lock();
        let Some(e) = s.entries.get_mut(&peer) else {
            return;
        };
        if e.data_session != session {
            return;
        }
        match e.state {
            EntryState::Stale => {
                s.entries.remove(&peer);
            }
            EntryState::Connecting if e.stale_since.is_some() => {
                e.terminals = None;
                e.stale_since = None;
                if let Some((addr, host)) = e.claim.clone() {
                    e.addr = addr;
                    e.host = host;
                }
            }
            _ => return,
        }
        self.bump(&mut s);
    }

    /// Remove `Stale` entries older than `STALE_TTL`, then keep `Connecting` + `Stale` entries to
    /// `MAX_CONNECTING_AND_STALE`, oldest first. `Usable` entries are never dropped here.
    pub fn sweep(&self, now: Instant) {
        let mut s = self.lock();
        let mut changed = false;
        let expired = |since: Instant| now.saturating_duration_since(since) > STALE_TTL;
        s.entries.retain(|_, e| {
            let drop_it = e.state == EntryState::Stale && e.stale_since.is_some_and(expired);
            changed |= drop_it;
            !drop_it
        });
        // A reconnecting entry's old data expires on the same clock; the claim itself stays.
        for e in s.entries.values_mut() {
            if e.state == EntryState::Connecting && e.stale_since.is_some_and(expired) {
                e.terminals = None;
                e.stale_since = None;
                if let Some((addr, host)) = e.claim.clone() {
                    e.addr = addr;
                    e.host = host;
                }
                changed = true;
            }
        }
        let mut aged: Vec<(Instant, InstanceId)> = s
            .entries
            .iter()
            .filter_map(|(id, e)| match e.state {
                EntryState::Usable => None,
                EntryState::Stale => e.stale_since.map(|t| (t, *id)),
                EntryState::Connecting => e.connecting_since.map(|t| (t, *id)),
            })
            .collect();
        if aged.len() > MAX_CONNECTING_AND_STALE {
            aged.sort();
            let extra = aged.len() - MAX_CONNECTING_AND_STALE;
            for (_, id) in aged.into_iter().take(extra) {
                s.entries.remove(&id);
            }
            changed = true;
        }
        if changed {
            self.bump(&mut s);
        }
    }

    /// The rows, in no particular order (sort before printing): `Usable` and `Stale` entries, never a
    /// `Connecting` one without older data.
    pub fn snapshot(&self) -> Vec<DirectoryRow> {
        let s = self.lock();
        s.entries
            .iter()
            .filter(|(_, e)| e.is_row())
            .map(|(id, e)| DirectoryRow {
                instance: *id,
                session: e.data_session,
                live: e.state == EntryState::Usable,
                host: e.host.clone(),
                addr: e.addr,
                terminals: e.terminals.clone().unwrap_or_default(),
            })
            .collect()
    }

    /// Whether an entry (in any state) has `addr` as its address or as its claim's: the peer table's caps spare
    /// the records that point there (spec 5.4). A short lock and no copy of any list.
    pub fn holds_addr(&self, addr: SocketAddrV4) -> bool {
        self.lock()
            .entries
            .values()
            .any(|e| e.addr == addr || e.claim.as_ref().is_some_and(|(a, _)| *a == addr))
    }

    /// Another PC is known: a `Usable` or `Stale` entry exists.
    pub fn has_other_pc(&self) -> bool {
        self.lock().entries.values().any(DirectoryEntry::is_row)
    }

    /// A `Connecting` entry that has no older data: a PC whose first list is about to arrive (not yet a row).
    pub fn has_connecting_without_data(&self) -> bool {
        self.lock()
            .entries
            .values()
            .any(|e| e.state == EntryState::Connecting && !e.is_row())
    }

    pub fn generation(&self) -> u64 {
        self.lock().generation
    }

    /// Wait until the generation is past `seen`; `false` on timeout. The generation is checked under the
    /// lock, so a change made after `generation()` was read is not missed.
    pub fn wait_past(&self, seen: u64, timeout: Duration) -> bool {
        let (s, _) = self
            .changed
            .wait_timeout_while(self.lock(), timeout, |s| s.generation <= seen)
            .unwrap_or_else(PoisonError::into_inner);
        s.generation > seen
    }
}

#[cfg(test)]
#[path = "directory_tests.rs"]
mod tests;
