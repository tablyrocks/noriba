//! Support for the `msg send` tests: a scripted fake receiver (the responder of a message connection over
//! loopback), two fake interface tables, and small helpers. Test-only.

use std::io;
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use noriba_messaging::cpace::CI_LAN;
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::handshake::{
    Endpoints, InstanceId, Kind, PendingTicket, TicketCopy, TicketPolicy, respond,
};
use noriba_messaging::net::receive_message;
use noriba_messaging::protocol::{MessagePayload, WIRE_VERSION};
use noriba_messaging::route::{IfaceV4, NetView};
use zeroize::Zeroizing;

use super::{Destination, SendKit};
use crate::messaging::admission::{Admission, AdmissionLimits};
use crate::messaging::guard::{Clock, ProjectGuard, SystemClock};

pub(super) const OWN: InstanceId = [0xA0; 16];
pub(super) const PEER: InstanceId = [0xB1; 16];

/// The project key, derived once (Argon2id, 64 MiB each run): the tests share it, so parallel tests neither hold a
/// derivation each nor run one inside a timed section.
pub(super) fn key() -> MasterKey {
    static KEY: std::sync::OnceLock<MasterKey> = std::sync::OnceLock::new();
    KEY.get_or_init(|| MasterKey::derive("p", "c")).clone()
}

pub(super) fn wait_until(what: &str, d: Duration, f: impl Fn() -> bool) {
    let end = Instant::now() + d;
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

/// What the fake saw of one connection.
#[derive(Default, Clone, Debug)]
pub(super) struct ConnRec {
    /// The ticket id the connection offered (`ticket_for_offer` ran), if any.
    pub(super) offered: Option<[u8; 16]>,
    /// The handshake passed.
    pub(super) ok: bool,
    /// The message body that arrived.
    pub(super) body: Option<MessagePayload>,
    /// The connection was reset (`ResetAfterHandshake`), after the reset was sent.
    pub(super) reset: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    /// Answers the handshake like a receiver and reads one message.
    Normal,
    /// Accepts and closes at once (EOF where msg2 should come).
    CloseAtOnce,
    /// Answers the handshake, then resets the connection (SO_LINGER 0) before reading the body: the sender's
    /// first write of the frame fails, so its outcome is `Unknown` (a send that waits a moment after the
    /// handshake lets the reset arrive first).
    ResetAfterHandshake,
}

pub(super) struct FakePeer {
    pub(super) port: u16,
    pub(super) instance: InstanceId,
    /// The receiver's own guard: the tickets it holds are the ones it accepts.
    pub(super) guard: ProjectGuard,
    seen: Arc<Mutex<Vec<ConnRec>>>,
}

struct Recording {
    guard: ProjectGuard,
    seen: Arc<Mutex<Vec<ConnRec>>>,
    idx: usize,
}

impl TicketPolicy for Recording {
    fn epoch(&self) -> u64 {
        self.guard.epoch()
    }

    fn ticket_for_offer(&self, id: &[u8; 16], peer: &[u8; 16]) -> Option<(TicketCopy, u64)> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)[self.idx].offered = Some(*id);
        self.guard.ticket_for_offer(id, peer)
    }

    fn accept_offer(&self, id: &[u8; 16], epoch: u64, counter: u64) -> bool {
        self.guard.accept_offer(id, epoch, counter)
    }

    fn mark_used(&self, id: &[u8; 16], epoch: u64) {
        self.guard.mark_used(id, epoch);
    }
}

fn serve(
    mut s: TcpStream,
    peer: std::net::SocketAddr,
    mode: Mode,
    key: MasterKey,
    me: Recording,
    instance: InstanceId,
) {
    if mode == Mode::CloseAtOnce {
        return;
    }
    let Ok(ends) = Endpoints::of_responder(&s, peer) else {
        return;
    };
    let admission = Admission::new(AdmissionLimits {
        per_ip: 64,
        normal: 64,
        handshake: 64,
        threads: 128,
        ..AdmissionLimits::default()
    });
    let Some(mut gate) = admission.admit(Ipv4Addr::LOCALHOST, &me.guard) else {
        return;
    };
    let Ok(mut session) = respond(
        &mut s,
        ends,
        &key,
        CI_LAN,
        &[Kind::Message],
        instance,
        &me,
        &mut gate,
    ) else {
        return;
    };
    let (seen, idx) = (me.seen.clone(), me.idx);
    seen.lock().unwrap_or_else(PoisonError::into_inner)[idx].ok = true;
    if mode == Mode::ResetAfterHandshake {
        let _ = socket2::SockRef::from(&s).set_linger(Some(Duration::ZERO));
        drop(s);
        seen.lock().unwrap_or_else(PoisonError::into_inner)[idx].reset = true;
        return;
    }
    if let Ok(body) = receive_message(&mut session, &mut s) {
        seen.lock().unwrap_or_else(PoisonError::into_inner)[idx].body = Some(body);
    }
}

