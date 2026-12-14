use super::*;

const _: () = assert!(ANSWER_LEN < QUERY_LEN);

#[test]
fn probe_is_96_bytes_kind_3_with_a_zero_tag() {
    let b = Probe { nonce: [7; 8] }.encode();
    assert_eq!(b.len(), 96);
    assert_eq!(&b[..4], b"NRBL");
    assert_eq!((b[4], b[5]), (1, 0x03));
    assert_eq!(&b[6..14], &[7u8; 8]);
    assert!(b[14..].iter().all(|x| *x == 0));
    assert_eq!(Probe::decode(&b), Some(Probe { nonce: [7; 8] }));
}

#[test]
fn probe_answer_is_48_bytes_kind_4_with_zero_tag_and_port_and_smaller_than_the_probe() {
    let b = ProbeAnswer { nonce: [7; 8] }.encode();
    assert_eq!(b.len(), 48);
    assert!(b.len() < Probe { nonce: [7; 8] }.encode().len());
    assert_eq!((b[4], b[5]), (1, 0x04));
    assert_eq!(&b[6..14], &[7u8; 8]);
    assert!(b[14..].iter().all(|x| *x == 0));
    assert_eq!(ProbeAnswer::decode(&b), Some(ProbeAnswer { nonce: [7; 8] }));
}

#[test]
fn probe_and_query_and_the_two_answers_never_accept_each_other() {
    let probe = Probe { nonce: [7; 8] }.encode();
    let query = query().encode();
    assert!(Query::decode(&probe).is_none());
    assert!(Probe::decode(&query).is_none());
    let pa = ProbeAnswer { nonce: [7; 8] }.encode();
    let a = answer().encode();
    assert!(Answer::decode(&pa).is_none());
    assert!(ProbeAnswer::decode(&a).is_none());
}

#[test]
fn probe_refuses_a_tag_and_probe_answer_refuses_a_tag_or_port() {
    let mut p = Probe { nonce: [7; 8] }.encode();
    p[20] = 1;
    assert!(Probe::decode(&p).is_none());
    let mut pa = ProbeAnswer { nonce: [7; 8] }.encode();
    pa[20] = 1;
    assert!(ProbeAnswer::decode(&pa).is_none());
    let mut pa = ProbeAnswer { nonce: [7; 8] }.encode();
    pa[47] = 1;
    assert!(ProbeAnswer::decode(&pa).is_none());
}

#[test]
fn probe_codecs_accept_only_the_exact_length() {
    let p = Probe { nonce: [7; 8] }.encode();
    let pa = ProbeAnswer { nonce: [7; 8] }.encode();
    for n in 0..=130 {
        let mut b = p.to_vec();
        b.resize(n, 0);
        assert_eq!(Probe::decode(&b).is_some(), n == QUERY_LEN, "probe {n}");
        let mut b = pa.to_vec();
        b.resize(n, 0);
        assert_eq!(ProbeAnswer::decode(&b).is_some(), n == ANSWER_LEN, "pa {n}");
    }
}

#[test]
fn kind_of_reads_the_four_kinds_and_nothing_else() {
    assert_eq!(kind_of(&query().encode()), Some(Kind::Query));
    assert_eq!(kind_of(&answer().encode()), Some(Kind::Answer));
    assert_eq!(
        kind_of(&Probe { nonce: [0; 8] }.encode()),
        Some(Kind::Probe)
    );
    assert_eq!(
        kind_of(&ProbeAnswer { nonce: [0; 8] }.encode()),
        Some(Kind::ProbeAnswer)
    );
    assert_eq!(kind_of(&[]), None);
    assert_eq!(kind_of(b"NRBL"), None);
    // A right kind at the wrong length, and a wrong magic / version.
    assert_eq!(kind_of(&query().encode()[..95]), None);
    let mut b = query().encode();
    b[5] = 0x02;
    assert_eq!(kind_of(&b), None);
    let mut b = query().encode();
    b[4] = 2;
    assert_eq!(kind_of(&b), None);
    let mut b = query().encode();
    b[0] = b'X';
    assert_eq!(kind_of(&b), None);
}

