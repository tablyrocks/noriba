//! CPace (draft-irtf-cfrg-cpace-21) over ristretto255 + SHA-512, initiator-responder mode.
//!
//! Point encoding / decoding, `from_uniform_bytes` and the constant-time scalar multiplication come from
//! `curve25519-dalek`. Inputs to SHA-512 are streamed part by part, secrets live in `Zeroizing`, and every
//! received point is checked with `is_identity()` (never by comparing compressed bytes).

use curve25519_dalek::ristretto::{CompressedRistretto, RistrettoPoint};
use curve25519_dalek::scalar::Scalar;
use curve25519_dalek::traits::IsIdentity;
use rand::RngCore;
use rand::rngs::OsRng;
use sha2::digest::generic_array::GenericArray;
use sha2::{Digest, Sha512};
use std::ops::Mul;
use zeroize::Zeroizing;

/// Domain separation identifier of the generator derivation (draft §B.3).
pub const DSI: &[u8] = b"CPaceRistretto255";
/// Domain separation identifier of the ISK derivation (draft §B.3).
pub const DSI_ISK: &[u8] = b"CPaceRistretto255_ISK";
/// Channel identifier of the LAN transport.
pub const CI_LAN: &[u8] = b"noriba-cpace-lan/v1";

/// SHA-512 input block size in bytes (draft `H.s_in_bytes`).
const BLOCK: usize = 128;

/// 64-byte intermediate shared secret, wiped on drop. No Debug output of the bytes.
pub struct Isk(Zeroizing<[u8; 64]>);

impl Isk {
    /// The 64 ISK bytes; secret, never to be logged or printed.
    pub fn as_bytes(&self) -> &[u8; 64] {
        &self.0
    }

    /// Wraps fixed bytes so the key-schedule vectors can start from a known ISK.
    #[cfg(test)]
    pub(crate) fn from_bytes(bytes: [u8; 64]) -> Self {
        Isk(Zeroizing::new(bytes))
    }
}

impl std::fmt::Debug for Isk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Isk(..)")
    }
}

/// Why a CPace step aborted; carries no secret.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CpaceError {
    #[error("invalid point")]
    InvalidPoint,
    #[error("identity generator")]
    IdentityGenerator,
    #[error("identity shared point")]
    IdentityK,
}

/// LEB128 encoding of a length: the bytes and how many of them are used.
pub(crate) fn prepend_len(len: usize) -> ([u8; 10], usize) {
    let mut buf = [0u8; 10];
    let mut n = len;
    let mut i = 0;
    loop {
        let low = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            buf[i] = low;
            return (buf, i + 1);
        }
        buf[i] = low | 0x80;
        i += 1;
    }
}

/// Feeds `prepend_len(part) || part` into the hash without building a buffer.
fn feed_lv(h: &mut Sha512, part: &[u8]) {
    let (buf, n) = prepend_len(part.len());
    h.update(&buf[..n]);
    h.update(part);
}

/// Feeds `prepend_len(zeros) || zeros` for a run of `count` zero bytes (`count <= BLOCK`).
fn feed_lv_zeros(h: &mut Sha512, count: usize) {
    const ZEROS: [u8; BLOCK] = [0u8; BLOCK];
    let (buf, n) = prepend_len(count);
    h.update(&buf[..n]);
    h.update(&ZEROS[..count]);
}

/// `len_zpad = max(0, 128 - 1 - len(prepend_len(prs)) - len(prepend_len(DSI)))` where `prepend_len(x)`
/// includes `x` itself (draft section 8.1, code in A.2).
fn len_zpad(prs_len: usize) -> usize {
    let lv_len = |len: usize| prepend_len(len).1 + len;
    (BLOCK - 1)
        .saturating_sub(lv_len(prs_len))
        .saturating_sub(lv_len(DSI.len()))
}

