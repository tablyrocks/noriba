//! Fixed vectors for the key schedule, the transcript tags and the ticket proofs (#357, spec 5.2).
//!
//! Every expected value below was produced by `vectors.py` in this directory (Python 3.14, standard library
//! only: `hmac`, `hashlib`, a hand-written HKDF-SHA512 per RFC 5869 and the transcript layout from the spec),
//! never by running the Rust code under test. Re-run `py -3 vectors.py` to check them.
//!
//! Inputs: ISK = bytes 0x00..0x3f; ci = "noriba-cpace-lan/v1"; sid = 0x10..0x1f; ADa = 0x02 || 0x20..0x2f;
//! ADb = 0x02 || 0x30..0x3f; Ya = 0x40..0x5f; Yb = 0x60..0x7f; initiator 192.168.1.10:50000, responder
//! 192.168.1.20:47321; ticket counter 0x0102030405060708. Transcript 1 is type 0x01 (no ticket), transcript 2
//! is type 0x02 with the offer extension and the ack proof.

use super::*;
use crate::cpace::CI_LAN;
use crate::ticket::{OfferExt, ack_proof, offer_proof};
use std::net::{Ipv4Addr, SocketAddrV4};

const ISK: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f";
const KC_I: &str = "5400b14769f9d499cdbb0fe679b42d4f9adcec75876e1957e5c5041f951b0ffdfec9538a18a59674db91dcd16e134adabc43fdadacdf12a0d709c7f0534fc787";
const KC_R: &str = "07aa4e5456b0e8159b158ea02bdb3ae87c82058975515e110d0875d1a415ef7da2775d1951d41447649fd6247b1162f4ed409f38455499aed9f258d804caef11";
const I2R: &str = "85492fb7df16d2d3d680844768d9320139864568c5ba3660f2f0fda266345352";
const R2I: &str = "a3348d5578b4f3ecb8eecf64da387d064df8d5c165ac227ce88ba6a9229c8b90";
const TICKET_ID: &str = "c6322312d823e0d997f1fa86f6366b84";
const TICKET_SECRET: &str = "d38abd610ef515c5e6297c0dabd91e9e12fe8ce86995e5c243f24c0701a72760";
const OFFER_PROOF: &str = "1a0350dc869597e5ee2de09d5b69ba36b1f65202ccc566bfdf6090e73231c44d";
const OFFER_EXT: &str = "c6322312d823e0d997f1fa86f6366b8401020304050607081a0350dc869597e5ee2de09d5b69ba36b1f65202ccc566bfdf6090e73231c44d";
const ACK_PROOF: &str = "144c1de9202e9e137498f7688f3090ad4a5a1c7f059f822555cf93c9c5f7d5ff";
const TRANSCRIPT_1: &str = "000106c0a8010ac35006c0a80114b8d920404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f1102202122232425262728292a2b2c2d2e2f20606162636465666768696a6b6c6d6e6f707172737475767778797a7b7c7d7e7f1102303132333435363738393a3b3c3d3e3f0000";
const TB_1: &str = "04f27551a034ea69de988446681c66359731b9d3f133fc2c9cb51317e9703c99";
const TA_1: &str = "0b70a8675f9bd10d57c7eeae6acaa3d8f7bb43996e0c38e1617a16556226c3a1";
const TRANSCRIPT_2: &str = "010206c0a8010ac35006c0a80114b8d920404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f1102202122232425262728292a2b2c2d2e2f20606162636465666768696a6b6c6d6e6f707172737475767778797a7b7c7d7e7f1102303132333435363738393a3b3c3d3e3f38c6322312d823e0d997f1fa86f6366b8401020304050607081a0350dc869597e5ee2de09d5b69ba36b1f65202ccc566bfdf6090e73231c44d20144c1de9202e9e137498f7688f3090ad4a5a1c7f059f822555cf93c9c5f7d5ff";
const TB_2: &str = "353702db47e537e754c214971613a472f50f582aedd5daffb256ba0fceeb6603";
const TA_2: &str = "10522384979bc60bef58e464ed747f1f8726858af9001be3842dd15c06cf4aa6";

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn range(from: u8, n: u8) -> Vec<u8> {
    (from..from + n).collect()
}

fn isk() -> Isk {
    let bytes: [u8; 64] = unhex(ISK).try_into().unwrap();
    Isk::from_bytes(bytes)
}

fn ends() -> Endpoints {
    Endpoints::explicit(
        SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 10), 50000),
        SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 20), 47321),
    )
}

fn sid() -> [u8; 16] {
    range(0x10, 16).try_into().unwrap()
}

fn ad_a() -> Vec<u8> {
    [&[2u8][..], &range(0x20, 16)].concat()
}

