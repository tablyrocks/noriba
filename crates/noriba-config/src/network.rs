//! Named peer settings (`[network]` in settings.toml, Issue #375).
//!
//! `peers` lists the PCs (host names or IPv4 addresses) that messaging and the
//! remote terminal view reach without mDNS, for example over a Tailscale
//! tunnel. `lookup_port` is the UDP port each PC answers project lookups on.

use serde::{Deserialize, Deserializer, Serialize};

/// Default UDP port of the project lookup responder.
pub const DEFAULT_LOOKUP_PORT: u16 = 41100;
/// Most named peers a settings file may keep.
pub const MAX_PEERS: usize = 32;

/// Longest accepted host name, in bytes.
const MAX_NAME_LEN: usize = 253;
/// Longest accepted DNS label, in bytes.
const MAX_LABEL_LEN: usize = 63;
/// Most dropped-name lengths one warning carries.
const MAX_LOGGED_LENGTHS: usize = 32;

/// `[network]` table of settings.toml.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkSettings {
    /// Host names or IPv4 literals of the named peers, in the user's order.
    #[serde(deserialize_with = "lenient_peers")]
    pub peers: Vec<String>,
    /// UDP port of the lookup responder (1024..=65535).
    #[serde(deserialize_with = "lenient_port")]
    pub lookup_port: u16,
}

// Lenient serde: a value of the wrong type falls back to the default with a
// warning instead of failing the whole file (which would quarantine
// settings.toml and reset every setting). Peer names never reach the log.
fn lenient_peers<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    match serde_json::Value::deserialize(d)? {
        serde_json::Value::Array(items) => {
            let total = items.len();
            let kept: Vec<String> = items
                .into_iter()
                .filter_map(|v| match v {
                    serde_json::Value::String(s) => Some(s),
                    _ => None,
                })
                .collect();
            if kept.len() != total {
                tracing::warn!(
                    dropped = total - kept.len(),
                    "ignored non-string [network] peers entries"
                );
            }
            Ok(kept)
        }
        _ => {
            tracing::warn!("[network] peers is not an array; using an empty list");
            Ok(Vec::new())
        }
    }
}

fn lenient_port<'de, D: Deserializer<'de>>(d: D) -> Result<u16, D::Error> {
    let port = serde_json::Value::deserialize(d)?
        .as_u64()
        .and_then(|n| u16::try_from(n).ok());
    Ok(port.unwrap_or_else(|| {
        tracing::warn!("[network] lookup_port is not a port number; using the default");
        DEFAULT_LOOKUP_PORT
    }))
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            peers: Vec::new(),
            lookup_port: DEFAULT_LOOKUP_PORT,
        }
    }
}

/// Why a peer name was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeerNameError {
    /// Nothing but whitespace, or nothing at all.
    Empty,
    /// More than 253 bytes.
    TooLong,
    /// Not a strict IPv4 literal or LDH labels: bad characters, an empty or
    /// over-long label, a leading or trailing hyphen, a numeric-only form, or
    /// an unspecified / broadcast / multicast / loopback IPv4 literal.
    BadLabel,
    /// Contains `:` or a bracket, so it looks like an IPv6 literal.
    Ipv6,
    /// Equals a name already kept (ignoring case).
    Duplicate,
    /// The list already holds `MAX_PEERS` names.
    TooMany,
}

/// Parses a strict IPv4 dotted-decimal literal: four decimal octets with no
/// leading zeros, exactly what `Ipv4Addr` parses. Other spellings (octal,
/// hex, short forms) are not literals.
fn parse_ipv4_literal(s: &str) -> Option<std::net::Ipv4Addr> {
    s.parse().ok()
}

/// True for an address that can never name a peer: unspecified, broadcast,
/// multicast (224.0.0.0/4) or loopback (127.0.0.0/8).
fn is_non_unicast(ip: std::net::Ipv4Addr) -> bool {
    ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast() || ip.is_loopback()
}

/// True for a label a libc resolver may read as a number: all decimal digits,
/// or `0x` / `0X` followed by hex digits. BSD `inet_aton` turns names made of
/// such labels (`127.1`, `2130706433`, `010.1.1.1`) into IPv4 addresses.
fn is_numeric_label(label: &str) -> bool {
    let hex = label
        .strip_prefix("0x")
        .or_else(|| label.strip_prefix("0X"));
    match hex {
        Some(h) => !h.is_empty() && h.bytes().all(|b| b.is_ascii_hexdigit()),
        None => !label.is_empty() && label.bytes().all(|b| b.is_ascii_digit()),
    }
}

/// True for one LDH label: 1..=63 letters, digits or hyphens, with no
/// leading or trailing hyphen.
fn is_ldh_label(label: &str) -> bool {
    let b = label.as_bytes();
    !b.is_empty()
        && b.len() <= MAX_LABEL_LEN
        && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'-')
        && b[0] != b'-'
        && b[b.len() - 1] != b'-'
}

