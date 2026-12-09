//! Differential tests: this CPace against `pakery-cpace` 0.6.2 (dev-dependency only).
//!
//! Both sides are driven by the same bytes. `pakery-cpace` only takes an RNG and draws the secret scalar as
//! one 64-byte `fill_bytes` call reduced mod the group order, so a deterministic `StreamRng` is given to it
//! while this implementation receives the first 64 bytes of an identical stream through the private
//! `start_with` / `respond_with` seams. Equal scalars must then give equal Ya, Yb and ISK.

use super::*;
use pakery_core::SharedSecret;
use pakery_cpace::{CpaceInitiator, CpaceMode, CpaceResponder};
use pakery_crypto::CpaceRistretto255;
use rand_core::{TryCryptoRng, TryRng};
use std::convert::Infallible;

/// Deterministic byte stream: SHA-512(seed || counter) blocks, read in order.
struct StreamRng {
    seed: [u8; 8],
    counter: u64,
    buf: Vec<u8>,
}

impl StreamRng {
    fn new(seed: u64) -> Self {
        Self {
            seed: seed.to_le_bytes(),
            counter: 0,
            buf: Vec::new(),
        }
    }

    fn take(&mut self, out: &mut [u8]) {
        while self.buf.len() < out.len() {
            let mut h = Sha512::new();
            h.update(self.seed);
            h.update(self.counter.to_le_bytes());
            self.counter += 1;
            self.buf.extend_from_slice(&h.finalize());
        }
        let rest = self.buf.split_off(out.len());
        out.copy_from_slice(&self.buf);
        self.buf = rest;
    }
}

impl TryRng for StreamRng {
    type Error = Infallible;
    fn try_next_u32(&mut self) -> Result<u32, Infallible> {
        let mut b = [0u8; 4];
        self.take(&mut b);
        Ok(u32::from_le_bytes(b))
    }
    fn try_next_u64(&mut self) -> Result<u64, Infallible> {
        let mut b = [0u8; 8];
        self.take(&mut b);
        Ok(u64::from_le_bytes(b))
    }
    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Infallible> {
        self.take(dst);
        Ok(())
    }
}

impl TryCryptoRng for StreamRng {}

/// The scalar this implementation derives from the first 64 bytes of the stream, as pakery does.
fn own_scalar(seed: u64) -> Zeroizing<Scalar> {
    let mut wide = Zeroizing::new([0u8; 64]);
    StreamRng::new(seed).take(&mut wide[..]);
    Zeroizing::new(Scalar::from_bytes_mod_order_wide(&wide))
}

fn bytes(len: usize, tag: u8) -> Vec<u8> {
    (0..len).map(|i| (i as u8).wrapping_mul(31) ^ tag).collect()
}

fn isk_of(s: &SharedSecret) -> Vec<u8> {
    s.as_bytes().to_vec()
}

const LENS: [usize; 5] = [0, 1, 127, 128, 200];

/// Calls `f(prs, ci, sid, ad_a, ad_b, seed)` over every length in `LENS` for each of the five inputs,
/// varying one at a time plus an all-equal row, so every block boundary is hit for every input.
fn for_each_case(mut f: impl FnMut(&[u8], &[u8], [u8; 16], &[u8], &[u8], u64)) {
    let mut seed = 1u64;
    for &len in &LENS {
        for which in 0..6 {
            let n = |w: usize| if which == w || which == 5 { len } else { 9 };
            let prs = bytes(n(0), 1);
            let ci = bytes(n(1), 2);
            let ad_a = bytes(n(3), 4);
            let ad_b = bytes(n(4), 5);
            // `sid` is exactly 16 bytes in this implementation; pakery accepts any length, so the length
            // sweep over sid is covered by `sid_is_sixteen_bytes_in_both` below.
            let sid: [u8; 16] = bytes(16, 3).try_into().unwrap();
            f(&prs, &ci, sid, &ad_a, &ad_b, seed);
            seed += 1;
        }
    }
}