fn ad_b() -> Vec<u8> {
    [&[2u8][..], &range(0x30, 16)].concat()
}

#[test]
fn key_schedule_matches_the_independent_vectors() {
    let k = derive_keys(&isk());
    assert_eq!(hex(&*k.kc_i), KC_I);
    assert_eq!(hex(&*k.kc_r), KC_R);
    assert_eq!(hex(&*k.i2r), I2R);
    assert_eq!(hex(&*k.r2i), R2I);
    assert_eq!(hex(&k.ticket_id), TICKET_ID);
    assert_eq!(hex(&*k.ticket_secret), TICKET_SECRET);
}

#[test]
fn tags_for_a_transcript_without_a_ticket() {
    let k = derive_keys(&isk());
    let (ya, yb, a, b) = (range(0x40, 32), range(0x60, 32), ad_a(), ad_b());
    let t = Transcript {
        offer: 0,
        msg2_type: 1,
        ends: ends(),
        ya: &ya,
        ad_a: &a,
        yb: &yb,
        ad_b: &b,
        offer_ext: &[],
        ack_proof: &[],
    };
    assert_eq!(hex(&tag_r(&k.kc_r, &t)), TB_1);
    assert_eq!(hex(&tag_i(&k.kc_i, &t)), TA_1);
    assert_ne!(TB_1, TA_1);
}

#[test]
fn tags_for_a_transcript_with_a_ticket() {
    let k = derive_keys(&isk());
    let (ya, yb, a, b) = (range(0x40, 32), range(0x60, 32), ad_a(), ad_b());
    let (oext, ack) = (unhex(OFFER_EXT), unhex(ACK_PROOF));
    let t = Transcript {
        offer: 1,
        msg2_type: 2,
        ends: ends(),
        ya: &ya,
        ad_a: &a,
        yb: &yb,
        ad_b: &b,
        offer_ext: &oext,
        ack_proof: &ack,
    };
    assert_eq!(hex(&tag_r(&k.kc_r, &t)), TB_2);
    assert_eq!(hex(&tag_i(&k.kc_i, &t)), TA_2);
}

/// Tags recomputed straight from the Python-built transcript bytes, so the Rust layout is checked too.
#[test]
fn tags_cover_exactly_the_independently_built_transcript() {
    use hmac::Mac;
    let k = derive_keys(&isk());
    let (ya, yb, a, b) = (range(0x40, 32), range(0x60, 32), ad_a(), ad_b());
    let (oext, ack) = (unhex(OFFER_EXT), unhex(ACK_PROOF));
    let t1 = Transcript {
        offer: 0,
        msg2_type: 1,
        ends: ends(),
        ya: &ya,
        ad_a: &a,
        yb: &yb,
        ad_b: &b,
        offer_ext: &[],
        ack_proof: &[],
    };
    let t2 = Transcript {
        offer: 1,
        msg2_type: 2,
        ends: ends(),
        ya: &ya,
        ad_a: &a,
        yb: &yb,
        ad_b: &b,
        offer_ext: &oext,
        ack_proof: &ack,
    };
    for (t, raw) in [(&t1, TRANSCRIPT_1), (&t2, TRANSCRIPT_2)] {
        let mut m = HmacSha512::new_from_slice(&*k.kc_r).unwrap();
        m.update(b"R");
        m.update(&unhex(raw));
        assert_eq!(&m.finalize().into_bytes()[..32], &tag_r(&k.kc_r, t)[..]);
    }
}

#[test]
fn every_transcript_field_changes_the_tag() {
    let k = derive_keys(&isk());
    let (ya, yb, a, b) = (range(0x40, 32), range(0x60, 32), ad_a(), ad_b());
    let (oext, ack) = (unhex(OFFER_EXT), unhex(ACK_PROOF));
    let base = Transcript {
        offer: 1,
        msg2_type: 2,
        ends: ends(),
        ya: &ya,
        ad_a: &a,
        yb: &yb,
        ad_b: &b,
        offer_ext: &oext,
        ack_proof: &ack,
    };
    let want = tag_r(&k.kc_r, &base);
    let other_ends = Endpoints::explicit(
        SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 11), 50000),
        SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 20), 47321),
    );
    let flipped = {
        let mut y = ya.clone();
        y[0] ^= 1;
        y
    };
    let flip = |v: &[u8]| {
        let mut x = v.to_vec();
        let last = x.len() - 1;
        x[last] ^= 1;
        x
    };
    let (flipped_ad_a, flipped_yb, flipped_ad_b) = (flip(&a), flip(&yb), flip(&b));
    // One byte moved from the end of Ya to the start of ADa: the concatenation is unchanged, the tag must not be.
    let (shifted_ya, shifted_ad_a) = (ya[..31].to_vec(), [&ya[31..], &a[..]].concat());
    let cases = [
        Transcript {
            ad_a: &flipped_ad_a,
            ..base
        },
        Transcript {
            yb: &flipped_yb,
            ..base
        },
        Transcript {
            ad_b: &flipped_ad_b,
            ..base
        },
        Transcript {
            ya: &shifted_ya,
            ad_a: &shifted_ad_a,
            ..base
        },
        Transcript { offer: 0, ..base },
        Transcript {
            msg2_type: 1,
            ..base
        },
        Transcript {
            ends: other_ends,
            ..base
        },
        Transcript {
            ya: &flipped,
            ..base
        },
        Transcript {
            offer_ext: &oext[1..],
            ..base
        },
        Transcript {
            ack_proof: &ack[1..],
            ..base
        },
    ];
    for c in &cases {
        assert_ne!(tag_r(&k.kc_r, c), want);
    }
    assert_ne!(
        tag_r(&k.kc_i, &base),
        want,
        "tag_r under the other confirmation key"
    );
}

