//! #332: the macOS single-item table, `{"version":1,"passcodes":{"<uuid>":"<passcode>"}}`.
//!
//! Pure JSON codec, compiled on every OS. Neither the bytes nor the values
//! ever appear in an error or a log.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::StoreError;

/// The only table version this noriba reads or writes.
pub const TABLE_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Table {
    version: u32,
    passcodes: BTreeMap<Uuid, String>,
}

/// Serialize the table; the entry order is stable (sorted by id).
pub fn encode_table(t: &HashMap<Uuid, String>) -> Vec<u8> {
    let table = Table {
        version: TABLE_VERSION,
        passcodes: t.iter().map(|(k, v)| (*k, v.clone())).collect(),
    };
    // A map of UUID keys and string values always serializes.
    serde_json::to_vec(&table).expect("table serializes")
}

/// Parse a stored table. An unknown version, bad JSON or a wrong shape is
/// `UnknownFormat`, so a newer table is never overwritten.
pub fn decode_table(bytes: &[u8]) -> Result<HashMap<Uuid, String>, StoreError> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| StoreError::UnknownFormat)?;
    if value.get("version").and_then(|v| v.as_u64()) != Some(u64::from(TABLE_VERSION)) {
        return Err(StoreError::UnknownFormat);
    }
    let table: Table = serde_json::from_value(value).map_err(|_| StoreError::UnknownFormat)?;
    Ok(table.passcodes.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_then_decode_round_trips() {
        let mut t = HashMap::new();
        t.insert(Uuid::from_u128(1), "alpha".to_string());
        t.insert(Uuid::from_u128(2), "b\"ravo\u{3042}".to_string());
        let back = decode_table(&encode_table(&t)).unwrap();
        assert_eq!(back, t);
    }

    #[test]
    fn decode_rejects_unknown_version() {
        assert_eq!(
            decode_table(br#"{"version":2,"passcodes":{}}"#),
            Err(StoreError::UnknownFormat)
        );
    }

    #[test]
    fn decode_rejects_garbage() {
        assert_eq!(decode_table(b"not json"), Err(StoreError::UnknownFormat));
    }

    #[test]
    fn decode_rejects_version_1_with_a_bad_shape() {
        // A malformed table must never read as empty, or the next write would
        // overwrite every other project's passcode.
        let cases: [&[u8]; 5] = [
            br#"{"version":1}"#,
            br#"{"version":1,"passcodes":[]}"#,
            br#"{"version":1,"passcodes":{"not-a-uuid":"x"}}"#,
            br#"{"passcodes":{}}"#,
            br#"{"version":"1","passcodes":{}}"#,
        ];
        for case in cases {
            assert_eq!(
                decode_table(case),
                Err(StoreError::UnknownFormat),
                "{}",
                String::from_utf8_lossy(case)
            );
        }
    }

    #[test]
    fn encoded_table_has_version_1() {
        let s = String::from_utf8(encode_table(&HashMap::new())).unwrap();
        assert!(s.contains(r#""version":1"#));
    }

    #[test]
    fn empty_table_round_trips() {
        let back = decode_table(&encode_table(&HashMap::new())).unwrap();
        assert!(back.is_empty());
    }
}