fn query() -> Query {
    Query {
        nonce: [1, 2, 3, 4, 5, 6, 7, 8],
        tag: [0xab; 32],
    }
}

fn answer() -> Answer {
    Answer {
        nonce: [1, 2, 3, 4, 5, 6, 7, 8],
        tag: [0xab; 32],
        port: 0x1234,
    }
}

#[test]
fn query_round_trips() {
    let q = query();
    assert_eq!(Query::decode(&q.encode()), Some(q));
}

#[test]
fn answer_round_trips() {
    let a = answer();
    assert_eq!(Answer::decode(&a.encode()), Some(a));
}

#[test]
fn query_layout_is_pinned() {
    let mut expected = Vec::new();
    expected.extend_from_slice(b"NRBL");
    expected.extend_from_slice(&[1, 0x01]);
    expected.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
    expected.extend_from_slice(&[0xab; 32]);
    expected.extend_from_slice(&[0u8; 50]);
    assert_eq!(expected.len(), 96);
    assert_eq!(query().encode().to_vec(), expected);
}

#[test]
fn answer_layout_is_pinned() {
    let mut expected = Vec::new();
    expected.extend_from_slice(b"NRBL");
    expected.extend_from_slice(&[1, 0x02]);
    expected.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
    expected.extend_from_slice(&[0xab; 32]);
    expected.extend_from_slice(&[0x12, 0x34]);
    assert_eq!(expected.len(), 48);
    assert_eq!(answer().encode().to_vec(), expected);
}

#[test]
fn query_accepts_non_zero_padding() {
    let mut b = query().encode();
    for x in &mut b[46..] {
        *x = 0xff;
    }
    assert_eq!(Query::decode(&b), Some(query()));
}

#[test]
fn query_rejects_wrong_magic_version_and_kind() {
    let good = query().encode();
    let mut b = good;
    b[0] = b'X';
    assert_eq!(Query::decode(&b), None);
    let mut b = good;
    b[4] = 2;
    assert_eq!(Query::decode(&b), None);
    let mut b = good;
    b[5] = 0x02;
    assert_eq!(Query::decode(&b), None);
    let mut b = good;
    b[5] = 0x7f;
    assert_eq!(Query::decode(&b), None);
}

#[test]
fn answer_rejects_wrong_magic_version_kind_and_port_zero() {
    let good = answer().encode();
    let mut b = good;
    b[3] = b'X';
    assert_eq!(Answer::decode(&b), None);
    let mut b = good;
    b[4] = 2;
    assert_eq!(Answer::decode(&b), None);
    let mut b = good;
    b[5] = 0x01;
    assert_eq!(Answer::decode(&b), None);
    let zero = Answer {
        port: 0,
        ..answer()
    }
    .encode();
    assert_eq!(Answer::decode(&zero), None);
}

#[test]
fn every_other_length_is_rejected() {
    let q = query().encode();
    let a = answer().encode();
    for len in 0..=200usize {
        let mut buf = q.to_vec();
        buf.resize(len, 0);
        if len != QUERY_LEN {
            assert_eq!(Query::decode(&buf), None, "query len {len}");
        }
        let mut buf = a.to_vec();
        buf.resize(len, 0x11);
        if len != ANSWER_LEN {
            assert_eq!(Answer::decode(&buf), None, "answer len {len}");
        }
    }
    // A query is not an answer and vice versa, even at the other's length.
    assert_eq!(Answer::decode(&q), None);
    assert_eq!(Query::decode(&a), None);
}

#[test]
fn tag_bytes_round_trips_project_tag() {
    let hex = crate::crypto::project_tag("x");
    let tag = tag_bytes(&hex).expect("valid tag");
    assert_eq!(crate::crypto::hex::encode(tag), hex);
    assert_eq!(tag_bytes(&hex.to_uppercase()), Some(tag));
}

#[test]
fn tag_bytes_rejects_bad_input() {
    let hex = crate::crypto::project_tag("x");
    assert_eq!(tag_bytes(""), None);
    assert_eq!(tag_bytes(&hex[..62]), None);
    assert_eq!(tag_bytes(&format!("{hex}00")), None);
    assert_eq!(tag_bytes(&format!("g{}", &hex[1..])), None);
    assert_eq!(tag_bytes(&format!("+{}", &hex[1..])), None);
    // Multi-byte characters must not panic on a byte-index slice.
    assert_eq!(tag_bytes(&"é".repeat(32)), None);
}

