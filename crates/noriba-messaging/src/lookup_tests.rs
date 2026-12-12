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
