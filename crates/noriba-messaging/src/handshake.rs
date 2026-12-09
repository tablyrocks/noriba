//! Handshake wire types, the CPace key schedule, the transcript tags (spec 5.2).
//!
//! Everything here is pure: no I/O besides reading the two socket addresses. `initiate` / `respond` come
//! later and will narrow the key-schedule items to `pub(crate)`.

use crate::cpace::{Isk, prepend_len};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::Sha512;
use std::net::{SocketAddr, SocketAddrV4, TcpStream};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

#[cfg(test)]
mod vectors;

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
    #[error("ticket rejected by the peer")]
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

/// How far the peer got before a failure (backoff and notification accounting, spec 5.7).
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

    /// The responder's view, taken from the accepted socket (not the listening one).
    pub fn of_responder(s: &TcpStream) -> Result<Self, HandshakeError> {
        Ok(Self {
            initiator: socket_v4(s.peer_addr().map_err(io_kind)?)?,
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
pub struct Keys {
    pub kc_i: Zeroizing<[u8; 64]>,
    pub kc_r: Zeroizing<[u8; 64]>,
    pub i2r: Zeroizing<[u8; 32]>,
    pub r2i: Zeroizing<[u8; 32]>,
    pub ticket_id: [u8; 16],
    pub ticket_secret: Zeroizing<[u8; 32]>,
}

/// HKDF-SHA512 (no salt) over the ISK, one `expand` per label.
pub fn derive_keys(isk: &Isk) -> Keys {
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
pub struct Transcript<'a> {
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
pub fn tag_r(kc_r: &[u8; 64], t: &Transcript) -> [u8; 32] {
    tag(kc_r, b"R", t)
}

/// The initiator's tag `Ta`.
pub fn tag_i(kc_i: &[u8; 64], t: &Transcript) -> [u8; 32] {
    tag(kc_i, b"I", t)
}

/// True only for exactly 32 bytes equal to `expected`, compared in constant time.
pub fn verify_tag(expected: &[u8; 32], got: &[u8]) -> bool {
    got.len() == 32 && bool::from(expected[..].ct_eq(got))
}
