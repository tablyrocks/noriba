//! The IPv4 addresses of the named peers (`peers = [...]`) this host has resolved: the only addresses outside
//! the own subnets that a dial may target, and only through a `/32` tunnel source (see `route`).

use std::collections::BTreeSet;
use std::net::Ipv4Addr;

/// The resolved IPv4 addresses of the configured named peers. Empty by default: with no scope every dial behaves
/// as it did before named peers existed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NamedScope {
    ips: BTreeSet<Ipv4Addr>,
}

impl NamedScope {
    /// A scope of exactly these addresses.
    pub fn new(ips: impl IntoIterator<Item = Ipv4Addr>) -> Self {
        Self {
            ips: ips.into_iter().collect(),
        }
    }

    /// Whether `ip` is a resolved named-peer address.
    pub fn contains(&self, ip: Ipv4Addr) -> bool {
        self.ips.contains(&ip)
    }

    /// Whether no name has resolved (every dial then behaves as without named peers).
    pub fn is_empty(&self) -> bool {
        self.ips.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_scope_is_empty_and_contains_nothing() {
        let s = NamedScope::default();
        assert!(s.is_empty());
        assert!(!s.contains(Ipv4Addr::new(100, 120, 19, 84)));
    }

    #[test]
    fn a_scope_contains_exactly_its_addresses() {
        let a = Ipv4Addr::new(100, 120, 19, 84);
        let s = NamedScope::new([a, a, Ipv4Addr::new(100, 99, 0, 1)]);
        assert!(!s.is_empty());
        assert!(s.contains(a));
        assert!(!s.contains(Ipv4Addr::new(100, 120, 19, 85)));
    }
}
