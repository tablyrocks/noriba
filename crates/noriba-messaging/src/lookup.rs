//! The NRBL lookup codec: a UDP query "which port does this project listen on?" and its answer.
//!
//! A named peer (a Tailscale address typed in `[network]`) cannot be found through mDNS, so the
//! asker sends a [`Query`] to the peer's lookup port and the responder answers with the TCP
//! listener port of the project whose tag was asked for. All integers are big endian.
//!
//! The query is padded to [`QUERY_LEN`] and the answer is only [`ANSWER_LEN`]: an answer is never
//! larger than the query that caused it, so the responder cannot be used to amplify traffic
//! toward a spoofed source address.
//!
//! The tag is `crypto::project_tag`, a hash of the project NAME only (never of the passcode). It is
//! already public in the mDNS TXT record, so putting it on the wire reveals nothing new, and an
//! answer is never trusted: the CPace handshake that follows still authenticates the peer.

/// The first four bytes of every lookup datagram.
pub const LOOKUP_MAGIC: &[u8; 4] = b"NRBL";
/// The only wire version.
pub const LOOKUP_VERSION: u8 = 1;
/// The exact size of a query datagram.
pub const QUERY_LEN: usize = 96;
/// The exact size of an answer datagram; smaller than [`QUERY_LEN`] on purpose.
pub const ANSWER_LEN: usize = 48;

const KIND_QUERY: u8 = 0x01;
const KIND_ANSWER: u8 = 0x02;

/// Header bytes before the nonce: magic, version, kind.
const NONCE_AT: usize = 6;
const TAG_AT: usize = NONCE_AT + 8;
const BODY_END: usize = TAG_AT + 32;

/// A project tag as raw bytes (the decoded `crypto::project_tag`).
pub type Tag = [u8; 32];

/// Decodes the 64-hex `crypto::project_tag` (either case) into bytes; anything else is `None`.
pub fn tag_bytes(project_tag_hex: &str) -> Option<Tag> {
    let b = project_tag_hex.as_bytes();
    if b.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = (nibble(b[2 * i])? << 4) | nibble(b[2 * i + 1])?;
    }
    Some(out)
}

fn nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// Checks magic, version and kind of a datagram already known to have the exact length.
fn header_ok(b: &[u8], kind: u8) -> bool {
    &b[..4] == LOOKUP_MAGIC && b[4] == LOOKUP_VERSION && b[5] == kind
}

fn fill_body(out: &mut [u8], kind: u8, nonce: &[u8; 8], tag: &Tag) {
    out[..4].copy_from_slice(LOOKUP_MAGIC);
    out[4] = LOOKUP_VERSION;
    out[5] = kind;
    out[NONCE_AT..TAG_AT].copy_from_slice(nonce);
    out[TAG_AT..BODY_END].copy_from_slice(tag);
}

fn read_body(b: &[u8]) -> ([u8; 8], Tag) {
    let mut nonce = [0u8; 8];
    nonce.copy_from_slice(&b[NONCE_AT..TAG_AT]);
    let mut tag = [0u8; 32];
    tag.copy_from_slice(&b[TAG_AT..BODY_END]);
    (nonce, tag)
}

/// "Which port do you listen on for this project?"
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Query {
    pub nonce: [u8; 8],
    pub tag: Tag,
}

impl Query {
    /// Encodes the query; the padding is written as zeros.
    pub fn encode(&self) -> [u8; QUERY_LEN] {
        let mut out = [0u8; QUERY_LEN];
        fill_body(&mut out, KIND_QUERY, &self.nonce, &self.tag);
        out
    }

    /// Decodes a query. Only the exact length is accepted; the padding may hold any bytes.
    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() != QUERY_LEN || !header_ok(b, KIND_QUERY) {
            return None;
        }
        let (nonce, tag) = read_body(b);
        Some(Self { nonce, tag })
    }
}

/// The answer to a [`Query`]: the TCP listener port of the project, echoing nonce and tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Answer {
    pub nonce: [u8; 8],
    pub tag: Tag,
    pub port: u16,
}

impl Answer {
    pub fn encode(&self) -> [u8; ANSWER_LEN] {
        let mut out = [0u8; ANSWER_LEN];
        fill_body(&mut out, KIND_ANSWER, &self.nonce, &self.tag);
        out[BODY_END..].copy_from_slice(&self.port.to_be_bytes());
        out
    }

    /// Decodes an answer. Only the exact length is accepted, and port 0 is refused.
    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() != ANSWER_LEN || !header_ok(b, KIND_ANSWER) {
            return None;
        }
        let port = u16::from_be_bytes([b[BODY_END], b[BODY_END + 1]]);
        if port == 0 {
            return None;
        }
        let (nonce, tag) = read_body(b);
        Some(Self { nonce, tag, port })
    }
}

pub use crate::lookup_peer::{Asker, AskerEvent, Responder};

#[cfg(test)]
#[path = "lookup_tests.rs"]
mod tests;