#[test]
fn offer_and_ack_proofs_match_the_independent_vectors() {
    let k = derive_keys(&isk());
    let (ya, yb, a, b) = (range(0x40, 32), range(0x60, 32), ad_a(), ad_b());
    let counter = 0x0102030405060708u64;
    let op = offer_proof(&k.ticket_secret, CI_LAN, counter, &sid(), &a, &ya);
    assert_eq!(hex(&op), OFFER_PROOF);
    let ext = OfferExt {
        ticket_id: k.ticket_id,
        counter,
        proof: op,
    };
    assert_eq!(hex(&ext.encode()), OFFER_EXT);
    let ack = ack_proof(
        &k.ticket_secret,
        CI_LAN,
        &ext.encode(),
        &sid(),
        &a,
        &ya,
        &b,
        &yb,
    );
    assert_eq!(hex(&ack), ACK_PROOF);
}

#[test]
fn verify_tag_needs_exactly_32_matching_bytes() {
    let want = [7u8; 32];
    assert!(verify_tag(&want, &want));
    assert!(!verify_tag(&want, &want[..31]));
    let mut long = want.to_vec();
    long.push(7);
    assert!(!verify_tag(&want, &long));
    assert!(!verify_tag(&want, &[]));
    let mut bad = want;
    bad[31] ^= 1;
    assert!(!verify_tag(&want, &bad));
}

#[test]
fn endpoints_encode_is_addr_then_big_endian_port() {
    let (i, r) = ends().encode();
    assert_eq!(i, [192, 168, 1, 10, 0xc3, 0x50]);
    assert_eq!(r, [192, 168, 1, 20, 0xb8, 0xd9]);
}

#[test]
fn endpoints_of_a_real_connection_are_what_each_side_sees() {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let c = std::net::TcpStream::connect(l.local_addr().unwrap()).unwrap();
    let (s, peer) = l.accept().unwrap();
    let a = Endpoints::of_initiator(&c).unwrap();
    let b = Endpoints::of_responder(&s, peer).unwrap();
    assert_eq!(a, b);
    assert_eq!(
        a.encode().1[4..],
        l.local_addr().unwrap().port().to_be_bytes()
    );
}

#[test]
fn v4_mapped_v6_maps_to_v4_and_anything_else_is_protocol() {
    use std::net::{IpAddr, Ipv6Addr, SocketAddr};
    let mapped = SocketAddr::new(IpAddr::V6(Ipv4Addr::new(10, 0, 0, 5).to_ipv6_mapped()), 9);
    assert_eq!(
        socket_v4(mapped),
        Ok(SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 5), 9))
    );
    let v6 = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 9);
    assert_eq!(socket_v4(v6), Err(HandshakeError::Protocol));
}

#[test]
fn handshake_error_display_carries_no_bytes() {
    let all = [
        HandshakeError::BadTag,
        HandshakeError::Abandoned,
        HandshakeError::SelfPeer,
        HandshakeError::WrongPeer,
        HandshakeError::Rejected,
        HandshakeError::Refused,
        HandshakeError::NoBudget,
        HandshakeError::Protocol,
        HandshakeError::Io(std::io::ErrorKind::UnexpectedEof),
    ];
    for e in all {
        let s = e.to_string();
        assert!(
            !s.contains("0x") && !s.contains('[') && !s.contains('\\'),
            "{s}"
        );
        let longest_hex_run = s
            .split(|c: char| !c.is_ascii_hexdigit())
            .map(str::len)
            .max()
            .unwrap_or(0);
        assert!(longest_hex_run < 8, "{s}");
    }
}
