use super::*;

const _: () = assert!(ANSWER_LEN < QUERY_LEN);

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
}