mod peer {
    use super::*;
    use crate::named::NamedScope;
    use std::net::{Ipv4Addr, SocketAddrV4};
    use std::time::{Duration, Instant};

    const A: Ipv4Addr = Ipv4Addr::new(100, 120, 19, 84);
    const B: Ipv4Addr = Ipv4Addr::new(100, 99, 0, 1);
    const TAG1: Tag = [1; 32];
    const TAG2: Tag = [2; 32];
    const PORT: u16 = 5555;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }
    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    // ---- Responder ----

    fn known(t: &Tag) -> Option<u16> {
        (*t == TAG1).then_some(0x1234)
    }
    fn q(tag: Tag) -> [u8; QUERY_LEN] {
        Query { nonce: [9; 8], tag }.encode()
    }

    #[test]
    fn responder_is_silent_for_a_source_outside_the_scope() {
        let mut r = Responder::new();
        let scope = NamedScope::new([A]);
        assert!(
            r.decide(B, &q(TAG1), &scope, &known, Instant::now())
                .is_none()
        );
    }

    #[test]
    fn responder_is_silent_for_an_unknown_tag() {
        let mut r = Responder::new();
        let scope = NamedScope::new([A]);
        assert!(
            r.decide(A, &q(TAG2), &scope, &known, Instant::now())
                .is_none()
        );
    }

    #[test]
    fn responder_answers_a_known_tag_with_the_same_nonce_and_tag() {
        let mut r = Responder::new();
        let scope = NamedScope::new([A]);
        let out = r
            .decide(A, &q(TAG1), &scope, &known, Instant::now())
            .expect("answer");
        assert!(out.len() < QUERY_LEN);
        let a = Answer::decode(&out).expect("decodes");
        assert_eq!(a.nonce, [9; 8]);
        assert_eq!(a.tag, TAG1);
        assert_eq!(a.port, 0x1234);
    }

    #[test]
    fn responder_drops_the_33rd_query_in_one_instant_and_refills_8_per_second() {
        let mut r = Responder::new();
        let scope = NamedScope::new([A]);
        let t0 = Instant::now();
        for _ in 0..32 {
            assert!(r.decide(A, &q(TAG1), &scope, &known, t0).is_some());
        }
        assert!(r.decide(A, &q(TAG1), &scope, &known, t0).is_none());
        let t1 = t0 + secs(1);
        for _ in 0..8 {
            assert!(r.decide(A, &q(TAG1), &scope, &known, t1).is_some());
        }
        assert!(r.decide(A, &q(TAG1), &scope, &known, t1).is_none());
    }

    #[test]
    fn responder_bucket_never_holds_more_than_32_after_a_long_idle() {
        let mut r = Responder::new();
        let scope = NamedScope::new([A, B]);
        let t0 = Instant::now();
        for _ in 0..32 {
            assert!(r.decide(A, &q(TAG1), &scope, &known, t0).is_some());
        }
        let t1 = t0 + secs(60);
        for _ in 0..32 {
            assert!(r.decide(A, &q(TAG1), &scope, &known, t1).is_some());
        }
        assert!(r.decide(A, &q(TAG1), &scope, &known, t1).is_none());
        // First contact after a long idle: a fresh IP still gets only the 32 burst.
        let t2 = t1 + secs(600);
        for _ in 0..32 {
            assert!(r.decide(B, &q(TAG1), &scope, &known, t2).is_some());
        }
        assert!(r.decide(B, &q(TAG1), &scope, &known, t2).is_none());
    }

    #[test]
    fn responder_refill_keeps_the_sub_millisecond_remainder() {
        let mut r = Responder::new();
        let scope = NamedScope::new([A]);
        let t0 = Instant::now();
        for _ in 0..32 {
            r.decide(A, &q(TAG1), &scope, &known, t0);
        }
        // 0.9 ms spacing for 1.8 s: the bucket must still refill about 8 per second (about 14 tokens).
        let mut answered = 0;
        for i in 1..=2000u64 {
            let now = t0 + Duration::from_micros(i * 900);
            if r.decide(A, &q(TAG1), &scope, &known, now).is_some() {
                answered += 1;
            }
        }
        assert!((13..=15).contains(&answered), "answered {answered}");
    }

    #[test]
    fn responder_buckets_are_per_ip() {
        let mut r = Responder::new();
        let scope = NamedScope::new([A, B]);
        let t0 = Instant::now();
        for _ in 0..40 {
            let _ = r.decide(A, &q(TAG1), &scope, &known, t0);
        }
        assert!(r.decide(B, &q(TAG1), &scope, &known, t0).is_some());
    }

    #[test]
    fn responder_retain_shrinks_the_table() {
        let mut r = Responder::new();
        let both = NamedScope::new([A, B]);
        let t0 = Instant::now();
        r.decide(A, &q(TAG1), &both, &known, t0);
        r.decide(B, &q(TAG1), &both, &known, t0);
        assert_eq!(r.bucket_count(), 2);
        r.retain(&NamedScope::new([A]));
        assert_eq!(r.bucket_count(), 1);
    }

    #[test]
    fn responder_malformed_datagram_is_silent_but_spends_a_token() {
        let mut r = Responder::new();
        let scope = NamedScope::new([A]);
        let t0 = Instant::now();
        assert!(r.decide(A, b"junk", &scope, &known, t0).is_none());
        assert!(r.decide(A, &[0u8; QUERY_LEN], &scope, &known, t0).is_none());
        // 30 malformed ones exhaust what is left of the 32-token burst.
        for _ in 0..30 {
            assert!(r.decide(A, b"junk", &scope, &known, t0).is_none());
        }
        assert!(r.decide(A, &q(TAG1), &scope, &known, t0).is_none());
    }

    #[test]
    fn responder_out_of_scope_flood_never_grows_the_table() {
        let mut r = Responder::new();
        let scope = NamedScope::new([A]);
        let t0 = Instant::now();
        for i in 0..1000u32 {
            let src = Ipv4Addr::from(0x0a00_0000 + i);
            assert!(r.decide(src, &q(TAG1), &scope, &known, t0).is_none());
        }
        assert_eq!(r.bucket_count(), 0);
    }

    // ---- Asker ----

    fn counter() -> impl FnMut() -> [u8; 8] {
        let mut n = 0u64;
        move || {
            n += 1;
            n.to_be_bytes()
        }
    }
    fn offline(_: Ipv4Addr, _: &Tag) -> bool {
        false
    }
    fn online(_: Ipv4Addr, _: &Tag) -> bool {
        true
    }
    fn ips(v: &[(Ipv4Addr, [u8; QUERY_LEN])]) -> Vec<Ipv4Addr> {
        v.iter().map(|(ip, _)| *ip).collect()
    }
    fn sa(ip: Ipv4Addr, port: u16) -> SocketAddrV4 {
        SocketAddrV4::new(ip, port)
    }
    fn ans(nonce: [u8; 8], tag: Tag) -> [u8; ANSWER_LEN] {
        Answer {
            nonce,
            tag,
            port: PORT,
        }
        .encode()
    }
    /// The nonce of the query just handed out.
    fn nonce_of(d: &[u8; QUERY_LEN]) -> [u8; 8] {
        Query::decode(d).unwrap().nonce
    }

    #[test]
    fn asker_first_due_asks_all_but_spaces_one_ip_by_50ms() {
        let mut a = Asker::new();
        let mut n = counter();
        let targets = [(A, TAG1), (A, TAG2), (B, TAG1)];
        let t0 = Instant::now();
        let out = a.due_with(t0, &targets, &offline, &mut n);
        assert_eq!(ips(&out), vec![A, B]);
        // Not 50 ms yet: the second tag of A still waits.
        assert!(
            a.due_with(t0 + ms(49), &targets, &offline, &mut n)
                .is_empty()
        );
        let out = a.due_with(t0 + ms(50), &targets, &offline, &mut n);
        assert_eq!(ips(&out), vec![A]);
        assert_eq!(Query::decode(&out[0].1).unwrap().tag, TAG2);
    }

    #[test]
    fn asker_backoff_is_2_4_8_16_32_60_60() {
        let mut a = Asker::new();
        let mut n = counter();
        let targets = [(A, TAG1)];
        let mut t = Instant::now();
        assert_eq!(a.due_with(t, &targets, &offline, &mut n).len(), 1);
        for gap in [2u64, 4, 8, 16, 32, 60, 60] {
            assert!(
                a.due_with(t + secs(gap) - ms(1), &targets, &offline, &mut n)
                    .is_empty()
            );
            t += secs(gap);
            assert_eq!(
                a.due_with(t, &targets, &offline, &mut n).len(),
                1,
                "gap {gap}"
            );
        }
    }

    #[test]
    fn asker_connected_targets_are_asked_every_300s() {
        let mut a = Asker::new();
        let mut n = counter();
        let targets = [(A, TAG1)];
        let t0 = Instant::now();
        assert_eq!(a.due_with(t0, &targets, &online, &mut n).len(), 1);
        assert!(
            a.due_with(t0 + secs(299), &targets, &online, &mut n)
                .is_empty()
        );
        assert_eq!(
            a.due_with(t0 + secs(300), &targets, &online, &mut n).len(),
            1
        );
    }

    #[test]
    fn asker_a_formerly_connected_target_backs_off_from_2s() {
        let mut a = Asker::new();
        let mut n = counter();
        let targets = [(A, TAG1)];
        let t0 = Instant::now();
        a.due_with(t0, &targets, &online, &mut n);
        let t1 = t0 + secs(300);
        assert_eq!(a.due_with(t1, &targets, &offline, &mut n).len(), 1);
        assert!(
            a.due_with(t1 + secs(2) - ms(1), &targets, &offline, &mut n)
                .is_empty()
        );
        let t2 = t1 + secs(2);
        assert_eq!(a.due_with(t2, &targets, &offline, &mut n).len(), 1);
        // The next gap is 4 s, not 60 s.
        assert_eq!(
            a.due_with(t2 + secs(4), &targets, &offline, &mut n).len(),
            1
        );
    }

    #[test]
    fn asker_a_target_dropped_by_retain_is_asked_at_once_when_re_added() {
        let mut a = Asker::new();
        let mut n = counter();
        let targets = [(A, TAG1)];
        let t0 = Instant::now();
        a.due_with(t0, &targets, &offline, &mut n);
        a.retain(&[]);
        let t1 = t0 + ms(100);
        assert_eq!(a.due_with(t1, &targets, &offline, &mut n).len(), 1);
    }

    #[test]
    fn asker_poke_resets_one_ip_or_all() {
        let mut a = Asker::new();
        let mut n = counter();
        let targets = [(A, TAG1), (B, TAG1)];
        let t0 = Instant::now();
        a.due_with(t0, &targets, &offline, &mut n);
        let t1 = t0 + secs(1);
        assert!(a.due_with(t1, &targets, &offline, &mut n).is_empty());
        a.poke(Some(A));
        assert_eq!(ips(&a.due_with(t1, &targets, &offline, &mut n)), vec![A]);
        a.poke(None);
        let t2 = t1 + ms(60);
        assert_eq!(ips(&a.due_with(t2, &targets, &offline, &mut n)), vec![A, B]);
        // The poke reset the backoff to 2 s.
        assert!(
            a.due_with(t2 + secs(2) - ms(1), &targets, &offline, &mut n)
                .is_empty()
        );
        assert_eq!(
            a.due_with(t2 + secs(2), &targets, &offline, &mut n).len(),
            2
        );
    }

    #[test]
    fn asker_retain_drops_pending_so_a_late_answer_is_refused() {
        let mut a = Asker::new();
        let mut n = counter();
        let t0 = Instant::now();
        let out = a.due_with(t0, &[(A, TAG1), (B, TAG1)], &offline, &mut n);
        let nonce = nonce_of(&out[0].1);
        a.retain(&[(B, TAG1)]);
        assert!(a.accept(sa(A, 7), 7, &ans(nonce, TAG1)).is_none());
    }

    #[test]
    fn asker_accepts_a_matching_answer_once() {
        let mut a = Asker::new();
        let mut n = counter();
        let out = a.due_with(Instant::now(), &[(A, TAG1)], &offline, &mut n);
        let d = ans(nonce_of(&out[0].1), TAG1);
        assert_eq!(
            a.accept(sa(A, 7), 7, &d),
            Some(AskerEvent::Answered {
                ip: A,
                tag: TAG1,
                port: PORT
            })
        );
        assert!(a.accept(sa(A, 7), 7, &d).is_none());
    }

    #[test]
    fn asker_refuses_wrong_source_nonce_tag_and_junk() {
        let mut a = Asker::new();
        let mut n = counter();
        let out = a.due_with(Instant::now(), &[(A, TAG1)], &offline, &mut n);
        let nonce = nonce_of(&out[0].1);
        assert!(a.accept(sa(B, 7), 7, &ans(nonce, TAG1)).is_none());
        assert!(a.accept(sa(A, 8), 7, &ans(nonce, TAG1)).is_none());
        assert!(a.accept(sa(A, 7), 7, &ans([0xee; 8], TAG1)).is_none());
        // The right IP but a tag that was never asked.
        assert!(a.accept(sa(A, 7), 7, &ans(nonce, TAG2)).is_none());
        assert!(a.accept(sa(A, 7), 7, b"junk").is_none());
        // None of the refusals consumed the pending entry.
        assert!(a.accept(sa(A, 7), 7, &ans(nonce, TAG1)).is_some());
    }

    #[test]
    fn asker_a_replaced_query_refuses_the_old_nonce() {
        let mut a = Asker::new();
        let mut n = counter();
        let targets = [(A, TAG1)];
        let t0 = Instant::now();
        let first = a.due_with(t0, &targets, &offline, &mut n);
        let old = nonce_of(&first[0].1);
        let second = a.due_with(t0 + secs(2), &targets, &offline, &mut n);
        let new = nonce_of(&second[0].1);
        assert_ne!(old, new);
        assert!(a.accept(sa(A, 7), 7, &ans(old, TAG1)).is_none());
        assert!(a.accept(sa(A, 7), 7, &ans(new, TAG1)).is_some());
    }

    #[test]
    fn asker_due_uses_os_random_nonces() {
        let mut a = Asker::new();
        let out = a.due(Instant::now(), &[(A, TAG1), (B, TAG1)], &offline);
        assert_eq!(out.len(), 2);
        assert_ne!(nonce_of(&out[0].1), nonce_of(&out[1].1));
    }

    // ---- Probe (spec v7) ----

    fn probe_of(nonce: [u8; 8]) -> [u8; QUERY_LEN] {
        Probe { nonce }.encode()
    }
    fn no_port(_: &Tag) -> Option<u16> {
        panic!("a probe must not look up a port");
    }
    fn reachable(_: Ipv4Addr) -> bool {
        true
    }
    fn unreachable(_: Ipv4Addr) -> bool {
        false
    }
    fn probe_nonce_of(d: &[u8; QUERY_LEN]) -> [u8; 8] {
        Probe::decode(d).unwrap().nonce
    }
    fn pans(nonce: [u8; 8]) -> [u8; ANSWER_LEN] {
        ProbeAnswer { nonce }.encode()
    }

    #[test]
    fn responder_answers_a_probe_from_the_scope_without_a_tag_or_port() {
        let mut r = Responder::new();
        let scope = NamedScope::new([A]);
        let out = r
            .decide(A, &probe_of([9; 8]), &scope, &no_port, Instant::now())
            .expect("probe answer");
        assert!(out.len() < QUERY_LEN);
        assert_eq!(
            ProbeAnswer::decode(&out),
            Some(ProbeAnswer { nonce: [9; 8] })
        );
    }

    #[test]
    fn responder_is_silent_for_a_probe_outside_the_scope_and_never_tracks_it() {
        let mut r = Responder::new();
        let scope = NamedScope::new([A]);
        assert!(
            r.decide(B, &probe_of([9; 8]), &scope, &no_port, Instant::now())
                .is_none()
        );
        assert_eq!(r.bucket_count(), 0);
    }

    #[test]
    fn responder_probes_and_queries_share_one_bucket() {
        let mut r = Responder::new();
        let scope = NamedScope::new([A]);
        let t0 = Instant::now();
        for i in 0..32 {
            let d = if i % 2 == 0 {
                probe_of([1; 8]).to_vec()
            } else {
                q(TAG1).to_vec()
            };
            assert!(r.decide(A, &d, &scope, &known, t0).is_some(), "{i}");
        }
        assert!(r.decide(A, &probe_of([1; 8]), &scope, &known, t0).is_none());
        assert!(r.decide(A, &q(TAG1), &scope, &known, t0).is_none());
        // A refill of 8 per second gives a probe a token back.
        assert!(
            r.decide(A, &probe_of([1; 8]), &scope, &known, t0 + ms(125))
                .is_some()
        );
    }

    #[test]
    fn responder_does_not_answer_a_probe_with_a_tag_or_a_probe_answer() {
        let mut r = Responder::new();
        let scope = NamedScope::new([A]);
        let mut p = probe_of([1; 8]);
        p[30] = 1;
        assert!(r.decide(A, &p, &scope, &known, Instant::now()).is_none());
        assert!(
            r.decide(A, &pans([1; 8]), &scope, &known, Instant::now())
                .is_none()
        );
    }

    #[test]
    fn asker_probes_each_ip_with_no_tag_targets_and_spaces_a_shared_ip() {
        let mut a = Asker::new();
        let mut n = counter();
        let t0 = Instant::now();
        let out = a.due_probes_with(t0, &[A, B], &unreachable, &mut n);
        assert_eq!(ips(&out), vec![A, B]);
        // The same IP is not probed again before its back-off ends.
        assert!(
            a.due_probes_with(t0 + secs(1), &[A, B], &unreachable, &mut n)
                .is_empty()
        );
        let out = a.due_probes_with(t0 + secs(2), &[A, B], &unreachable, &mut n);
        assert_eq!(ips(&out), vec![A, B]);
        // A query to the same IP waits out the 50 ms spacing the probe set.
        let mut a = Asker::new();
        a.due_probes_with(t0, &[A], &unreachable, &mut n);
        assert!(
            a.due_with(t0 + ms(49), &[(A, TAG1)], &offline, &mut n)
                .is_empty()
        );
        assert_eq!(
            ips(&a.due_with(t0 + ms(50), &[(A, TAG1)], &offline, &mut n)),
            vec![A]
        );
    }

    #[test]
    fn asker_probe_backoff_and_reachable_interval_follow_the_query_rules() {
        let mut a = Asker::new();
        let mut n = counter();
        let t0 = Instant::now();
        let mut t = t0;
        for step in [2u64, 4, 8, 16, 32, 60, 60] {
            assert_eq!(a.due_probes_with(t, &[A], &unreachable, &mut n).len(), 1);
            assert!(
                a.due_probes_with(t + secs(step) - ms(1), &[A], &unreachable, &mut n)
                    .is_empty()
            );
            t += secs(step);
        }
        let mut a = Asker::new();
        assert_eq!(a.due_probes_with(t0, &[A], &reachable, &mut n).len(), 1);
        assert!(
            a.due_probes_with(t0 + secs(299), &[A], &reachable, &mut n)
                .is_empty()
        );
        assert_eq!(
            a.due_probes_with(t0 + secs(300), &[A], &reachable, &mut n)
                .len(),
            1
        );
    }

    #[test]
    fn asker_poke_and_retain_probes_reach_the_probe_schedule() {
        let mut a = Asker::new();
        let mut n = counter();
        let t0 = Instant::now();
        a.due_probes_with(t0, &[A, B], &unreachable, &mut n);
        a.poke(Some(A));
        assert_eq!(
            ips(&a.due_probes_with(t0 + ms(60), &[A, B], &unreachable, &mut n)),
            vec![A]
        );
        a.poke(None);
        assert_eq!(
            ips(&a.due_probes_with(t0 + ms(120), &[A, B], &unreachable, &mut n)),
            vec![A, B]
        );
        // Retaining the tag targets leaves the probes alone; retain_probes drops the IP that left.
        let d = a.due_probes_with(t0 + secs(3), &[A, B], &unreachable, &mut n);
        a.retain(&[]);
        assert_eq!(
            a.accept(sa(A, PORT), PORT, &pans(probe_nonce_of(&d[0].1))),
            Some(AskerEvent::ProbeAnswered { ip: A })
        );
        a.retain_probes(&[A]);
        assert_eq!(
            a.accept(sa(B, PORT), PORT, &pans(probe_nonce_of(&d[1].1))),
            None
        );
    }

    #[test]
    fn asker_retain_keeps_the_pacing_of_an_ip_that_only_has_a_probe() {
        let mut a = Asker::new();
        let mut n = counter();
        let t0 = Instant::now();
        assert_eq!(a.due_probes_with(t0, &[A], &unreachable, &mut n).len(), 1);
        // No tag target names A, but its probe schedule does: its 50 ms spacing must survive the retain.
        a.retain(&[]);
        a.poke(Some(A));
        assert!(
            a.due_probes_with(t0 + ms(10), &[A], &unreachable, &mut n)
                .is_empty()
        );
        assert_eq!(
            a.due_probes_with(t0 + ms(50), &[A], &unreachable, &mut n)
                .len(),
            1
        );
    }

    #[test]
    fn asker_accepts_a_probe_answer_only_from_the_asked_ip_and_port_with_the_nonce() {
        let mut a = Asker::new();
        let mut n = counter();
        let t0 = Instant::now();
        let d = a.due_probes_with(t0, &[A], &unreachable, &mut n);
        let nonce = probe_nonce_of(&d[0].1);
        // Wrong IP, wrong port, wrong nonce, and an ordinary answer or junk in its place.
        assert_eq!(a.accept(sa(B, PORT), PORT, &pans(nonce)), None);
        assert_eq!(a.accept(sa(A, PORT + 1), PORT, &pans(nonce)), None);
        assert_eq!(a.accept(sa(A, PORT), PORT, &pans([0xee; 8])), None);
        assert_eq!(a.accept(sa(A, PORT), PORT, &ans(nonce, [0; 32])), None);
        assert_eq!(a.accept(sa(A, PORT), PORT, b"junk"), None);
        // The match works once; the pending probe is then cleared.
        assert_eq!(
            a.accept(sa(A, PORT), PORT, &pans(nonce)),
            Some(AskerEvent::ProbeAnswered { ip: A })
        );
        assert_eq!(a.accept(sa(A, PORT), PORT, &pans(nonce)), None);
    }

    #[test]
    fn asker_a_probe_answer_never_satisfies_a_query_and_the_reverse() {
        let mut a = Asker::new();
        let mut n = counter();
        let t0 = Instant::now();
        let q_out = a.due_with(t0, &[(A, TAG1)], &offline, &mut n);
        let q_nonce = nonce_of(&q_out[0].1);
        // No probe is pending, so a probe answer with the query's nonce is refused.
        assert_eq!(a.accept(sa(A, PORT), PORT, &pans(q_nonce)), None);
        let p_out = a.due_probes_with(t0 + ms(60), &[A], &unreachable, &mut n);
        let p_nonce = probe_nonce_of(&p_out[0].1);
        // An answer carrying the probe's nonce does not clear the query, and the query's nonce still works.
        assert_eq!(a.accept(sa(A, PORT), PORT, &ans(p_nonce, TAG1)), None);
        assert!(matches!(
            a.accept(sa(A, PORT), PORT, &ans(q_nonce, TAG1)),
            Some(AskerEvent::Answered { .. })
        ));
    }

    #[test]
    fn asker_a_replaced_probe_refuses_the_old_nonce() {
        let mut a = Asker::new();
        let mut n = counter();
        let t0 = Instant::now();
        let first = probe_nonce_of(&a.due_probes_with(t0, &[A], &unreachable, &mut n)[0].1);
        let second =
            probe_nonce_of(&a.due_probes_with(t0 + secs(2), &[A], &unreachable, &mut n)[0].1);
        assert_eq!(a.accept(sa(A, PORT), PORT, &pans(first)), None);
        assert!(a.accept(sa(A, PORT), PORT, &pans(second)).is_some());
    }
}
