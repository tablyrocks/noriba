//! One accepted peer of the messaging host (split out of `host.rs`).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::net::{DeadlineStream, HandshakeKind, server_handshake_any};
use noriba_messaging::protocol::read_encrypted_frame;
use noriba_pty::WakeFn;

use super::{IncomingMessage, PEER_DEADLINE};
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
/// the app. Everything is bounded by `PEER_DEADLINE`.
pub(super) fn serve_peer(
    stream: std::net::TcpStream,
    master_key: &MasterKey,
    queue: &Mutex<Vec<IncomingMessage>>,
    wake: &WakeFn,
    gate: &MirrorGate,
    slot: InflightSlot,
) {
    let _ = stream.set_nonblocking(false);
    let mut stream = DeadlineStream::new(stream, Instant::now() + PEER_DEADLINE);
    let (session_key, kind) = match server_handshake_any(&mut stream, master_key) {
        Ok(k) => k,
        Err(e) => {
            tracing::debug!("messaging handshake rejected: {e}");
            return;
        }
    };
    if kind == HandshakeKind::Mirror {
        // A subscriber lives on its own threads: free the in-flight slot now.
        drop(slot);
        gate.accept(stream.into_inner(), session_key);
        return;
    }
    let _slot = slot;
    let Ok(payload) = read_encrypted_frame(&mut stream, &session_key) else {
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
