//! The fifth candidate source of the mirror watcher: addresses that lookup answers named (#375, spec 5.3).
//!
//! An answer names an address, not an instance, so it carries no claim; the dial that reaches it proves the
//! instance (`mirror_watch_dial`). The caps of `WatchTargets` are not touched here: the merge only adds the
//! address with the `NAMED` bit, and the table's own rules (256 candidates, connecting slots, two per IP) apply.

use super::Sources;
use noriba_messaging::handshake::InstanceId;
use std::net::SocketAddrV4;

/// Adds every answered address as a `NAMED` candidate. Port 0 is skipped (the lookup codec never yields it).
pub(super) fn merge(
    add: &mut dyn FnMut(SocketAddrV4, Sources, Option<(InstanceId, u32)>),
    named: &[SocketAddrV4],
) {
    for addr in named {
        if addr.port() != 0 {
            add(*addr, Sources::NAMED, None);
        }
    }
}

#[cfg(test)]
#[path = "watch_targets_named_tests.rs"]
mod tests;
