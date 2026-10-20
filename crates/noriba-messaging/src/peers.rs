//! A live table of the peers a continuous mDNS browse has found.

use crate::discovery::DiscoveredPeer;
use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// One change reported by the browse thread.
#[derive(Debug, Clone, PartialEq)]
pub enum PeerEvent {
    Resolved(DiscoveredPeer),
    Removed { fullname: String },
}

#[derive(Default)]
struct Inner {
    peers: BTreeMap<String, DiscoveredPeer>,
    generation: u64,
}

/// Peers keyed by mDNS fullname, shared between the browse thread (writer)
/// and any reader that wants a snapshot or a wake-up on change.
pub struct PeerTable {
    inner: Mutex<Inner>,
    changed: Condvar,
}

impl PeerTable {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Inner::default()),
            changed: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // The table holds plain data, so a poisoned lock is still consistent.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Applies one event. A repeated `Resolved` for a fullname merges its
    /// addresses into the stored record (mDNS answers per interface and IP
    /// family, so one peer arrives several times, v0.5.6); `Removed` drops it.
    /// Every call counts as a change and wakes the waiters.
    pub fn apply(&self, event: PeerEvent) {
        let mut inner = self.lock();
        match event {
            PeerEvent::Resolved(peer) => {
                if let Some(existing) = inner.peers.get_mut(&peer.instance_name) {
                    for addr in peer.addresses {
                        if !existing.addresses.contains(&addr) {
                            existing.addresses.push(addr);
                        }
                    }
                } else {
                    inner.peers.insert(peer.instance_name.clone(), peer);
                }
            }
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
        self.lock().peers.values().cloned().collect()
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
    use std::net::IpAddr;

    fn peer(addr: &str) -> DiscoveredPeer {
        DiscoveredPeer {
            instance_name: "t_1._noriba._tcp.local.".into(),
            project_hash: "h".into(),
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
}