/// Validates one peer name and returns its normalized form: trimmed, and
/// lowercased when it is a host name. A name is a strict IPv4 decimal literal
/// or dot-separated LDH labels; a name whose labels are ALL numeric but that is
/// not a strict literal is refused as `BadLabel`, because a libc resolver may
/// read it as a non-decimal IPv4 form. `existing` are the names already kept;
/// a name equal to one of them (ignoring case) is a duplicate, and a full
/// list refuses any further name.
pub fn validate_peer_name(name: &str, existing: &[String]) -> Result<String, PeerNameError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(PeerNameError::Empty);
    }
    if name.contains(':') || name.contains('[') || name.contains(']') {
        return Err(PeerNameError::Ipv6);
    }
    if name.len() > MAX_NAME_LEN {
        return Err(PeerNameError::TooLong);
    }
    let normalized = if let Some(ip) = parse_ipv4_literal(name) {
        if is_non_unicast(ip) {
            return Err(PeerNameError::BadLabel);
        }
        name.to_string()
    } else if name.split('.').all(is_ldh_label) && !name.split('.').all(is_numeric_label) {
        name.to_ascii_lowercase()
    } else {
        return Err(PeerNameError::BadLabel);
    };
    if existing.iter().any(|e| e.eq_ignore_ascii_case(&normalized)) {
        return Err(PeerNameError::Duplicate);
    }
    if existing.len() >= MAX_PEERS {
        return Err(PeerNameError::TooMany);
    }
    Ok(normalized)
}

/// True when `port` may be the lookup port (unprivileged range).
pub fn validate_lookup_port(port: u16) -> bool {
    port >= 1024
}

