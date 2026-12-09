//! The N3 windows under the source cap, and the attempt stop lifted by a full CPace with the verified-listener
//! peer (spec 5.7 "試行の中止", 5.4).

use super::backoff_tests::{SEC, addr, bare, empty_close, guard, ip_n, ticketed};
use super::*;
use noriba_messaging::handshake::HandshakeError;
use std::net::SocketAddrV4;
use std::time::Duration;

// ---------- N3 windows under the source cap ----------

#[test]
fn a_full_source_table_drops_expired_entries_before_one_with_a_running_n3_window() {
    let (g, clock) = guard();
    // 254 sources in backoff, B with an N3 window that has run out, A with 3 free closes now.
    for n in 0..254 {
        g.on_responder_end(g.epoch(), ip_n(n), bare(HandshakeError::BadTag));
    }
    let (a, b) = (ip_n(5000), ip_n(5001));
    g.on_responder_end(g.epoch(), b, empty_close());
    clock.advance(FREE_WINDOW_FOR_TESTS + SEC); // B's window and the 1 s backoffs run out ...
    for n in 0..254 {
        g.on_responder_end(g.epoch(), ip_n(n), bare(HandshakeError::BadTag)); // ... and are renewed
    }
    for _ in 0..3 {
        g.on_responder_end(g.epoch(), a, empty_close());
    }
    // The table is full (254 + A + B). A new source takes B's place, not A's.
    g.on_responder_end(g.epoch(), ip_n(6000), bare(HandshakeError::BadTag));
    assert!(g.source_backoff(ip_n(6000)).is_some());
    // A kept its 3 closes: the 4th is free, the 5th is a stall.
    g.on_responder_end(g.epoch(), a, empty_close());
    assert_eq!(g.source_backoff(a), None);
    g.on_responder_end(g.epoch(), a, empty_close());
    assert!(g.source_backoff(a).is_some(), "A's N3 count was not reset");
}

const FREE_WINDOW_FOR_TESTS: Duration = Duration::from_secs(10);

#[test]
fn a_full_source_table_with_only_windows_left_drops_the_oldest_window() {
    let (g, clock) = guard();
    for n in 0..254 {
        g.on_responder_end(g.epoch(), ip_n(n), bare(HandshakeError::BadTag));
    }
    let (a, b) = (ip_n(5000), ip_n(5001));
    for _ in 0..3 {
        g.on_responder_end(g.epoch(), a, empty_close());
    }
    clock.advance(SEC / 2);
    for _ in 0..3 {
        g.on_responder_end(g.epoch(), b, empty_close());
    }
    // 254 + A + B fill the table; every entry is running. The oldest window (A) makes room.
    g.on_responder_end(g.epoch(), ip_n(6000), bare(HandshakeError::BadTag));
    assert!(g.source_backoff(ip_n(6000)).is_some());
    g.on_responder_end(g.epoch(), b, empty_close());
    assert_eq!(g.source_backoff(b), None);
    g.on_responder_end(g.epoch(), b, empty_close());
    assert!(g.source_backoff(b).is_some(), "B's window survived");
}

// ---------- a full CPace with the verified-listener peer lifts the stop (I1) ----------

const P: InstanceId = [2; 16];
const Q: InstanceId = [3; 16];

/// A guard where `P` is the verified listener of `x` and the address is stopped.
fn stopped_listener(x: SocketAddrV4) -> (ProjectGuard, Arc<FakeClock>) {
    let (g, clock) = guard();
    g.set_own_instance([0x0F; 16]);
    for p in [P, Q] {
        g.install_ticket(noriba_messaging::handshake::PendingTicket {
            id: [p[0]; 16],
            secret: zeroize::Zeroizing::new([p[0] | 0x80; 32]),
            peer: p,
            epoch: g.epoch(),
        });
    }
    g.record_verified_listener(g.epoch(), P, x);
    g.on_initiator_end(g.epoch(), x, bare(HandshakeError::BadTag), false, false);
    assert!(g.address_paused(x).is_some(), "set-up: the stop is there");
    (g, clock)
}