/// SHA-512 of `lv_cat(DSI, prs, zero_bytes(len_zpad), ci, sid)`.
fn generator_hash(prs: &[u8], ci: &[u8], sid: &[u8; 16]) -> Zeroizing<[u8; 64]> {
    let mut h = Sha512::new();
    feed_lv(&mut h, DSI);
    feed_lv(&mut h, prs);
    feed_lv_zeros(&mut h, len_zpad(prs.len()));
    feed_lv(&mut h, ci);
    feed_lv(&mut h, sid);
    let mut out = Zeroizing::new([0u8; 64]);
    h.finalize_into(GenericArray::from_mut_slice(&mut out[..]));
    out
}

/// Maps a generator hash to a point; the identity aborts.
fn point_from_hash(hash: &[u8; 64]) -> Result<Zeroizing<RistrettoPoint>, CpaceError> {
    let g = Zeroizing::new(RistrettoPoint::from_uniform_bytes(hash));
    if g.is_identity() {
        return Err(CpaceError::IdentityGenerator);
    }
    Ok(g)
}

fn generator(
    prs: &[u8],
    ci: &[u8],
    sid: &[u8; 16],
) -> Result<Zeroizing<RistrettoPoint>, CpaceError> {
    point_from_hash(&generator_hash(prs, ci, sid))
}

/// Draws a scalar from 64-byte wide samples, retrying while it is zero.
fn sample_scalar_from(mut source: impl FnMut() -> Zeroizing<[u8; 64]>) -> Zeroizing<Scalar> {
    loop {
        let wide = source();
        let s = Zeroizing::new(Scalar::from_bytes_mod_order_wide(&wide));
        if *s != Scalar::ZERO {
            return s;
        }
    }
}

/// A fresh scalar from the OS random number generator for every connection.
fn sample_scalar() -> Zeroizing<Scalar> {
    sample_scalar_from(|| {
        let mut wide = Zeroizing::new([0u8; 64]);
        OsRng.fill_bytes(&mut wide[..]);
        wide
    })
}

/// Decodes a received point: exactly 32 bytes, a canonical ristretto255 encoding, not the identity.
fn decode_point(bytes: &[u8]) -> Result<RistrettoPoint, CpaceError> {
    let compressed =
        CompressedRistretto::from_slice(bytes).map_err(|_| CpaceError::InvalidPoint)?;
    let point = compressed.decompress().ok_or(CpaceError::InvalidPoint)?;
    if point.is_identity() {
        return Err(CpaceError::InvalidPoint);
    }
    Ok(point)
}

/// The shared secret point K = scalar * point, encoded; the identity aborts.
fn shared_k(scalar: &Scalar, point: &RistrettoPoint) -> Result<Zeroizing<[u8; 32]>, CpaceError> {
    let k = Zeroizing::new(point * scalar);
    if k.is_identity() {
        return Err(CpaceError::IdentityK);
    }
    Ok(Zeroizing::new(k.compress().to_bytes()))
}

/// ISK = SHA-512(lv_cat(DSI_ISK, sid, K) || lv_cat(Ya, ADa) || lv_cat(Yb, ADb)); Ya / Yb are the bytes
/// exactly as sent or received.
fn derive_isk(sid: &[u8; 16], k: &[u8; 32], ya: &[u8], ad_a: &[u8], yb: &[u8], ad_b: &[u8]) -> Isk {
    let mut h = Sha512::new();
    feed_lv(&mut h, DSI_ISK);
    feed_lv(&mut h, sid);
    feed_lv(&mut h, k);
    feed_lv(&mut h, ya);
    feed_lv(&mut h, ad_a);
    feed_lv(&mut h, yb);
    feed_lv(&mut h, ad_b);
    let mut out = Zeroizing::new([0u8; 64]);
    h.finalize_into(GenericArray::from_mut_slice(&mut out[..]));
    Isk(out)
}

/// The initiator's state between `start` and `finish`.
pub struct Initiator {
    scalar: Zeroizing<Scalar>,
    ya: [u8; 32],
    ad_a: Vec<u8>,
    sid: [u8; 16],
}

