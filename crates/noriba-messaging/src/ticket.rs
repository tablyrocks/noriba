//! Ticket proofs, the offer extension and the replay window (spec 5.2 "合い鍵").

use crate::handshake::{HmacSha512, mac_lv};
use hmac::Mac;

#[cfg(test)]
mod tests;

/// `ticket_id (16) || counter (8, big-endian) || offer_proof (32)`.
pub const OFFER_EXT_LEN: usize = 56;

/// Fixed lengths of AD (kind + instance) and of a CPace share on the wire.
const AD_LEN: usize = 17;
const SHARE_LEN: usize = 32;

/// The ticket part of msg1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OfferExt {
    pub ticket_id: [u8; 16],
    pub counter: u64,
    pub proof: [u8; 32],
}

impl OfferExt {
    /// The wire form; the counter is big-endian.
    pub fn encode(&self) -> [u8; OFFER_EXT_LEN] {
        let mut b = [0u8; OFFER_EXT_LEN];
        b[..16].copy_from_slice(&self.ticket_id);
        b[16..24].copy_from_slice(&self.counter.to_be_bytes());
        b[24..].copy_from_slice(&self.proof);
        b
    }

    pub fn decode(b: &[u8; OFFER_EXT_LEN]) -> Self {
        let mut ticket_id = [0u8; 16];
        ticket_id.copy_from_slice(&b[..16]);
        let mut counter = [0u8; 8];
        counter.copy_from_slice(&b[16..24]);
        let mut proof = [0u8; 32];
        proof.copy_from_slice(&b[24..]);
        Self {
            ticket_id,
            counter: u64::from_be_bytes(counter),
            proof,
        }
    }
}

fn finish(m: HmacSha512) -> [u8; 32] {
    let full = m.finalize().into_bytes();
    let mut out = [0u8; 32];
    out.copy_from_slice(&full[..32]);
    out
}

fn keyed(secret: &[u8; 32], label: &[u8]) -> HmacSha512 {
    let mut m = HmacSha512::new_from_slice(secret).expect("HMAC takes a key of any length");
    m.update(label);
    m
}

/// The raw (not length-prefixed) join of `ADa || Ya` is unambiguous only because both have a fixed length:
/// ADa is 17 bytes and Ya is 32 bytes, which the debug assertions below enforce.
///
/// `HMAC-SHA512(secret, "noriba-ticket/v1 offer" || lv(ci) || counter || sid || ADa || Ya)[..32]`.
pub fn offer_proof(
    secret: &[u8; 32],
    ci: &[u8],
    counter: u64,
    sid: &[u8; 16],
    ad_a: &[u8],
    ya: &[u8],
) -> [u8; 32] {
    debug_assert_eq!((ad_a.len(), ya.len()), (AD_LEN, SHARE_LEN));
    let mut m = keyed(secret, b"noriba-ticket/v1 offer");
    mac_lv(&mut m, ci);
    m.update(&counter.to_be_bytes());
    m.update(sid);
    m.update(ad_a);
    m.update(ya);
    finish(m)
}

/// Same raw join of `ADa || Ya || ADb || Yb`: it needs the fixed lengths 17 / 32 / 17 / 32 (debug-asserted).
///
/// `HMAC-SHA512(secret, "noriba-ticket/v1 ack" || lv(ci) || lv(offer_ext) || sid || ADa || Ya || ADb || Yb)[..32]`.
// The plan's Interfaces block fixes these eight flat inputs (one per transcript part, so a swap is a type-visible
// slice mix-up in review); a wrapper struct would only move the same list elsewhere.
#[allow(clippy::too_many_arguments)]
pub fn ack_proof(
    secret: &[u8; 32],
    ci: &[u8],
    offer_ext: &[u8],
    sid: &[u8; 16],
    ad_a: &[u8],
    ya: &[u8],
    ad_b: &[u8],
    yb: &[u8],
) -> [u8; 32] {
    debug_assert_eq!(
        (ad_a.len(), ya.len(), ad_b.len(), yb.len()),
        (AD_LEN, SHARE_LEN, AD_LEN, SHARE_LEN)
    );
    let mut m = keyed(secret, b"noriba-ticket/v1 ack");
    mac_lv(&mut m, ci);
    mac_lv(&mut m, offer_ext);
    m.update(sid);
    m.update(ad_a);
    m.update(ya);
    m.update(ad_b);
    m.update(yb);
    finish(m)
}

/// Anti-replay window of 64 numbers, RFC 4303 §3.4.3 style; no clock.
#[derive(Default, Clone, Debug)]
pub struct ReplayWindow {
    /// Largest number accepted so far.
    high: u64,
    /// Bit `i` set = `high - i` was accepted.
    bits: u64,
}

impl ReplayWindow {
    /// Whether `n` would be accepted; never changes the window.
    pub fn check(&self, n: u64) -> bool {
        if n == 0 {
            return false;
        }
        if n > self.high {
            return true;
        }
        let back = self.high - n;
        back < 64 && (self.bits >> back) & 1 == 0
    }

    /// Accepts `n` once; false for 0, a number older than the window and a repeat.
    pub fn accept(&mut self, n: u64) -> bool {
        if !self.check(n) {
            return false;
        }
        if n > self.high {
            let shift = n - self.high;
            self.bits = if shift >= 64 { 0 } else { self.bits << shift };
            self.bits |= 1;
            self.high = n;
        } else {
            self.bits |= 1 << (self.high - n);
        }
        true
    }
}
