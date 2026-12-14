//! In-memory seams for the named-peer service (#375): a datagram network, a fake bind and a fake resolver. Shared
//! by the service's unit tests and the end-to-end test (`tests/named_peers_e2e.rs`); built only for tests and
//! with the `test-support` feature, never in the shipped binary.

use std::collections::{HashMap, HashSet};
use std::io;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use noriba_messaging::lookup::{Kind, QUERY_LEN, kind_of};
use noriba_messaging::named::Resolver;

use super::{Bind, Datagram};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub type Packet = (Vec<u8>, SocketAddrV4);

/// An in-memory datagram network: whoever is registered at an address receives what is sent to it.
#[derive(Default)]
pub struct Net {
    routes: Mutex<HashMap<SocketAddrV4, Sender<Packet>>>,
    pub(super) queries: Mutex<Vec<Ipv4Addr>>,
    tag_queries: Mutex<Vec<Ipv4Addr>>,
    probes: Mutex<Vec<Ipv4Addr>>,
}

impl Net {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn register(&self, addr: SocketAddrV4) -> Receiver<Packet> {
        let (tx, rx) = channel();
        lock(&self.routes).insert(addr, tx);
        rx
    }

    pub fn deliver(&self, from: SocketAddrV4, to: SocketAddrV4, buf: &[u8]) {
        if buf.len() == QUERY_LEN {
            lock(&self.queries).push(*to.ip());
        }
        match kind_of(buf) {
            Some(Kind::Query) => lock(&self.tag_queries).push(*to.ip()),
            Some(Kind::Probe) => lock(&self.probes).push(*to.ip()),
            _ => {}
        }
        if let Some(tx) = lock(&self.routes).get(&to) {
            let _ = tx.send((buf.to_vec(), from));
        }
    }

    pub fn is_bound(&self, addr: SocketAddrV4) -> bool {
        lock(&self.routes).contains_key(&addr)
    }

    /// How many tag queries (by the datagram's kind) were sent to `ip`.
    pub fn tag_queries_to(&self, ip: Ipv4Addr) -> usize {
        lock(&self.tag_queries).iter().filter(|i| **i == ip).count()
    }

    /// How many probes (by the datagram's kind) were sent to `ip`.
    pub fn probes_to(&self, ip: Ipv4Addr) -> usize {
        lock(&self.probes).iter().filter(|i| **i == ip).count()
    }

    /// How many query-sized datagrams (a probe is one too) were sent to `ip`.
    pub fn queries_to(&self, ip: Ipv4Addr) -> usize {
        lock(&self.queries).iter().filter(|i| **i == ip).count()
    }
}

pub struct FakeSocket {
    net: Arc<Net>,
    local: SocketAddrV4,
    rx: Mutex<Receiver<Packet>>,
}

impl Datagram for FakeSocket {
    fn send_to(&self, buf: &[u8], to: SocketAddrV4) -> io::Result<()> {
        self.net.deliver(self.local, to, buf);
        Ok(())
    }

    fn recv_from(
        &self,
        buf: &mut [u8],
        timeout: Duration,
    ) -> io::Result<Option<(usize, SocketAddrV4)>> {
        let Ok((data, from)) = lock(&self.rx).recv_timeout(timeout) else {
            return Ok(None);
        };
        // Like a real socket: a datagram longer than the buffer is cut to it.
        let n = data.len().min(buf.len());
        buf[..n].copy_from_slice(&data[..n]);
        Ok(Some((n, from)))
    }
}

impl Drop for FakeSocket {
    fn drop(&mut self) {
        lock(&self.net.routes).remove(&self.local);
    }
}

pub struct FakeBind {
    net: Arc<Net>,
    ip: Ipv4Addr,
    failures_left: AtomicUsize,
    pub(super) ports: Mutex<Vec<u16>>,
}

impl FakeBind {
    /// A bind of `ip` on `net` whose first `failures` attempts are refused as `AddrInUse`.
    pub fn new(net: &Arc<Net>, ip: Ipv4Addr, failures: usize) -> Self {
        Self {
            net: net.clone(),
            ip,
            failures_left: AtomicUsize::new(failures),
            ports: Mutex::new(Vec::new()),
        }
    }

    pub fn calls(&self) -> usize {
        lock(&self.ports).len()
    }
}

impl Bind for FakeBind {
    fn bind(&self, port: u16) -> io::Result<Arc<dyn Datagram>> {
        lock(&self.ports).push(port);
        if self
            .failures_left
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok()
        {
            return Err(io::Error::from(io::ErrorKind::AddrInUse));
        }
        let local = SocketAddrV4::new(self.ip, port);
        let rx = self.net.register(local);
        Ok(Arc::new(FakeSocket {
            net: self.net.clone(),
            local,
            rx: Mutex::new(rx),
        }))
    }
}

#[derive(Default)]
pub struct FakeResolver {
    entries: Mutex<HashMap<String, Vec<Ipv4Addr>>>,
    /// Names whose lookup blocks (for at most `HOLD_LIMIT`) until `release`d.
    held: Mutex<HashSet<String>>,
    /// How many lookups are blocked right now.
    waiting: AtomicUsize,
}

/// The longest a held lookup blocks, so a failed test never leaves a thread blocked for long.
const HOLD_LIMIT: Duration = Duration::from_secs(10);

impl FakeResolver {
    pub fn with(entries: &[(&str, Ipv4Addr)]) -> Arc<Self> {
        let r = Self::default();
        for (name, ip) in entries {
            r.set(name, *ip);
        }
        Arc::new(r)
    }

    pub fn set(&self, name: &str, ip: Ipv4Addr) {
        self.set_all(name, &[ip]);
    }

    pub fn set_all(&self, name: &str, ips: &[Ipv4Addr]) {
        lock(&self.entries).insert(name.to_owned(), ips.to_vec());
    }

    /// Makes the next lookups of `name` block until `release`.
    pub fn hold(&self, name: &str) {
        lock(&self.held).insert(name.to_owned());
    }

    pub fn release(&self, name: &str) {
        lock(&self.held).remove(name);
    }

    /// How many lookups are blocked by `hold` right now.
    pub fn waiting(&self) -> usize {
        self.waiting.load(Ordering::SeqCst)
    }
}

impl Resolver for FakeResolver {
    fn resolve_v4(&self, name: &str) -> io::Result<Vec<Ipv4Addr>> {
        if lock(&self.held).contains(name) {
            self.waiting.fetch_add(1, Ordering::SeqCst);
            let until = Instant::now() + HOLD_LIMIT;
            while lock(&self.held).contains(name) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(5));
            }
            self.waiting.fetch_sub(1, Ordering::SeqCst);
        }
        lock(&self.entries)
            .get(name)
            .cloned()
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }
}
