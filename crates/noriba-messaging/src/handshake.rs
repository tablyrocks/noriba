//! Handshake wire types, the CPace key schedule, the transcript tags (spec 5.2).
//!
//! The key schedule and the transcript tags are pure; `initiate` / `respond` (child modules) run the
//! handshake over a stream and hand back a `Session` whose keys never leave it.

use crate::cpace::{Isk, prepend_len};
use crate::frame::{FrameReader, FrameWriter, MAX_MESSAGE_FRAME, MAX_MIRROR_FRAME};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::Sha512;
use std::io::Read;
use std::net::{SocketAddr, SocketAddrV4, TcpStream};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

mod initiator;
mod responder;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests_bare;
#[cfg(test)]
mod tests_legacy;
#[cfg(test)]
mod tests_ticket;
#[cfg(test)]
mod vectors;

pub use initiator::initiate;
pub use responder::respond;

/// Magic that opens msg1 and msg2.
pub const MAGIC: &[u8; 4] = b"NRB2";

/// What the connection is for; the byte travels in AD.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Message = 1,
    Mirror = 2,
}

/// A host's per-launch identity (the second half of AD).
pub type InstanceId = [u8; 16];

/// Why a handshake step failed. `Display` names the kind only, never bytes or secrets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HandshakeError {
    #[error("confirmation tag mismatch")]
    BadTag,
    #[error("peer abandoned the handshake")]
    Abandoned,
    #[error("peer is this instance")]
    SelfPeer,
    #[error("peer is not the expected instance")]
    WrongPeer,
    /// Initiator: the peer refused our ticket offer; responder: this side refused the offer; adds nothing on
    /// either side.
    #[error("ticket offer refused")]
    Rejected,
    #[error("handshake refused before reply")]
    Refused,
    #[error("no handshake budget")]
    NoBudget,
    #[error("protocol violation")]
    Protocol,
    #[error("i/o error: {0}")]
    Io(std::io::ErrorKind),
}

/// How far the peer got before a failure (backoff and notification accounting, spec 5.7). Meaningful on the
/// responder side only: initiator failures always report `AfterMsg1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    BeforeMsg1Byte,
    PartialMsg1,
    AfterMsg1,
}

/// Context the caller needs to settle backoff and notifications (spec 5.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandshakeFailure {
    pub error: HandshakeError,
    /// The connection offered (initiator) or was offered (responder) a ticket, so a failure is never counted.
    pub ticketed: bool,
    pub stage: Stage,
    pub tags_verified: bool,
}

/// Both TCP endpoints as one side sees them; built only from a `TcpStream` (tests: explicit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Endpoints {
    initiator: SocketAddrV4,
    responder: SocketAddrV4,
}

/// IPv4 view of a socket address; a v4-mapped IPv6 address maps to its IPv4 form, anything else is a
/// protocol error (the LAN transport is IPv4 only).
fn socket_v4(a: SocketAddr) -> Result<SocketAddrV4, HandshakeError> {
    match a {
        SocketAddr::V4(v4) => Ok(v4),
        SocketAddr::V6(v6) => v6
            .ip()
            .to_ipv4_mapped()
            .map(|ip| SocketAddrV4::new(ip, v6.port()))
            .ok_or(HandshakeError::Protocol),
    }
}

fn io_kind(e: std::io::Error) -> HandshakeError {
    HandshakeError::Io(e.kind())
}

impl Endpoints {
    /// The initiator's view: its own source address and the address it dialled.
    pub fn of_initiator(s: &TcpStream) -> Result<Self, HandshakeError> {
        Ok(Self {
            initiator: socket_v4(s.local_addr().map_err(io_kind)?)?,
            responder: socket_v4(s.peer_addr().map_err(io_kind)?)?,
        })
    }

    /// The responder's view, taken from the accepted socket (not the listening one). `peer` is the address
    /// `accept` returned with `s`: on macOS 27 `peer_addr` (getpeername) fails with EINVAL on a socket accepted
    /// from one of the Mac's own non-loopback addresses, while `accept` reports it correctly.
    pub fn of_responder(s: &TcpStream, peer: SocketAddr) -> Result<Self, HandshakeError> {
        Ok(Self {
            initiator: socket_v4(peer)?,
            responder: socket_v4(s.local_addr().map_err(io_kind)?)?,
        })
    }

    /// Explicit addresses; tests only, so product code cannot detach the binding from the socket.
    #[cfg(test)]
    pub fn explicit(initiator: SocketAddrV4, responder: SocketAddrV4) -> Self {
        Self {
            initiator,
            responder,
        }
    }

