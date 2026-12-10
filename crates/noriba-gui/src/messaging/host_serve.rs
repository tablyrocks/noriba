//! The accept loop and one accepted peer of the messaging host (split out of `host.rs`).
//!
//! Order of an inbound connection (spec 5.7 "受け付け"): the loop asks the admission for a pre-msg1 slot by
//! the source IP (a table lookup, no I/O, no crypto) and closes the connection at once when there is none; only
//! an admitted connection gets a thread. The thread registers its stream with the epoch's `Registry` before the
//! first read, gives msg1 `Admission` 's 1 s from the accept, and the whole handshake plus the one frame
//! `PEER_DEADLINE` from the accept. The end of the handshake settles into the project guard under the epoch the
//! connection was admitted in.

use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use noriba_messaging::cpace::CI_LAN;
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::handshake::{
    Endpoints, InstanceId, Kind, ResponderGate, ResponderLease, respond,
};
use noriba_messaging::net::{DeadlineStream, receive_message};
use noriba_pty::WakeFn;

use super::{IncomingMessage, PEER_DEADLINE};
use crate::messaging::admission::{Admission, ConnGate};
use crate::messaging::guard::ProjectGuard;
use crate::messaging::mirror_publish::MirrorGate;
use crate::messaging::registry::Registry;

/// What the accept loop and its peer threads share.
pub(super) struct ServeCtx {
    pub shutdown: Arc<AtomicBool>,
    pub queue: Arc<Mutex<Vec<IncomingMessage>>>,
    pub key: MasterKey,
    pub own: InstanceId,
    pub wake: WakeFn,
    pub mirror_gate: Arc<MirrorGate>,
    pub guard: ProjectGuard,
    pub admission: Arc<Admission>,
    pub registry: Arc<Registry>,
    /// Test seam (zero outside tests): a slow accept turn, so a drop proves its join is not on the dropping
    /// thread.
    pub stall: Duration,
    /// Peer threads started so far (tests: a refused connection must not add to it).
    pub spawned: Arc<AtomicUsize>,
}

/// The IPv4 address a peer connected from; a v4-mapped IPv6 address counts as its IPv4 form.
fn v4_of(addr: SocketAddr) -> Option<Ipv4Addr> {
    match addr.ip() {
        IpAddr::V4(ip) => Some(ip),
        IpAddr::V6(ip) => ip.to_ipv4_mapped(),
    }
}

/// Runs on the accept thread until `shutdown`. It never reads or writes a socket and never waits on one: a
/// refused connection is dropped here and costs no thread.
pub(super) fn accept_loop(listener: TcpListener, ctx: Arc<ServeCtx>) {
    while !ctx.shutdown.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, peer)) => admit_and_serve(stream, peer, &ctx),
            Err(_) => {
                // WouldBlock or a transient accept failure: poll again.
                thread::sleep(Duration::from_millis(50));
            }
        }
        if !ctx.stall.is_zero() {
            thread::sleep(ctx.stall);
        }
    }
}

fn admit_and_serve(stream: TcpStream, peer: SocketAddr, ctx: &Arc<ServeCtx>) {
    let Some(ip) = v4_of(peer) else {
        tracing::debug!("messaging: a peer without an IPv4 address was closed");
        return;
    };
    let Some(gate) = ctx.admission.admit(ip, &ctx.guard) else {
        tracing::debug!("messaging: a peer was not admitted");
        return;
    };
    let serve = ctx.clone();
    let spawned = thread::Builder::new()
        .name("noriba-messaging-peer".into())
        .spawn(move || serve_peer(stream, ip, gate, &serve));
    // A failed spawn drops the closure, and with it the stream and the gate (which gives its slot back).
    match spawned {
        Ok(_) => {
            ctx.spawned.fetch_add(1, Ordering::Relaxed);
        }
        Err(e) => tracing::warn!("messaging: cannot serve a peer: {e}"),
    }
}

/// One `DeadlineStream` read and written through a shared handle, so the gate (which `respond` holds apart from
/// the stream) can move its deadline once msg1 is complete. The handle is used from one thread, and `respond`
/// calls the gate only between reads, so the `RefCell` is never borrowed twice.
struct SharedStream(Rc<RefCell<DeadlineStream>>);

