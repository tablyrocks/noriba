//! CPace tests: draft-irtf-cfrg-cpace-21 Appendix B.3 (ristretto255, SHA-512) vectors plus edge cases.

use super::*;
use curve25519_dalek::ristretto::CompressedRistretto;

fn hex(s: &str) -> Vec<u8> {
    let s: String = s.split_whitespace().collect();
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn hex32(s: &str) -> [u8; 32] {
    hex(s).try_into().unwrap()
}

// draft-21 B.3.1 inputs.
const PRS: &[u8] = b"Password";
const SID: &str = "7e4b4791d6a8ef019b936c79fb7f2c57";
const CI: &str = "0b415f696e69746961746f720b425f726573706f6e646572";
// B.3.1 hash result and encoded generator g.
const G_HASH: &str = "da6d3ddc8802fca9058755ffd3ebde08a9c2c74945901a258482a288\
    b6663af06bf645c93cd1c51512307199c80e84908916d983b34af772\
    05f90851a657ee27";
const G_ENC: &str = "222b6b195fe84b1652badb6f6a3ae3d24341e7306967f0b8115b40d5698c7e56";
// B.3.2 / B.3.3 scalars and messages.
const YA: &str = "da3d23700a9e5699258aef94dc060dfda5ebb61f02a5ea77fad53f4ff0976d08";
const YA_PT: &str = "d6bac480f2c386c394efc7c47adb9925dcd2630b64f240c50f8d0eec482b9157";
const YB: &str = "d2316b454718c35362d83d69df6320f38578ed5984651435e2949762d900b80d";
const YB_PT: &str = "3ea7e0b19560d7c0b0f5734f63b955286dfa8232b5ebe63324e2d9e7433f7258";
// B.3.4 secret point K and B.3.5 ISK (initiator / responder).
const K_ENC: &str = "80b69a8a76457ab6a4d7f887a4bf6b55a2f80ac19c333f917a05fc9887c8b40f";
const ISK_IR: &str = "b69effbf61b51d56401c0f65601abe428de8206feaaf0e32198896dc\
    ae7b35cd2b38950a39dfd5d4a79164614c2984f7daa460b588c1e80c\
    3fa2068af7900447";

fn sid() -> [u8; 16] {
    hex(SID).try_into().unwrap()
}

fn scalar(s: &str) -> Zeroizing<Scalar> {
    Zeroizing::new(Scalar::from_bytes_mod_order(hex32(s)))
}

#[test]
fn generator_hash_matches_draft_b31() {
    let h = generator_hash(PRS, &hex(CI), &sid());
    assert_eq!(&h[..], &hex(G_HASH)[..]);
}

#[test]
fn generator_matches_draft_b31() {
    let g = generator(PRS, &hex(CI), &sid()).unwrap();
    assert_eq!(g.compress().to_bytes(), hex32(G_ENC));
}

#[test]
fn len_zpad_around_the_block() {
    // lv(DSI) is 18 bytes; the draft's example (prs 8 bytes, lv = 9) pads 100.
    assert_eq!(len_zpad(8), 100);
    assert_eq!(len_zpad(0), 128 - 1 - 1 - 18);
    // lv(prs) = 1 + n up to 127 bytes: 128 - 1 - (1 + n) - 18 hits 0 at n = 108.
    assert_eq!(len_zpad(107), 1);
    assert_eq!(len_zpad(108), 0);
    assert_eq!(len_zpad(109), 0);
    assert_eq!(len_zpad(127), 0);
    assert_eq!(len_zpad(128), 0);
    assert_eq!(len_zpad(200), 0);
}

#[test]
fn prepend_len_is_leb128() {
    let enc = |n: usize| {
        let (buf, len) = prepend_len(n);
        buf[..len].to_vec()
    };
    assert_eq!(enc(0), vec![0x00]);
    assert_eq!(enc(127), vec![0x7f]);
    assert_eq!(enc(128), vec![0x80, 0x01]);
    assert_eq!(enc(16383), vec![0xff, 0x7f]);
    assert_eq!(enc(16384), vec![0x80, 0x80, 0x01]);
}

#[test]
fn message_from_a_matches_draft_b32() {
    let (ya, _) = start_with(PRS, &hex(CI), &sid(), b"ADa", scalar(YA)).unwrap();
    assert_eq!(ya, hex32(YA_PT));
}

#[test]
fn message_from_b_and_isk_match_draft_b33_to_b35() {
    let (yb, isk) = respond_with(
        &hex32(YA_PT),
        PRS,
        &hex(CI),
        &sid(),
        b"ADa",
        b"ADb",
        scalar(YB),
    )
    .unwrap();
    assert_eq!(yb, hex32(YB_PT));
    assert_eq!(&isk.as_bytes()[..], &hex(ISK_IR)[..]);
}

#[test]
fn initiator_finish_matches_draft_isk() {
    let (ya, init) = start_with(PRS, &hex(CI), &sid(), b"ADa", scalar(YA)).unwrap();
    assert_eq!(ya, hex32(YA_PT));
    let isk = init.finish(&hex32(YB_PT), b"ADb").unwrap();
    assert_eq!(&isk.as_bytes()[..], &hex(ISK_IR)[..]);
}

#[test]
fn secret_point_matches_draft_b34() {
    let g = generator(PRS, &hex(CI), &sid()).unwrap();
    let ya = scalar(YA);
    let yb_pt = decode_point(&hex32(YB_PT)).unwrap();
    let k = shared_k(&ya, &yb_pt).unwrap();
    assert_eq!(*k, hex32(K_ENC));
    let yb = scalar(YB);
    let ya_pt = decode_point(&hex32(YA_PT)).unwrap();
    assert_eq!(*shared_k(&yb, &ya_pt).unwrap(), hex32(K_ENC));
    assert_eq!((*g * *ya).compress().to_bytes(), hex32(YA_PT));
}

#[test]
fn scalar_mult_matches_draft_b310() {
    let s = scalar("7cd0e075fa7955ba52c02759a6c90dbbfc10e6d40aea8d283e407d88cf538a05");
    let x = decode_point(&hex32(
        "2c3c6b8c4f3800e7aef6864025b4ed79bd599117e427c41bd47d93d654b4a51c",
    ))
    .unwrap();
    assert_eq!(
        (x * *s).compress().to_bytes(),
        hex32("7c13645fe790a468f62c39beb7388e541d8405d1ade69d1778c5fe3e7f6b600e")
    );
}

#[test]
fn invalid_points_from_draft_b311_are_rejected() {
    // Y_i1: not a canonical ristretto255 encoding.
    let bad = hex32("2b3c6b8c4f3800e7aef6864025b4ed79bd599117e427c41bd47d93d654b4a51c");
    assert_eq!(decode_point(&bad).unwrap_err(), CpaceError::InvalidPoint);
    // Y_i2 == G.I: the identity element.
    assert_eq!(
        decode_point(&[0u8; 32]).unwrap_err(),
        CpaceError::InvalidPoint
    );
    // Through both entry points.
    assert_eq!(
        Initiator::start(PRS, &hex(CI), &sid(), b"ADa")
            .unwrap()
            .1
            .finish(&bad, b"ADb")
            .err(),
        Some(CpaceError::InvalidPoint)
    );
    assert_eq!(
        Responder::respond(&bad, PRS, &hex(CI), &sid(), b"ADa", b"ADb").err(),
        Some(CpaceError::InvalidPoint)
    );
    assert_eq!(
        Responder::respond(&[0u8; 32], PRS, &hex(CI), &sid(), b"ADa", b"ADb").err(),
        Some(CpaceError::InvalidPoint)
    );
}

#[test]
fn non_canonical_encoding_is_rejected_even_if_it_decompresses_elsewhere() {
    // Field element p (2^255 - 19) encoded little-endian is non-canonical.
    let mut p = [0xffu8; 32];
    p[0] = 0xed;
    p[31] = 0x7f;
    assert!(CompressedRistretto(p).decompress().is_none());
    assert_eq!(decode_point(&p).unwrap_err(), CpaceError::InvalidPoint);
}

#[test]
fn wrong_length_points_are_rejected() {
    let ok = hex32(YA_PT);
    assert_eq!(
        decode_point(&ok[..31]).unwrap_err(),
        CpaceError::InvalidPoint
    );
    let mut long = ok.to_vec();
    long.push(0);
    assert_eq!(decode_point(&long).unwrap_err(), CpaceError::InvalidPoint);
    assert_eq!(
        Responder::respond(&ok[..31], PRS, &hex(CI), &sid(), b"ADa", b"ADb").err(),
        Some(CpaceError::InvalidPoint)
    );
    assert_eq!(
        Responder::respond(&long, PRS, &hex(CI), &sid(), b"ADa", b"ADb").err(),
        Some(CpaceError::InvalidPoint)
    );
}

#[test]
fn identity_generator_is_rejected() {
    // An all-zero hash maps to the identity under the ristretto255 map.
    assert_eq!(
        point_from_hash(&[0u8; 64]).err(),
        Some(CpaceError::IdentityGenerator)
    );
}

#[test]
fn identity_shared_point_is_rejected() {
    let pt = decode_point(&hex32(YB_PT)).unwrap();
    assert_eq!(
        shared_k(&Scalar::ZERO, &pt).err(),
        Some(CpaceError::IdentityK)
    );
}

#[test]
fn zero_scalar_is_redrawn() {
    let mut calls = 0;
    let s = sample_scalar_from(|| {
        calls += 1;
        let mut b = Zeroizing::new([0u8; 64]);
        if calls > 1 {
            b[0] = 7;
        }
        b
    });
    assert_eq!(calls, 2);
    assert_eq!(*s, Scalar::from(7u8));
}

#[test]
fn random_run_agrees_on_isk_and_differs_by_input() {
    let ci = CI_LAN;
    let sid = [9u8; 16];
    let (ya, init) = Initiator::start(b"pw-pw-pw", ci, &sid, b"A").unwrap();
    let (yb, isk_r) = Responder::respond(&ya, b"pw-pw-pw", ci, &sid, b"A", b"B").unwrap();
    let isk_i = init.finish(&yb, b"B").unwrap();
    assert_eq!(isk_i.as_bytes(), isk_r.as_bytes());

    // A wrong password gives an unrelated ISK.
    let (ya, init) = Initiator::start(b"pw-pw-pw", ci, &sid, b"A").unwrap();
    let (yb, isk_r) = Responder::respond(&ya, b"other-pw", ci, &sid, b"A", b"B").unwrap();
    let isk_i = init.finish(&yb, b"B").unwrap();
    assert_ne!(isk_i.as_bytes(), isk_r.as_bytes());

    // A different AD gives an unrelated ISK.
    let (ya, init) = Initiator::start(b"pw-pw-pw", ci, &sid, b"A").unwrap();
    let (yb, isk_r) = Responder::respond(&ya, b"pw-pw-pw", ci, &sid, b"A", b"B").unwrap();
    let isk_i = init.finish(&yb, b"B2").unwrap();
    assert_ne!(isk_i.as_bytes(), isk_r.as_bytes());
}

#[test]
fn isk_debug_does_not_print_bytes() {
    let (_, isk) = respond_with(
        &hex32(YA_PT),
        PRS,
        &hex(CI),
        &sid(),
        b"ADa",
        b"ADb",
        scalar(YB),
    )
    .unwrap();
    assert_eq!(format!("{isk:?}"), "Isk(..)");
}