    /// `addr4 || port (big-endian)` for the initiator and the responder.
    pub fn encode(&self) -> ([u8; 6], [u8; 6]) {
        fn one(a: &SocketAddrV4) -> [u8; 6] {
            let mut b = [0u8; 6];
            b[..4].copy_from_slice(&a.ip().octets());
            b[4..].copy_from_slice(&a.port().to_be_bytes());
            b
        }
        (one(&self.initiator), one(&self.responder))
    }
}

/// Keys derived from one ISK, each under its own label. No `Debug`: every field but the id is secret.
pub(crate) struct Keys {
    pub kc_i: Zeroizing<[u8; 64]>,
    pub kc_r: Zeroizing<[u8; 64]>,
    pub i2r: Zeroizing<[u8; 32]>,
    pub r2i: Zeroizing<[u8; 32]>,
    pub ticket_id: [u8; 16],
    pub ticket_secret: Zeroizing<[u8; 32]>,
}

/// HKDF-SHA512 (no salt) over the ISK, one `expand` per label.
pub(crate) fn derive_keys(isk: &Isk) -> Keys {
    let hk = Hkdf::<Sha512>::new(None, isk.as_bytes());
    fn out<const N: usize>(hk: &Hkdf<Sha512>, info: &[u8]) -> Zeroizing<[u8; N]> {
        let mut b = Zeroizing::new([0u8; N]);
        hk.expand(info, &mut b[..])
            .expect("output length is below 255 hash blocks");
        b
    }
    let ticket_id = *out::<16>(&hk, b"noriba-cpace/v1 ticket-id");
    Keys {
        kc_i: out(&hk, b"noriba-cpace/v1 kc-i"),
        kc_r: out(&hk, b"noriba-cpace/v1 kc-r"),
        i2r: out(&hk, b"noriba-cpace/v1 i2r"),
        r2i: out(&hk, b"noriba-cpace/v1 r2i"),
        ticket_id,
        ticket_secret: out(&hk, b"noriba-cpace/v1 ticket"),
    }
}

pub(crate) type HmacSha512 = Hmac<Sha512>;

/// Feeds `lv(part)` (LEB128 length, then the bytes) into a MAC; the prefix is `cpace`'s.
pub(crate) fn mac_lv(m: &mut HmacSha512, part: &[u8]) {
    let (buf, n) = prepend_len(part.len());
    m.update(&buf[..n]);
    m.update(part);
}

/// The handshake record both confirmation tags cover (spec 5.2): offer flag, msg2 type, both TCP
/// endpoints, both shares with their AD, and the ticket exchange itself.
pub(crate) struct Transcript<'a> {
    pub offer: u8,
    pub msg2_type: u8,
    pub ends: Endpoints,
    pub ya: &'a [u8],
    pub ad_a: &'a [u8],
    pub yb: &'a [u8],
    pub ad_b: &'a [u8],
    pub offer_ext: &'a [u8],
    pub ack_proof: &'a [u8],
}

/// `HMAC-SHA512(kc, label || transcript)[..32]`.
fn tag(kc: &[u8; 64], label: &[u8; 1], t: &Transcript) -> [u8; 32] {
    let mut m = HmacSha512::new_from_slice(kc).expect("HMAC takes a key of any length");
    m.update(label);
    m.update(&[t.offer, t.msg2_type]);
    let (i, r) = t.ends.encode();
    for part in [
        &i[..],
        &r[..],
        t.ya,
        t.ad_a,
        t.yb,
        t.ad_b,
        t.offer_ext,
        t.ack_proof,
    ] {
        mac_lv(&mut m, part);
    }
    let full = m.finalize().into_bytes();
    let mut out = [0u8; 32];
    out.copy_from_slice(&full[..32]);
    out
}

/// The responder's tag `Tb`.
pub(crate) fn tag_r(kc_r: &[u8; 64], t: &Transcript) -> [u8; 32] {
    tag(kc_r, b"R", t)
}

/// The initiator's tag `Ta`.
pub(crate) fn tag_i(kc_i: &[u8; 64], t: &Transcript) -> [u8; 32] {
    tag(kc_i, b"I", t)
}

/// True only for exactly 32 bytes equal to `expected`, compared in constant time.
pub(crate) fn verify_tag(expected: &[u8; 32], got: &[u8]) -> bool {
    got.len() == 32 && bool::from(expected[..].ct_eq(got))
}

/// Hold on the send budget for a bare (ticketless) attempt: dropping it refunds, `spend` only on `BadTag`.
pub trait SendLease: Send {
    fn spend(self: Box<Self>);
}

/// A copy of a ticket, taken before connecting so the attempt survives the ticket's expiry or eviction.
pub struct TicketCopy {
    pub id: [u8; 16],
    pub secret: Zeroizing<[u8; 32]>,
    pub peer: InstanceId,
}