impl NetworkSettings {
    /// Keeps the valid entries in order (normalized), drops invalid,
    /// duplicate and surplus ones, and resets a bad port to the default.
    /// Logs only the dropped count and name lengths, never the names.
    pub fn sanitized(self) -> Self {
        let mut kept: Vec<String> = Vec::new();
        let mut dropped = 0usize;
        let mut lengths: Vec<usize> = Vec::new();
        for raw in &self.peers {
            match validate_peer_name(raw, &kept) {
                Ok(name) => kept.push(name),
                Err(_) => {
                    dropped += 1;
                    if lengths.len() < MAX_LOGGED_LENGTHS {
                        lengths.push(raw.len());
                    }
                }
            }
        }
        if dropped > 0 {
            tracing::warn!(dropped, lengths = ?lengths, "dropped invalid [network] peers entries");
        }
        let lookup_port = if validate_lookup_port(self.lookup_port) {
            self.lookup_port
        } else {
            tracing::warn!("invalid [network] lookup_port; using the default");
            DEFAULT_LOOKUP_PORT
        };
        Self {
            peers: kept,
            lookup_port,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingsState;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn defaults_are_empty_peers_and_the_default_port() {
        let n = NetworkSettings::default();
        assert!(n.peers.is_empty());
        assert_eq!(n.lookup_port, 41100);
    }

    #[test]
    fn a_missing_lookup_port_loads_41100_and_a_saved_47100_is_kept() {
        let st: SettingsState = toml::from_str("[network]\npeers = [\"home-pc\"]\n").unwrap();
        assert_eq!(st.network.lookup_port, 41100);
        let st: SettingsState = toml::from_str("[network]\nlookup_port = 47100\n").unwrap();
        assert_eq!(st.network.lookup_port, 47100);
    }

    #[test]
    fn old_settings_without_network_load_the_defaults() {
        let st: SettingsState = toml::from_str("[sidebar]\nmotion = false\n").unwrap();
        assert_eq!(st.network, NetworkSettings::default());
    }

    #[test]
    fn network_section_round_trips_through_toml() {
        let st: SettingsState = toml::from_str(
            "[network]\npeers = [\"home-pc\", \"100.120.19.84\"]\nlookup_port = 47200\n",
        )
        .unwrap();
        assert_eq!(st.network.peers, s(&["home-pc", "100.120.19.84"]));
        assert_eq!(st.network.lookup_port, 47200);
        let back: SettingsState = toml::from_str(&toml::to_string(&st).unwrap()).unwrap();
        assert_eq!(back.network, st.network);
    }

    #[test]
    fn valid_names_pass_and_host_names_are_lowercased() {
        for ok in ["home-pc", "home-pc.tail1234.ts.net", "100.120.19.84"] {
            assert_eq!(validate_peer_name(ok, &[]).as_deref(), Ok(ok), "{ok}");
        }
        assert_eq!(
            validate_peer_name("  Home-PC.Example ", &[]).as_deref(),
            Ok("home-pc.example")
        );
    }

    #[test]
    fn invalid_names_fail_with_the_right_error() {
        let long_label = "a".repeat(64);
        let long_name = format!("{0}.{0}.{0}.{1}", "a".repeat(63), "b".repeat(62));
        assert_eq!(long_name.len(), 254);
        let cases: [(&str, PeerNameError); 12] = [
            ("", PeerNameError::Empty),
            ("   ", PeerNameError::Empty),
            ("-a", PeerNameError::BadLabel),
            ("a-", PeerNameError::BadLabel),
            ("a..b", PeerNameError::BadLabel),
            (&long_label, PeerNameError::BadLabel),
            (&long_name, PeerNameError::TooLong),
            ("::1", PeerNameError::Ipv6),
            ("fe80::1", PeerNameError::Ipv6),
            ("[::1]", PeerNameError::Ipv6),
            ("a b", PeerNameError::BadLabel),
            ("a_b", PeerNameError::BadLabel),
        ];
        for (name, err) in cases {
            assert_eq!(validate_peer_name(name, &[]), Err(err), "{name:?}");
        }
    }

    #[test]
    fn duplicates_are_refused_ignoring_case() {
        let existing = s(&["home-pc"]);
        assert_eq!(
            validate_peer_name("HOME-PC", &existing),
            Err(PeerNameError::Duplicate)
        );
        assert_eq!(
            validate_peer_name("other", &existing).as_deref(),
            Ok("other")
        );
    }

    #[test]
    fn the_33rd_entry_is_refused() {
        let existing: Vec<String> = (0..MAX_PEERS).map(|i| format!("pc{i}")).collect();
        assert_eq!(
            validate_peer_name("one-more", &existing),
            Err(PeerNameError::TooMany)
        );
        assert!(validate_peer_name("one-more", &existing[..MAX_PEERS - 1]).is_ok());
    }

    #[test]
    fn numeric_only_names_that_are_not_strict_literals_are_refused() {
        for bad in [
            "010.1.1.1",
            "999.1.1.1",
            "127.1",
            "1.2.3",
            "2130706433",
            "0x7f000001",
        ] {
            assert_eq!(
                validate_peer_name(bad, &[]),
                Err(PeerNameError::BadLabel),
                "{bad}"
            );
        }
        for ok in ["100.120.19.84", "pc1.tail1234.ts.net", "1.2.3.example"] {
            assert_eq!(validate_peer_name(ok, &[]).as_deref(), Ok(ok), "{ok}");
        }
    }

    #[test]
    fn non_unicast_ipv4_literals_are_refused() {
        for bad in [
            "0.0.0.0",
            "255.255.255.255",
            "224.0.0.1",
            "239.1.2.3",
            "127.0.0.1",
        ] {
            assert_eq!(
                validate_peer_name(bad, &[]),
                Err(PeerNameError::BadLabel),
                "{bad}"
            );
        }
        assert!(validate_peer_name("100.64.0.1", &[]).is_ok());
    }

    #[test]
    fn wrong_typed_network_values_fall_back_leniently() {
        for (src, peers, port) in [
            ("lookup_port = 70000", s(&[]), DEFAULT_LOOKUP_PORT),
            ("lookup_port = -1", s(&[]), DEFAULT_LOOKUP_PORT),
            ("lookup_port = \"41100\"", s(&[]), DEFAULT_LOOKUP_PORT),
            ("peers = \"home-pc\"", s(&[]), DEFAULT_LOOKUP_PORT),
            (
                "peers = [\"a\", 1, \"b\"]",
                s(&["a", "b"]),
                DEFAULT_LOOKUP_PORT,
            ),
        ] {
            let st: SettingsState = toml::from_str(&format!(
                "[appearance]\nmode = \"dark\"\n[network]\n{src}\n"
            ))
            .unwrap_or_else(|e| panic!("{src}: {e}"));
            assert_eq!(st.network.peers, peers, "{src}");
            assert_eq!(st.network.lookup_port, port, "{src}");
        }
    }

    #[test]
    fn lookup_port_range_is_1024_to_65535() {
        assert!(!validate_lookup_port(0));
        assert!(!validate_lookup_port(1023));
        assert!(validate_lookup_port(1024));
        assert!(validate_lookup_port(65535));
    }

    #[test]
    fn sanitized_drops_bad_entries_and_keeps_order() {
        let n = NetworkSettings {
            peers: s(&["Beta", "bad name", "alpha", "BETA", "::1", "", "100.1.2.3"]),
            lookup_port: 80,
        }
        .sanitized();
        assert_eq!(n.peers, s(&["beta", "alpha", "100.1.2.3"]));
        assert_eq!(n.lookup_port, DEFAULT_LOOKUP_PORT);
    }

    #[test]
    fn sanitized_caps_the_list_and_keeps_a_good_port() {
        let n = NetworkSettings {
            peers: (0..40).map(|i| format!("pc{i}")).collect(),
            lookup_port: 50000,
        }
        .sanitized();
        assert_eq!(n.peers.len(), MAX_PEERS);
        assert_eq!(n.peers[0], "pc0");
        assert_eq!(n.peers[MAX_PEERS - 1], format!("pc{}", MAX_PEERS - 1));
        assert_eq!(n.lookup_port, 50000);
    }
}