#[test]
fn diff_own_initiator_against_pakery_responder() {
    for_each_case(|prs, ci, sid, ad_a, ad_b, seed| {
        let (ya, init) = start_with(prs, ci, &sid, ad_a, own_scalar(seed)).unwrap();
        let (yb, out) = CpaceResponder::<CpaceRistretto255>::respond(
            &ya,
            prs,
            ci,
            &sid,
            ad_a,
            ad_b,
            CpaceMode::InitiatorResponder,
            &mut StreamRng::new(seed + 1_000_000),
        )
        .unwrap();
        let isk = init.finish(&yb, ad_b).unwrap();
        assert_eq!(&isk.as_bytes()[..], &isk_of(&out.isk)[..]);
    });
}

#[test]
fn diff_pakery_initiator_against_own_responder() {
    for_each_case(|prs, ci, sid, ad_a, ad_b, seed| {
        let (ya, state) = CpaceInitiator::<CpaceRistretto255>::start(
            prs,
            ci,
            &sid,
            ad_a,
            &mut StreamRng::new(seed),
        )
        .unwrap();
        let (yb, isk_own) =
            respond_with(&ya, prs, ci, &sid, ad_a, ad_b, own_scalar(seed + 1_000_000)).unwrap();
        let out = state
            .finish(&yb, ad_b, CpaceMode::InitiatorResponder)
            .unwrap();
        assert_eq!(&isk_own.as_bytes()[..], &isk_of(&out.isk)[..]);
    });
}

#[test]
fn diff_same_scalars_give_the_same_ya_and_yb_and_isk() {
    for_each_case(|prs, ci, sid, ad_a, ad_b, seed| {
        let (own_ya, own_init) = start_with(prs, ci, &sid, ad_a, own_scalar(seed)).unwrap();
        let (their_ya, their_state) = CpaceInitiator::<CpaceRistretto255>::start(
            prs,
            ci,
            &sid,
            ad_a,
            &mut StreamRng::new(seed),
        )
        .unwrap();
        assert_eq!(own_ya.to_vec(), their_ya, "Ya");

        let rb = seed + 1_000_000;
        let (own_yb, own_isk_r) =
            respond_with(&their_ya, prs, ci, &sid, ad_a, ad_b, own_scalar(rb)).unwrap();
        let (their_yb, their_out_r) = CpaceResponder::<CpaceRistretto255>::respond(
            &own_ya,
            prs,
            ci,
            &sid,
            ad_a,
            ad_b,
            CpaceMode::InitiatorResponder,
            &mut StreamRng::new(rb),
        )
        .unwrap();
        assert_eq!(own_yb.to_vec(), their_yb, "Yb");
        assert_eq!(&own_isk_r.as_bytes()[..], &isk_of(&their_out_r.isk)[..]);

        let own_isk_i = own_init.finish(&their_yb, ad_b).unwrap();
        let their_out_i = their_state
            .finish(&own_yb, ad_b, CpaceMode::InitiatorResponder)
            .unwrap();
        assert_eq!(&own_isk_i.as_bytes()[..], &isk_of(&their_out_i.isk)[..]);
        assert_eq!(own_isk_i.as_bytes(), own_isk_r.as_bytes());
    });
}

#[test]
fn diff_sid_is_sixteen_bytes_in_both() {
    // The production sid is the initiator's 16 random bytes; pakery takes any length, so it is checked
    // here that the two agree for the one length this crate uses and differ for another.
    let sid = [7u8; 16];
    let (own_ya, _) = start_with(b"pw", CI_LAN, &sid, b"", own_scalar(5)).unwrap();
    let (their_ya, _) = CpaceInitiator::<CpaceRistretto255>::start(
        b"pw",
        CI_LAN,
        &sid,
        b"",
        &mut StreamRng::new(5),
    )
    .unwrap();
    assert_eq!(own_ya.to_vec(), their_ya);
    let (other, _) = CpaceInitiator::<CpaceRistretto255>::start(
        b"pw",
        CI_LAN,
        &[7u8; 17],
        b"",
        &mut StreamRng::new(5),
    )
    .unwrap();
    assert_ne!(own_ya.to_vec(), other);
}
