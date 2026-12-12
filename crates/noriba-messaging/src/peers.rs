//! A live table of the peers a continuous mDNS browse has found.

use crate::discovery::DiscoveredPeer;
use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddrV4};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// Records kept (spec 5.4 "PeerTable のレコード"): a LAN flood of fake mDNS records cannot grow the table past this.
pub const MAX_RECORDS: usize = 1024;
/// Records that point at one IP.
pub const MAX_RECORDS_PER_IP: usize = 16;
/// Addresses kept per record.
pub const MAX_ADDRS_PER_RECORD: usize = 4;

/// One change reported by the browse thread.
#[derive(Debug, Clone, PartialEq)]
pub enum PeerEvent {
    Resolved(DiscoveredPeer),
    Removed { fullname: String },
}

struct Stored {
    /// Insertion order, never reused: "the oldest record" of the cap rules.
    order: u64,
    peer: DiscoveredPeer,
}

#[derive(Default)]
struct Inner {
    peers: BTreeMap<String, Stored>,
    next_order: u64,
    generation: u64,
}

/// Whether a record points at an address the caller protects (a roster address): any of its IPv4 addresses
/// together with the record's port.
fn is_protected(peer: &DiscoveredPeer, protected: &dyn Fn(SocketAddrV4) -> bool) -> bool {
    peer.addresses.iter().any(|ip| match ip {
        IpAddr::V4(v4) => protected(SocketAddrV4::new(*v4, peer.port)),
        IpAddr::V6(_) => false,
    })
}

impl Inner {
    /// Removes the oldest record that is not protected, is not `keep` and (when `ip` is given) points at `ip`.
    /// `false` when there is none.
    fn evict_oldest(
        &mut self,
        keep: &str,
        ip: Option<IpAddr>,
        protected: &dyn Fn(SocketAddrV4) -> bool,
    ) -> bool {
        let victim = self
            .peers
            .iter()
            .filter(|(name, s)| {
                name.as_str() != keep
                    && ip.is_none_or(|ip| s.peer.addresses.contains(&ip))
                    && !is_protected(&s.peer, protected)
            })
            .min_by_key(|(_, s)| s.order)
            .map(|(name, _)| name.clone());
        match victim {
            Some(name) => {
                self.peers.remove(&name);
                true
            }
            None => false,
        }
    }

    /// Whether `ip` may be added to the record `name`: below the per-IP cap, or room made by evicting the
    /// oldest unprotected record on that IP.
    fn admit_ip(
        &mut self,
        name: &str,
        ip: IpAddr,
        protected: &dyn Fn(SocketAddrV4) -> bool,
    ) -> bool {
        let others = self
            .peers
            .iter()
            .filter(|(n, s)| n.as_str() != name && s.peer.addresses.contains(&ip))
            .count();
        others < MAX_RECORDS_PER_IP || self.evict_oldest(name, Some(ip), protected)
    }

    fn resolve(&mut self, peer: DiscoveredPeer, protected: &dyn Fn(SocketAddrV4) -> bool) {
        let name = peer.instance_name.clone();
        let existing = self.peers.contains_key(&name);
        if !existing
            && self.peers.len() >= MAX_RECORDS
            && !self.evict_oldest(&name, None, protected)
        {
            return;
        }
        let mut kept = match self.peers.get(&name) {
            Some(s) => s.peer.addresses.clone(),
            None => Vec::new(),
        };
        for addr in &peer.addresses {
            if kept.contains(addr) {
                continue;
            }
            // A full record still takes an IPv4 address, in place of its oldest stored IPv6 one: the watcher
            // dials IPv4 only, so a record of four IPv6 addresses would never be reached (spec 5.4).
            let replaced = if kept.len() >= MAX_ADDRS_PER_RECORD {
                match kept.iter().position(|a| a.is_ipv6()) {
                    Some(i) if addr.is_ipv4() => Some(i),
                    _ => continue,
                }
            } else {
                None
            };
            if self.admit_ip(&name, *addr, protected) {
                if let Some(i) = replaced {
                    kept.remove(i);
                }
                kept.push(*addr);
            }
        }
        if let Some(s) = self.peers.get_mut(&name) {
            s.peer.addresses = kept;
        } else if !kept.is_empty() {
            self.next_order += 1;
            let order = self.next_order;
            let mut peer = peer;
            peer.addresses = kept;
            self.peers.insert(name, Stored { order, peer });
        }
    }
}

