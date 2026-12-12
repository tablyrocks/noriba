//! Waiting for a mirror pair and its tickets to settle (shared by the ticket and limit test files, which both bring
//! two hosts up with a mirror each way, cut their connections and wait on positive signals - a new ticket held by
//! both sides - before they assert an absence). Every item is used by both files.

use std::time::Duration;

use crate::messaging_cpace_common::wait_until;
use crate::mirror::{lists_live, watch};
use noriba_gui::messaging::MessagingHost;

/// How long a mirror takes to come back after its connections are cut (the watcher waits one second, then
/// dials, handshakes and reads the first list).
pub const RECONNECT: Duration = Duration::from_secs(20);

/// The ids in `now` that are not in `before`, sorted.
fn new_since(now: Vec<[u8; 16]>, before: &[[u8; 16]]) -> Vec<[u8; 16]> {
    let mut fresh: Vec<_> = now.into_iter().filter(|t| !before.contains(t)).collect();
    fresh.sort();
    fresh
}

/// Waits until each side holds `n` tickets and both hold the same ones among those made since its own baseline
/// (`before_a`, `before_b`; empty for a pair that has just come up). Both halves of a ticket share its id, so the
/// same new ids on both sides prove that every half of the round's tickets is installed: the publisher installs
/// its half after it has written the first list, the watcher when it reads it, and a baseline read before both
/// are in would miss a late ticket. The full sets are not compared: at the cap of 4 each side evicts by its own
/// install order, which can differ for two tickets installed in opposite orders.
pub fn settle(
    a: &MessagingHost,
    b: &MessagingHost,
    before_a: &[[u8; 16]],
    before_b: &[[u8; 16]],
    n: usize,
) {
    wait_until(
        "both halves of every new ticket to be installed",
        RECONNECT,
        || {
            let (ta, tb) = (tickets(a), tickets(b));
            ta.len() == n && tb.len() == n && new_since(ta, before_a) == new_since(tb, before_b)
        },
    );
}

/// `a` watches `b` and nothing else is told: `b` learns `a`'s listener from the `Hello` and watches it too, so a
/// mirror runs each way (as in the app) and each side holds two tickets of the other.
pub fn mirror_up(a: &MessagingHost, b: &MessagingHost, id_b: &str) {
    watch(a, b, id_b);
    wait_mirrors(a, b, &[], &[], 2);
}

/// Waits until a mirror runs each way between `a` and `b` and `settle` holds (the baselines are the tickets
/// each side held before the round).
pub fn wait_mirrors(
    a: &MessagingHost,
    b: &MessagingHost,
    before_a: &[[u8; 16]],
    before_b: &[[u8; 16]],
    n: usize,
) {
    wait_until("the mirrors to be up both ways", RECONNECT, || {
        lists_live(a, b) && lists_live(b, a)
    });
    settle(a, b, before_a, before_b, n);
}

/// How many tickets each side holds after a cut of every connection of a pair that held `before`: two mirrors
/// came back, one ticket each, and a peer keeps at most 4.
pub fn tickets_after_cut(before: usize) -> usize {
    (before + 2).min(4)
}

/// The ids of the tickets `h` holds now.
pub fn tickets(h: &MessagingHost) -> Vec<[u8; 16]> {
    h.guard().ticket_ids()
}

/// Waits until `h` holds at least `n` tickets that are not in `before`: that many mirror connections of it
/// were made again.
pub fn wait_for_new_tickets(what: &str, h: &MessagingHost, before: &[[u8; 16]], n: usize) {
    wait_until(what, RECONNECT, || {
        tickets(h).iter().filter(|t| !before.contains(t)).count() >= n
    });
}

/// Cuts every connection of `h` the way a network drop would (the epoch and the registry stay).
pub fn cut(h: &MessagingHost) {
    h.registry().sever_transports();
}

/// Empties all four budgets of `h`: from now on only a ticket gets a connection through.
pub fn empty_budgets(h: &MessagingHost) {
    h.guard().drain_send_budget();
    h.guard().drain_receive_budget();
    assert_eq!(h.guard().budgets(), (0, 0), "all four budgets are empty");
}
