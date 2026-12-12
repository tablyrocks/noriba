//! Named peer settings (`[network]` in settings.toml, Issue #375).
//!
//! `peers` lists the PCs (host names or IPv4 addresses) that messaging and the
//! remote terminal view reach without mDNS, for example over a Tailscale
//! tunnel. `lookup_port` is the UDP port each PC answers project lookups on.

use serde::{Deserialize, Serialize};

/// Default UDP port of the project lookup responder.
pub const DEFAULT_LOOKUP_PORT: u16 = 47100;
/// Most named peers a settings file may keep.
pub const MAX_PEERS: usize = 32;

/// Longest accepted host name, in bytes.
const MAX_NAME_LEN: usize = 253;
/// Longest accepted DNS label, in bytes.
const MAX_LABEL_LEN: usize = 63;

/// `[network]` table of settings.toml.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkSettings {
    /// Host names or IPv4 literals of the named peers, in the user's order.
    pub peers: Vec<String>,
    /// UDP port of the lookup responder (1024..=65535).
    pub lookup_port: u16,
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
    Empty,
    TooLong,
    BadLabel,
    Ipv6,
    Duplicate,
    TooMany,
}

/// True for an IPv4 dotted-decimal literal (four decimal octets, 0..=255).
fn is_ipv4_literal(s: &str) -> bool {
    let mut parts = 0;
    for part in s.split('.') {
        parts += 1;
        if part.is_empty() || part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        if part.parse::<u16>().map_or(true, |n| n > 255) {
            return false;
        }
    }
    parts == 4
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
/// lowercased when it is a host name. `existing` are the names already kept;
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
    let normalized = if is_ipv4_literal(name) {
        name.to_string()
    } else if name.split('.').all(is_ldh_label) {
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
    /// Logs only counts, never the names.
    pub fn sanitized(self) -> Self {
        let mut kept: Vec<String> = Vec::new();
        let mut dropped = 0usize;
        for raw in &self.peers {
            match validate_peer_name(raw, &kept) {
                Ok(name) => kept.push(name),
                Err(_) => dropped += 1,
            }
        }
        if dropped > 0 {
            tracing::warn!(dropped, "dropped invalid [network] peers entries");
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
        assert_eq!(n.lookup_port, 47100);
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
    fn out_of_range_ipv4_octets_are_not_literals_but_are_host_names() {
        // "999.1.1.1" is all-digit LDH labels, so it stays a legal host name.
        assert_eq!(
            validate_peer_name("999.1.1.1", &[]).as_deref(),
            Ok("999.1.1.1")
        );
        assert!(!is_ipv4_literal("999.1.1.1"));
        assert!(!is_ipv4_literal("1.2.3"));
        assert!(is_ipv4_literal("0.0.0.0"));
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