/// Names the addresses the table's caps spare; see `PeerTable::set_protected`.
pub type ProtectFn = Arc<dyn Fn(SocketAddrV4) -> bool + Send + Sync>;

/// Peers keyed by mDNS fullname, shared between the browse thread (writer)
/// and any reader that wants a snapshot or a wake-up on change.
pub struct PeerTable {
    inner: Mutex<Inner>,
    protected: Mutex<Option<ProtectFn>>,
    changed: Condvar,
}

impl PeerTable {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Inner::default()),
            protected: Mutex::new(None),
            changed: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // The table holds plain data, so a poisoned lock is still consistent.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Installs the predicate that names the addresses the caps spare (the roster's addresses): it is asked with
    /// each IPv4 address of a record plus the record's port. It is a setter, not a per-call argument, because
    /// the browse thread that calls `apply` cannot see the roster: the host installs it where it creates the
    /// table, and the closure reads the roster when asked, so the roster can change over time. It runs under
    /// the table's lock, so it must not call back into the table.
    pub fn set_protected(&self, protected: ProtectFn) {
        *self.protected.lock().unwrap_or_else(|e| e.into_inner()) = Some(protected);
    }

    /// Applies one event. A repeated `Resolved` for a fullname merges its
    /// addresses into the stored record (mDNS answers per interface and IP
    /// family, so one peer arrives several times, v0.5.6); `Removed` drops it.
    /// Every call counts as a change and wakes the waiters.
    ///
    /// The table is capped (spec 5.4): `MAX_RECORDS` records, `MAX_RECORDS_PER_IP` records pointing at one IP,
    /// `MAX_ADDRS_PER_RECORD` addresses per record (the first ones kept, except that an IPv4 address that arrives
    /// at a full record replaces its oldest stored IPv6 address, so four IPv6 addresses never keep an admitted IPv4
    /// address out; an IPv6 address, or an IPv4 one at a record with no IPv6 address, is dropped, and so is an IPv4
    /// one whose IP already carries `MAX_RECORDS_PER_IP` records that cannot go, which leaves the record as it
    /// was). A cap is met by dropping the oldest record (by insertion) that the `set_protected` predicate does not
    /// name (none installed: nothing is protected). When nothing can go, the newcomer (or the address) is dropped
    /// instead.
    pub fn apply(&self, event: PeerEvent) {
        let protected = self
            .protected
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let none = |_: SocketAddrV4| false;
        let protected: &dyn Fn(SocketAddrV4) -> bool = match &protected {
            Some(p) => &**p,
            None => &none,
        };
        let mut inner = self.lock();
        match event {
            PeerEvent::Resolved(peer) => inner.resolve(peer, protected),
            PeerEvent::Removed { fullname } => {
                inner.peers.remove(&fullname);
            }
        }
        inner.generation += 1;
        drop(inner);
        self.changed.notify_all();
    }

    /// The peers found so far, ordered by fullname.
    pub fn snapshot(&self) -> Vec<DiscoveredPeer> {
        self.lock().peers.values().map(|s| s.peer.clone()).collect()
    }

    /// Number of events applied so far.
    pub fn generation(&self) -> u64 {
        self.lock().generation
    }

    /// Waits for the next `apply`: `true` when one arrived, `false` on timeout.
    /// A change landing between a reader's `snapshot()` and this call is
    /// missed; a consumer loop should use [`wait_past`](Self::wait_past).
    pub fn wait_for_change(&self, timeout: Duration) -> bool {
        self.wait_past(self.generation(), timeout)
    }

    /// Waits until the generation is above `seen`: `true` at once when it
    /// already is, `false` on timeout. Read `generation()` before
    /// `snapshot()` and pass it here, so no change is lost in between.
    pub fn wait_past(&self, seen: u64, timeout: Duration) -> bool {
        let inner = self.lock();
        let (inner, _) = self
            .changed
            .wait_timeout_while(inner, timeout, |i| i.generation <= seen)
            .unwrap_or_else(|e| e.into_inner());
        inner.generation > seen
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr, SocketAddrV4};

    fn peer(addr: &str) -> DiscoveredPeer {
        DiscoveredPeer {
            instance_name: "t_1._noriba._tcp.local.".into(),
            project_tag: "h".into(),
            terminal_id: "t".into(),
            role: "dev".into(),
            host: "host".into(),
            desc: None,
            port: 1,
            addresses: vec![addr.parse::<IpAddr>().unwrap()],
        }
    }

    #[test]
    fn resolved_twice_merges_addresses_under_one_fullname() {
        let table = PeerTable::new();
        table.apply(PeerEvent::Resolved(peer("10.0.0.5")));
        table.apply(PeerEvent::Resolved(peer("127.0.0.1")));
        table.apply(PeerEvent::Resolved(peer("127.0.0.1")));
        let snap = table.snapshot();
        assert_eq!(snap.len(), 1);
        assert_eq!(
            snap[0].addresses,
            vec![
                "10.0.0.5".parse::<IpAddr>().unwrap(),
                "127.0.0.1".parse::<IpAddr>().unwrap()
            ]
        );
    }

    #[test]
    fn removed_drops_the_record_and_bumps_the_generation() {
        let table = PeerTable::new();
        table.apply(PeerEvent::Resolved(peer("10.0.0.5")));
        let before = table.generation();
        table.apply(PeerEvent::Removed {
            fullname: "t_1._noriba._tcp.local.".into(),
        });
        assert!(table.snapshot().is_empty());
        assert_eq!(table.generation(), before + 1);
    }

    #[test]
    fn wait_for_change_returns_true_on_apply_and_false_on_timeout() {
        let table = PeerTable::new();
        let writer = Arc::clone(&table);
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            writer.apply(PeerEvent::Resolved(peer("10.0.0.5")));
        });
        assert!(table.wait_for_change(Duration::from_secs(5)));
        t.join().unwrap();
        assert!(!table.wait_for_change(Duration::from_millis(100)));
    }

    #[test]
    fn wait_past_returns_at_once_when_the_generation_already_moved() {
        let table = PeerTable::new();
        let seen = table.generation();
        table.apply(PeerEvent::Resolved(peer("10.0.0.5")));
        let t = std::time::Instant::now();
        assert!(table.wait_past(seen, Duration::from_secs(5)));
        assert!(t.elapsed() < Duration::from_millis(50));
    }

    fn rec(name: &str, ip: &str, port: u16) -> DiscoveredPeer {
        DiscoveredPeer {
            instance_name: name.into(),
            project_tag: "h".into(),
            terminal_id: "t".into(),
            role: "dev".into(),
            host: "host".into(),
            desc: None,
            port,
            addresses: vec![ip.parse::<IpAddr>().unwrap()],
        }
    }

    fn names(table: &PeerTable) -> Vec<String> {
        table
            .snapshot()
            .into_iter()
            .map(|p| p.instance_name)
            .collect()
    }

    #[test]
    fn a_record_keeps_at_most_four_addresses() {
        let table = PeerTable::new();
        let mut p = rec("a", "10.0.0.1", 1);
        p.addresses = (1..=6)
            .map(|n| format!("10.0.0.{n}").parse().unwrap())
            .collect();
        table.apply(PeerEvent::Resolved(p));
        let mut more = rec("a", "10.0.0.9", 1);
        more.addresses.push("10.0.0.10".parse().unwrap());
        table.apply(PeerEvent::Resolved(more));
        let snap = table.snapshot();
        assert_eq!(snap[0].addresses.len(), MAX_ADDRS_PER_RECORD);
        assert_eq!(snap[0].addresses[0], "10.0.0.1".parse::<IpAddr>().unwrap());
    }

    #[test]
    fn an_ipv4_address_is_kept_when_four_ipv6_addresses_fill_the_record() {
        let table = PeerTable::new();
        let mut p = rec("a", "fe80::1", 1);
        p.addresses = ["fe80::1", "fe80::2", "240b::3", "fd7a::4"]
            .iter()
            .map(|a| a.parse().unwrap())
            .collect();
        table.apply(PeerEvent::Resolved(p));
        table.apply(PeerEvent::Resolved(rec("a", "192.168.0.12", 1)));
        let snap = table.snapshot();
        assert_eq!(snap[0].addresses.len(), MAX_ADDRS_PER_RECORD);
        assert!(
            snap[0]
                .addresses
                .contains(&"192.168.0.12".parse::<IpAddr>().unwrap()),
            "{:?}",
            snap[0].addresses
        );
        // The oldest IPv6 address went, the newer ones stayed.
        assert!(
            !snap[0]
                .addresses
                .contains(&"fe80::1".parse::<IpAddr>().unwrap())
        );
        assert!(
            snap[0]
                .addresses
                .contains(&"fd7a::4".parse::<IpAddr>().unwrap())
        );
    }

    #[test]
    fn an_ipv4_address_in_the_same_answer_after_four_ipv6_ones_is_kept() {
        let table = PeerTable::new();
        let mut p = rec("a", "fe80::1", 1);
        p.addresses = [
            "fe80::1",
            "fe80::2",
            "240b::3",
            "fd7a::4",
            "fe80::5",
            "192.168.0.12",
        ]
        .iter()
        .map(|a| a.parse().unwrap())
        .collect();
        table.apply(PeerEvent::Resolved(p));
        let snap = table.snapshot();
        assert_eq!(snap[0].addresses.len(), MAX_ADDRS_PER_RECORD);
        assert!(
            snap[0].addresses.iter().any(|a| a.is_ipv4()),
            "{:?}",
            snap[0].addresses
        );
    }

    #[test]
    fn a_further_ipv6_address_never_replaces_a_stored_address() {
        let table = PeerTable::new();
        let mut p = rec("a", "192.168.0.12", 1);
        p.addresses = ["192.168.0.12", "fe80::2", "240b::3", "fd7a::4"]
            .iter()
            .map(|a| a.parse().unwrap())
            .collect();
        table.apply(PeerEvent::Resolved(p));
        table.apply(PeerEvent::Resolved(rec("a", "fe80::9", 1)));
        let got = table.snapshot()[0].addresses.clone();
        assert!(
            !got.contains(&"fe80::9".parse::<IpAddr>().unwrap()),
            "{got:?}"
        );
        assert!(got.contains(&"192.168.0.12".parse::<IpAddr>().unwrap()));
    }

    #[test]
    fn a_second_ipv4_address_does_not_evict_the_first_when_only_ipv4_is_stored() {
        let table = PeerTable::new();
        let mut p = rec("a", "10.0.0.1", 1);
        p.addresses = (1..=4)
            .map(|n| format!("10.0.0.{n}").parse().unwrap())
            .collect();
        table.apply(PeerEvent::Resolved(p));
        table.apply(PeerEvent::Resolved(rec("a", "10.0.0.9", 1)));
        assert_eq!(table.snapshot()[0].addresses.len(), MAX_ADDRS_PER_RECORD);
        assert!(
            !table.snapshot()[0]
                .addresses
                .contains(&"10.0.0.9".parse::<IpAddr>().unwrap())
        );
    }

    #[test]
    fn records_on_one_ip_stay_within_sixteen_and_the_oldest_goes() {
        let table = PeerTable::new();
        for n in 0..40u16 {
            table.apply(PeerEvent::Resolved(rec(
                &format!("f{n:02}"),
                "10.0.0.7",
                1000 + n,
            )));
        }
        let got = names(&table);
        assert_eq!(got.len(), MAX_RECORDS_PER_IP);
        assert!(got.contains(&"f39".to_string()));
        assert!(!got.contains(&"f00".to_string()));
    }

    #[test]
    fn the_per_ip_cap_spares_a_protected_record_even_when_it_is_the_oldest() {
        let table = PeerTable::new();
        let dir = SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 7), 7000);
        let protect = move |a: SocketAddrV4| a == dir;
        table.set_protected(Arc::new(protect));
        table.apply(PeerEvent::Resolved(rec("dir", "10.0.0.7", 7000)));
        for n in 0..40u16 {
            table.apply(PeerEvent::Resolved(rec(
                &format!("f{n:02}"),
                "10.0.0.7",
                1000 + n,
            )));
        }
        let got = names(&table);
        assert_eq!(got.len(), MAX_RECORDS_PER_IP);
        assert!(
            got.contains(&"dir".to_string()),
            "the directory record stays"
        );
    }

    #[test]
    fn a_record_is_refused_when_every_record_on_its_ip_is_protected() {
        let table = PeerTable::new();
        let protect = |_: SocketAddrV4| true;
        table.set_protected(Arc::new(protect));
        for n in 0..MAX_RECORDS_PER_IP as u16 {
            table.apply(PeerEvent::Resolved(rec(
                &format!("p{n:02}"),
                "10.0.0.7",
                1000 + n,
            )));
        }
        table.apply(PeerEvent::Resolved(rec("late", "10.0.0.7", 2000)));
        let got = names(&table);
        assert_eq!(got.len(), MAX_RECORDS_PER_IP);
        assert!(!got.contains(&"late".to_string()));
    }

    #[test]
    fn a_refused_ipv4_at_a_full_record_keeps_its_ipv6_addresses_and_evicts_nothing() {
        let table = PeerTable::new();
        // Every record on 10.0.0.7 is protected, so that IP is at its cap and nothing on it can go.
        table.set_protected(Arc::new(|_: SocketAddrV4| true));
        for n in 0..MAX_RECORDS_PER_IP as u16 {
            table.apply(PeerEvent::Resolved(rec(
                &format!("p{n:02}"),
                "10.0.0.7",
                1000 + n,
            )));
        }
        let mut full = rec("v6", "fe80::1", 2000);
        full.addresses = ["fe80::1", "fe80::2", "240b::3", "fd7a::4"]
            .iter()
            .map(|a| a.parse().unwrap())
            .collect();
        table.apply(PeerEvent::Resolved(full.clone()));
        let before = table.snapshot();
        table.apply(PeerEvent::Resolved(rec("v6", "10.0.0.7", 2000)));
        let after = table.snapshot();
        assert_eq!(after.len(), before.len(), "nothing was evicted");
        let kept = after.iter().find(|p| p.instance_name == "v6").unwrap();
        assert_eq!(
            kept.addresses, full.addresses,
            "the four IPv6 addresses stay"
        );
        assert_eq!(names(&table).len(), MAX_RECORDS_PER_IP + 1);
    }

    #[test]
    fn the_table_holds_at_most_1024_records_and_spares_protected_ones() {
        let table = PeerTable::new();
        let dir = SocketAddrV4::new(Ipv4Addr::new(10, 1, 0, 1), 7000);
        let protect = move |a: SocketAddrV4| a == dir;
        table.set_protected(Arc::new(protect));
        table.apply(PeerEvent::Resolved(rec("dir", "10.1.0.1", 7000)));
        for n in 0..1500u32 {
            let ip = format!("10.2.{}.{}", n / 200, n % 200 + 1);
            table.apply(PeerEvent::Resolved(rec(&format!("f{n:04}"), &ip, 1)));
        }
        let got = names(&table);
        assert_eq!(got.len(), MAX_RECORDS);
        assert!(got.contains(&"dir".to_string()));
        assert!(got.contains(&"f1499".to_string()));
        assert!(!got.contains(&"f0000".to_string()));
    }

    #[test]
    fn an_address_over_the_ip_cap_is_dropped_when_nothing_on_that_ip_can_go() {
        let table = PeerTable::new();
        let protect = |_: SocketAddrV4| true;
        table.set_protected(Arc::new(protect));
        for n in 0..MAX_RECORDS_PER_IP as u16 {
            table.apply(PeerEvent::Resolved(rec(
                &format!("p{n:02}"),
                "10.0.0.7",
                1000 + n,
            )));
        }
        let mut two = rec("two", "10.0.0.7", 1);
        two.addresses.push("10.0.0.8".parse().unwrap());
        table.apply(PeerEvent::Resolved(two));
        let snap = table.snapshot();
        let two = snap.iter().find(|p| p.instance_name == "two").unwrap();
        assert_eq!(two.addresses, vec!["10.0.0.8".parse::<IpAddr>().unwrap()]);
    }
}