fn start_with(
    prs: &[u8],
    ci: &[u8],
    sid: &[u8; 16],
    ad_a: &[u8],
    scalar: Zeroizing<Scalar>,
) -> Result<([u8; 32], Initiator), CpaceError> {
    let g = generator(prs, ci, sid)?;
    // Explicit trait call: both operands by reference, so no unzeroized copy of the secret scalar or generator
    // is made; `&a * &b` trips clippy `op_ref`, and `*g * *scalar` would bring the by-value copies back.
    let ya = Mul::mul(&*g, &*scalar).compress().to_bytes();
    Ok((
        ya,
        Initiator {
            scalar,
            ya,
            ad_a: ad_a.to_vec(),
            sid: *sid,
        },
    ))
}

impl Initiator {
    /// Derives the generator and returns the message Ya to send plus the state for `finish`.
    pub fn start(
        prs: &[u8],
        ci: &[u8],
        sid: &[u8; 16],
        ad_a: &[u8],
    ) -> Result<([u8; 32], Initiator), CpaceError> {
        start_with(prs, ci, sid, ad_a, sample_scalar())
    }

    /// Completes the run with the responder's Yb and ADb and returns the ISK.
    pub fn finish(self, yb: &[u8], ad_b: &[u8]) -> Result<Isk, CpaceError> {
        let yb_point = decode_point(yb)?;
        let k = shared_k(&self.scalar, &yb_point)?;
        Ok(derive_isk(&self.sid, &k, &self.ya, &self.ad_a, yb, ad_b))
    }
}

/// The responder side of CPace; stateless, one `respond` call does the whole run.
pub struct Responder;

fn respond_with(
    ya: &[u8],
    prs: &[u8],
    ci: &[u8],
    sid: &[u8; 16],
    ad_a: &[u8],
    ad_b: &[u8],
    scalar: Zeroizing<Scalar>,
) -> Result<([u8; 32], Isk), CpaceError> {
    let ya_point = decode_point(ya)?;
    #[cfg(test)]
    RESPONDER_COMPUTATIONS.with(|n| n.set(n.get() + 1));
    let g = generator(prs, ci, sid)?;
    // Explicit trait call: both operands by reference, so no unzeroized copy of the secret scalar or generator
    // is made; `&a * &b` trips clippy `op_ref`, and `*g * *scalar` would bring the by-value copies back.
    let yb = Mul::mul(&*g, &*scalar).compress().to_bytes();
    let k = shared_k(&scalar, &ya_point)?;
    let isk = derive_isk(sid, &k, ya, ad_a, &yb, ad_b);
    Ok((yb, isk))
}

#[cfg(test)]
thread_local! {
    /// How many responder computations (hash to curve, scalar multiplications) this thread has started.
    static RESPONDER_COMPUTATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The responder computations this thread has started (tests: work skipped by an early refusal shows here).
#[cfg(test)]
pub(crate) fn responder_computations() -> usize {
    RESPONDER_COMPUTATIONS.with(std::cell::Cell::get)
}

impl Responder {
    /// The cheap part of `respond`: whether `ya` is a valid point (32 bytes, canonical, not the identity). It
    /// does no hash to curve and no scalar multiplication, so a caller can refuse on other grounds first
    /// without paying for the run.
    pub fn check_ya(ya: &[u8]) -> Result<(), CpaceError> {
        decode_point(ya).map(|_| ())
    }

    /// Answers the initiator's Ya: returns the message Yb to send and the ISK.
    pub fn respond(
        ya: &[u8],
        prs: &[u8],
        ci: &[u8],
        sid: &[u8; 16],
        ad_a: &[u8],
        ad_b: &[u8],
    ) -> Result<([u8; 32], Isk), CpaceError> {
        respond_with(ya, prs, ci, sid, ad_a, ad_b, sample_scalar())
    }
}

#[cfg(test)]
mod tests;
