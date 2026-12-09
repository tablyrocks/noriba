//! One accepted peer of the messaging host (split out of `host.rs`).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use noriba_messaging::cpace::CI_LAN;
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::handshake::{Endpoints, InstanceId, Kind, respond};
use noriba_messaging::net::{DeadlineStream, receive_message};
use noriba_pty::WakeFn;

use super::{IncomingMessage, PEER_DEADLINE};
use crate::messaging::guard::OpenPolicy;
use crate::messaging::mirror_publish::MirrorGate;

/// Counts one peer being served; released when the worker ends, however it ends.
pub(super) struct InflightSlot(Arc<AtomicUsize>);

impl InflightSlot {
    pub(super) fn take(counter: &Arc<AtomicUsize>) -> Self {
        counter.fetch_add(1, Ordering::AcqRel);
        Self(counter.clone())
    }
}

impl Drop for InflightSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// One accepted peer: authenticate, read its single frame, queue it and wake
/// the app. Everything is bounded by `PEER_DEADLINE`. `own` is this host's
/// instance, announced to the peer in the handshake.
pub(super) fn serve_peer(
    stream: std::net::TcpStream,
    master_key: &MasterKey,
    own: InstanceId,
    queue: &Mutex<Vec<IncomingMessage>>,
    wake: &WakeFn,
    gate: &MirrorGate,
    slot: InflightSlot,
) {
    let _ = stream.set_nonblocking(false);
    // The endpoints come from the accepted socket the handshake runs on, not from the listening one.
    let ends = match Endpoints::of_responder(&stream) {
        Ok(e) => e,
        Err(e) => {
            tracing::debug!("messaging peer refused, no usable endpoints: {e}");
            return;
        }
    };
    let mut stream = DeadlineStream::new(stream, Instant::now() + PEER_DEADLINE);
    // Interim open policy (Task 20b replaces it): no tickets, no budgets.
    let mut open = OpenPolicy;
    let mut session = match respond(
        &mut stream,
        ends,
        master_key,
        CI_LAN,
        &[Kind::Message, Kind::Mirror],
        own,
        &OpenPolicy,
        &mut open,
    ) {
        Ok(s) => s,
        Err(f) => {
            tracing::debug!("messaging handshake rejected: {}", f.error);
            return;
        }
    };
    if session.kind == Kind::Mirror {
        // A subscriber lives on its own threads: free the in-flight slot now.
        drop(slot);
        gate.accept(stream.into_inner(), session);
        return;
    }
    let _slot = slot;
    let Ok(payload) = receive_message(&mut session, &mut stream) else {
        return;
    };
    if let Ok(mut q) = queue.lock() {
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
        wake();
    }
}