impl Read for SharedStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().read(buf)
    }
}

impl Write for SharedStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.borrow_mut().flush()
    }
}

/// `ConnGate` plus the end of the msg1 deadline: `respond` calls `begin` once msg1 is complete, and from then
/// on the connection has the whole handshake deadline (counted from the accept).
struct PhasedGate {
    gate: ConnGate,
    stream: Rc<RefCell<DeadlineStream>>,
}

impl ResponderGate for PhasedGate {
    fn begin(&mut self, ticketed: bool) -> Result<Box<dyn ResponderLease>, ()> {
        let lease = self.gate.begin(ticketed)?;
        // The handshake deadline starts with the handshake, once the admission let it begin.
        self.stream
            .borrow_mut()
            .set_deadline(self.gate.accepted() + PEER_DEADLINE);
        Ok(lease)
    }
}

/// One admitted peer: authenticate, read its single frame, queue it and wake the app (a mirror peer is handed
/// to the publishers). msg1 is bound by the admission's deadline and everything by `PEER_DEADLINE`, both from
/// the accept. `gate` owns the connection's pre-msg1 slot and goes back to the admission when this ends.
fn serve_peer(stream: TcpStream, ip: Ipv4Addr, gate: ConnGate, ctx: &ServeCtx) {
    let _ = stream.set_nonblocking(false);
    // Before the first read: a cutover from here on shuts this stream down, and a closed registry (the epoch
    // is over) refuses it.
    let Ok(registration) = ctx.registry.register(&stream) else {
        tracing::debug!("messaging: a peer of an ended credential epoch was closed");
        return;
    };
    // The endpoints come from the accepted socket the handshake runs on, not from the listening one.
    let ends = match Endpoints::of_responder(&stream) {
        Ok(e) => e,
        Err(e) => {
            tracing::debug!("messaging peer refused, no usable endpoints: {e}");
            return;
        }
    };
    let epoch = gate.epoch();
    let stream = Rc::new(RefCell::new(DeadlineStream::new(
        stream,
        gate.msg1_deadline(),
    )));
    let mut phased = PhasedGate {
        gate,
        stream: stream.clone(),
    };
    let result = respond(
        &mut SharedStream(stream.clone()),
        ends,
        &ctx.key,
        CI_LAN,
        &[Kind::Message, Kind::Mirror],
        ctx.own,
        &ctx.guard,
        &mut phased,
    );
    // The handshake's end settles into the guard under the epoch of the accept; `true` means a mismatch notice
    // became due, which only the UI thread can show.
    let end = result.as_ref().map(|_| ()).map_err(|f| *f);
    if ctx.guard.on_responder_end(epoch, ip, end) {
        (ctx.wake)();
    }
    let mut session = match result {
        Ok(s) => s,
        Err(f) => {
            tracing::debug!("messaging handshake rejected: {}", f.error);
            return;
        }
    };
    // Ta was verified: a full CPace with this peer, whatever it was offered (a ticket proof alone never gets
    // here). The responder records no verified listener; that is the dialling side's (Tasks 21b / 22).
    ctx.guard.on_peer_proved(epoch, session.peer_instance);
    drop(phased);
    let Ok(stream) = Rc::try_unwrap(stream).map(RefCell::into_inner) else {
        return;
    };
    let mut stream = stream;
    if session.kind == Kind::Mirror {
        // A subscriber lives on its own threads and keeps this connection's registration in the epoch's registry.
        ctx.mirror_gate
            .accept(stream.into_inner(), session, ip, registration);
        return;
    }
    let Ok(payload) = receive_message(&mut session, &mut stream) else {
        return;
    };
    drop(registration);
    if let Ok(mut q) = ctx.queue.lock() {
        q.push(IncomingMessage {
            target_id: payload.target_id,
            target_role: payload.target_role,
            content: payload.content,
            no_enter: payload.no_enter,
            sender_host: payload.sender_host,
            sender_term: payload.sender_term,
            sender_role: payload.sender_role,
        });
        drop(q);
        (ctx.wake)();
    }
}