#[test]
fn an_inbound_full_cpace_from_the_listener_peer_lifts_the_stop() {
    let x = addr(5000);
    let (g, _clock) = stopped_listener(x);
    g.on_responder_end(g.epoch(), *x.ip(), Ok(()));
    assert!(
        g.address_paused(x).is_some(),
        "the IP report alone knows no peer"
    );
    g.on_peer_proved(g.epoch(), P);
    assert_eq!(g.address_paused(x), None);
    assert!(!g.take_hourly_retry(x));
    assert_eq!(g.status().paused, vec![]);
}

#[test]
fn an_outbound_full_cpace_at_another_address_lifts_the_stop() {
    let x = addr(5000);
    let y = addr(5100);
    let (g, _clock) = stopped_listener(x);
    g.on_initiator_end(g.epoch(), y, Ok(()), false, false);
    assert!(g.address_paused(x).is_some());
    g.on_peer_proved(g.epoch(), P);
    assert_eq!(g.address_paused(x), None);
}

#[test]
fn a_full_cpace_with_another_peer_leaves_the_stop() {
    let x = addr(5000);
    let (g, _clock) = stopped_listener(x);
    g.on_peer_proved(g.epoch(), Q);
    g.on_peer_proved(g.epoch(), [9; 16]);
    assert!(g.address_paused(x).is_some());
}

#[test]
fn a_stale_epoch_proof_leaves_the_stop() {
    let x = addr(5000);
    let (g, _clock) = stopped_listener(x);
    let old = g.epoch();
    g.advance_epoch();
    // The new epoch: P is verified again at x and x is stopped again.
    g.install_ticket(noriba_messaging::handshake::PendingTicket {
        id: [2; 16],
        secret: zeroize::Zeroizing::new([0x82; 32]),
        peer: P,
        epoch: g.epoch(),
    });
    g.record_verified_listener(g.epoch(), P, x);
    g.on_initiator_end(g.epoch(), x, bare(HandshakeError::BadTag), false, false);
    g.on_peer_proved(old, P);
    assert!(g.address_paused(x).is_some());
    g.on_peer_proved(g.epoch(), P);
    assert_eq!(g.address_paused(x), None);
}

#[test]
fn a_valid_offer_proof_alone_does_not_lift_the_stop() {
    let x = addr(5000);
    let (g, _clock) = stopped_listener(x);
    // A ticketed Abandoned / BadTag on either side proves only the offer; the wiring does not report a proof.
    g.on_responder_end(g.epoch(), *x.ip(), ticketed(HandshakeError::Abandoned));
    g.on_responder_end(g.epoch(), *x.ip(), ticketed(HandshakeError::BadTag));
    g.on_initiator_end(
        g.epoch(),
        x,
        ticketed(HandshakeError::Abandoned),
        false,
        true,
    );
    assert!(g.address_paused(x).is_some());
}

#[test]
fn a_proof_lifts_only_the_stops_of_that_peers_verified_listeners() {
    let x = addr(5000);
    let (g, _clock) = stopped_listener(x);
    let same_ip_other_port = addr(5001); // nobody's verified listener
    let q_listener = addr(5002);
    g.record_verified_listener(g.epoch(), Q, q_listener);
    g.on_initiator_end(
        g.epoch(),
        same_ip_other_port,
        bare(HandshakeError::BadTag),
        false,
        false,
    );
    g.on_initiator_end(
        g.epoch(),
        q_listener,
        bare(HandshakeError::BadTag),
        false,
        false,
    );
    let x2 = addr(5003);
    g.record_verified_listener(g.epoch(), P, x2);
    g.on_initiator_end(g.epoch(), x2, bare(HandshakeError::BadTag), false, false);
    g.on_peer_proved(g.epoch(), P);
    assert_eq!(g.address_paused(x), None);
    assert_eq!(g.address_paused(x2), None, "every listener address of P");
    assert!(g.address_paused(same_ip_other_port).is_some());
    assert!(g.address_paused(q_listener).is_some());
}

#[test]
fn a_proof_keeps_a_running_address_backoff() {
    let x = addr(5000);
    let (g, _clock) = stopped_listener(x);
    g.on_initiator_end(g.epoch(), x, ticketed(HandshakeError::BadTag), false, false);
    g.on_peer_proved(g.epoch(), P);
    assert_eq!(g.address_paused(x), None);
    assert!(g.address_backoff(x).is_some(), "only the stop is lifted");
}
