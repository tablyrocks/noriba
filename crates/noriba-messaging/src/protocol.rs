//! Wire protocol and payload structures for noriba-messaging (the AEAD framing lives in `frame.rs`).

use serde::{Deserialize, Serialize};

/// Wire format version.
pub const WIRE_VERSION: u32 = 1;

/// Payload delivered across the encrypted stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MessagePayload {
    pub v: u32,
    pub sender_host: String,
    pub sender_term: Option<String>,
    /// v0.5.7: the role the sending terminal joined with, if any. `default`
    /// keeps `WIRE_VERSION` at 1: a v0.5.6 payload reads as `None` and a
    /// v0.5.6 receiver ignores the field.
    #[serde(default)]
    pub sender_role: Option<String>,
    pub target_id: Option<String>,
    pub target_role: Option<String>,
    pub content: String,
    #[serde(default)]
    pub no_enter: bool,
}

impl MessagePayload {
    pub fn new(
        sender_host: impl Into<String>,
        target_id: Option<String>,
        target_role: Option<String>,
        content: impl Into<String>,
    ) -> Self {
        Self {
            v: WIRE_VERSION,
            sender_host: sender_host.into(),
            sender_term: None,
            sender_role: None,
            target_id,
            target_role,
            content: content.into(),
            no_enter: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// v0.5.7: the sender's role rides in the payload; the wire version stays
    /// 1 because a payload without the field (v0.5.6) reads as `None`.
    #[test]
    fn sender_role_survives_json_and_a_payload_without_it_reads_as_none() {
        let mut payload = MessagePayload::new("MY-PC", Some("term-1".into()), None, "hi");
        payload.sender_term = Some("35b404f4-b951-425d-9ccf-9c5edd03a6d7".into());
        payload.sender_role = Some("mac".into());

        let json = serde_json::to_vec(&payload).expect("serialize");
        let decoded: MessagePayload = serde_json::from_slice(&json).expect("deserialize");
        assert_eq!(decoded.sender_role.as_deref(), Some("mac"));
        assert_eq!(decoded, payload);

        let legacy = r#"{"v":1,"sender_host":"PEER","sender_term":"term-1","target_id":"t","target_role":null,"content":"x","no_enter":false}"#;
        let decoded: MessagePayload = serde_json::from_str(legacy).expect("a v0.5.6 payload");
        assert_eq!(decoded.sender_role, None);
        assert_eq!(decoded.sender_term.as_deref(), Some("term-1"));

        assert_eq!(MessagePayload::new("A", None, None, "x").sender_role, None);
    }
}