/// Decided before connecting and never changed afterwards (spec 5.2 "つなぐ前に決める").
pub enum OfferPlan {
    Ticketed { ticket: TicketCopy, counter: u64 },
    Bare(Box<dyn SendLease>),
}

/// A ticket the connection can create once the caller sees the peer finish CPace (mirror connections only).
pub struct PendingTicket {
    pub id: [u8; 16],
    pub secret: Zeroizing<[u8; 32]>,
    pub peer: InstanceId,
    pub epoch: u64,
}

/// An authenticated connection: the two frame halves, who the peer is and what it may add to the ticket table.
pub struct Session {
    pub send: FrameWriter,
    pub recv: FrameReader,
    pub peer_instance: InstanceId,
    pub kind: Kind,
    pub ticketed: bool,
    pub epoch: u64,
    pub ticket: Option<PendingTicket>,
}

/// Per project (implemented by noriba-gui's `ProjectGuard`; tests: a fake).
pub trait TicketPolicy: Send + Sync {
    fn epoch(&self) -> u64;
    /// Copy of a live ticket for `id` bound to `peer`, with the epoch it was read in.
    fn ticket_for_offer(&self, id: &[u8; 16], peer: &InstanceId) -> Option<(TicketCopy, u64)>;
    /// Under the lock: ticket still there, same epoch, window accepts `counter` → mark window and "used".
    fn accept_offer(&self, id: &[u8; 16], epoch: u64, counter: u64) -> bool;
    /// Initiator saw a valid ack_proof for `id`.
    fn mark_used(&self, id: &[u8; 16], epoch: u64);
}

/// Responder-side hold: drop after `msg2_write_started` without `succeed` = spend; before = refund.
pub trait ResponderLease: Send {
    fn msg2_write_started(&mut self);
    fn succeed(self: Box<Self>);
}

/// Per connection (owns its pre-msg1 slot): step 4 swaps it for a handshake slot (+ receive-budget hold unless
/// ticketed) under one lock.
pub trait ResponderGate {
    // The plan's Interfaces block fixes `Err(())`: a refusal carries no detail, the caller only needs the fact.
    #[allow(clippy::result_unit_err)]
    fn begin(&mut self, ticketed: bool) -> Result<Box<dyn ResponderLease>, ()>;
}

/// Length of AD (`kind || instance`) and of a CPace share on the wire.
pub(crate) const AD_LEN: usize = 17;
pub(crate) const SHARE_LEN: usize = 32;
/// msg1 without a ticket: magic, sid, AD length byte, ADa, Ya, offer.
pub(crate) const MSG1_LEN: usize = 4 + 16 + 1 + AD_LEN + SHARE_LEN + 1;

/// The reader cap of a kind (spec 5.3): message frames are small, mirror frames carry screens.
pub(crate) fn frame_cap(kind: Kind) -> usize {
    match kind {
        Kind::Message => MAX_MESSAGE_FRAME,
        Kind::Mirror => MAX_MIRROR_FRAME,
    }
}

pub(crate) fn kind_from(b: u8) -> Option<Kind> {
    match b {
        1 => Some(Kind::Message),
        2 => Some(Kind::Mirror),
        _ => None,
    }
}

/// `read_exact` that keeps count of the bytes taken, so a failure says how far the peer got.
pub(crate) fn read_counted<R: Read>(
    r: &mut R,
    buf: &mut [u8],
    count: &mut usize,
) -> Result<(), HandshakeError> {
    let mut at = 0;
    while at < buf.len() {
        match r.read(&mut buf[at..]) {
            Ok(0) => return Err(HandshakeError::Io(std::io::ErrorKind::UnexpectedEof)),
            Ok(n) => {
                at += n;
                *count += n;
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(io_kind(e)),
        }
    }
    Ok(())
}

/// The session both sides build once the tags are verified. A ticket is created for mirror connections only.
pub(crate) fn make_session(
    keys: &Keys,
    initiator: bool,
    kind: Kind,
    peer: InstanceId,
    epoch: u64,
) -> Session {
    let (w, r) = if initiator {
        (&keys.i2r, &keys.r2i)
    } else {
        (&keys.r2i, &keys.i2r)
    };
    Session {
        send: FrameWriter::new(w),
        recv: FrameReader::new(r, frame_cap(kind)),
        peer_instance: peer,
        kind,
        ticketed: false,
        epoch,
        ticket: (kind == Kind::Mirror).then(|| PendingTicket {
            id: keys.ticket_id,
            secret: keys.ticket_secret.clone(),
            peer,
            epoch,
        }),
    }
}