/// A receiver of instance `instance` that handshakes under `key`. `stall_first` delays the answer to the first
/// connection.
pub(super) fn fake_peer(
    instance: InstanceId,
    mode: Mode,
    key: MasterKey,
    stall_first: Duration,
) -> FakePeer {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen: Arc<Mutex<Vec<ConnRec>>> = Arc::new(Mutex::new(Vec::new()));
    let guard = ProjectGuard::with_budget_cap(Arc::new(SystemClock), 64);
    guard.set_own_instance(instance);
    {
        let (seen, guard) = (seen.clone(), guard.clone());
        thread::spawn(move || {
            while let Ok((s, peer)) = listener.accept() {
                let idx = {
                    let mut st = seen.lock().unwrap_or_else(PoisonError::into_inner);
                    st.push(ConnRec::default());
                    st.len() - 1
                };
                let me = Recording {
                    guard: guard.clone(),
                    seen: seen.clone(),
                    idx,
                };
                let key = key.clone();
                thread::spawn(move || {
                    // Only the first connection stalls, on its own thread: the accept loop goes on at once.
                    if idx == 0 && !stall_first.is_zero() {
                        thread::sleep(stall_first);
                    }
                    serve(s, peer, mode, key, me, instance)
                });
            }
        });
    }
    FakePeer {
        port,
        instance,
        guard,
        seen,
    }
}

pub(super) fn fake(instance: InstanceId) -> FakePeer {
    fake_peer(instance, Mode::Normal, key(), Duration::ZERO)
}

impl FakePeer {
    pub(super) fn conns(&self) -> Vec<ConnRec> {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(super) fn addr(&self) -> SocketAddrV4 {
        SocketAddrV4::new(Ipv4Addr::LOCALHOST, self.port)
    }

    /// A counter of the connections accepted so far that can move to another thread.
    pub(super) fn connection_count(&self) -> impl Fn() -> usize + Send + 'static {
        let seen = self.seen.clone();
        move || seen.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    /// A counter of the connections reset so far that can move to another thread.
    pub(super) fn reset_count(&self) -> impl Fn() -> usize + Send + 'static {
        let seen = self.seen.clone();
        move || {
            seen.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .filter(|c| c.reset)
                .count()
        }
    }

    /// The tickets offered, in connection order.
    pub(super) fn offered(&self) -> Vec<[u8; 16]> {
        self.conns().iter().filter_map(|c| c.offered).collect()
    }

    /// The bodies that arrived.
    pub(super) fn bodies(&self) -> Vec<MessagePayload> {
        self.conns().into_iter().filter_map(|c| c.body).collect()
    }

    /// A destination at this fake: the row's instance is the fake's.
    pub(super) fn dest(&self, live: bool) -> Destination {
        Destination {
            instance: self.instance,
            terminal: [7; 16],
            role: "dev".into(),
            host: "fake".into(),
            addr: self.addr(),
            live,
            session: 0,
        }
    }
}

/// Ticket `i` (id `[i; 16]`, secret `[i; 32]`) of `peer` in `guard`; ids `[1; 16]` (oldest) to `[n; 16]` (newest).
pub(super) fn give_tickets(guard: &ProjectGuard, peer: InstanceId, ids: &[u8]) {
    for &i in ids {
        guard.install_ticket(PendingTicket {
            id: [i; 16],
            secret: Zeroizing::new([i; 32]),
            peer,
            epoch: guard.epoch(),
        });
    }
}

/// The interface table of a PC that has only loopback, and routes everything out of it: every dial of a test
/// peer on `127.0.0.1` passes the scope and the route check without reading the OS tables.
pub(super) struct LoopbackNet;

impl NetView for LoopbackNet {
    fn interfaces(&self) -> io::Result<Vec<IfaceV4>> {
        Ok(vec![IfaceV4 {
            ip: Ipv4Addr::LOCALHOST,
            prefix: 8,
        }])
    }

    fn source_for(&self, _dest: SocketAddrV4) -> io::Result<Ipv4Addr> {
        Ok(Ipv4Addr::LOCALHOST)
    }
}

/// A PC whose route to everything leaves through an adapter that is not the LAN's (a VPN tunnel).
pub(super) struct LeakyNet;

impl NetView for LeakyNet {
    fn interfaces(&self) -> io::Result<Vec<IfaceV4>> {
        LoopbackNet.interfaces()
    }

    fn source_for(&self, _dest: SocketAddrV4) -> io::Result<Ipv4Addr> {
        Ok(Ipv4Addr::new(10, 9, 9, 9))
    }
}

/// A kit whose guard has the default budgets and the real clock, on the loopback-only interface table.
pub(super) fn kit() -> SendKit {
    kit_on(Arc::new(SystemClock))
}

pub(super) fn kit_on(clock: Arc<dyn Clock>) -> SendKit {
    let guard = ProjectGuard::new(clock);
    guard.set_own_instance(OWN);
    SendKit::with_net(guard, Arc::new(LoopbackNet))
}

pub(super) fn payload(content: &str) -> MessagePayload {
    MessagePayload {
        v: WIRE_VERSION,
        sender_host: "me".into(),
        sender_term: None,
        sender_role: None,
        target_id: Some(uuid::Uuid::from_bytes([7; 16]).to_string()),
        target_role: None,
        content: content.into(),
        no_enter: false,
    }
}
