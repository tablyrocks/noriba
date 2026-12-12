//! Feeding a host a peer's mDNS record and reading the directory (shared by the ticket and restart test files,
//! which both drive the mirror watcher through the peer table because the test hosts run no mDNS).

use noriba_gui::messaging::MessagingHost;
use noriba_messaging::peers::PeerEvent;

use crate::messaging_cpace_common::record;

/// `watcher` browses a record of `target`'s terminal `id`, so its mirror watcher connects to `target`.
pub fn watch(watcher: &MessagingHost, target: &MessagingHost, id: &str) {
    watcher.peers().apply(PeerEvent::Resolved(record(
        id,
        "worker",
        target.listener_port(),
    )));
}

/// Whether `watcher` lists `target` as live.
pub fn lists_live(watcher: &MessagingHost, target: &MessagingHost) -> bool {
    watcher
        .directory()
        .snapshot()
        .iter()
        .any(|row| row.instance == target.instance() && row.live)
}
