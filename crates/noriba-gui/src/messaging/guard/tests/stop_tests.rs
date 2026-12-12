//! The attempt stop: lifted by a full CPace with the verified-listener peer (spec 5.7 "試行の中止", 5.4) and by the
//! hourly retry (one shared right).

use super::backoff_tests::{HOUR, SEC, addr, bare, guard, ticketed};
use super::*;
use noriba_messaging::handshake::HandshakeError;
use std::io::ErrorKind;
use std::net::SocketAddrV4;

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
    g.on_initiator_end(g.epoch(), x, bare(HandshakeError::BadTag), false);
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
    g.on_initiator_end(g.epoch(), y, Ok(()), false);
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
    g.on_initiator_end(g.epoch(), x, bare(HandshakeError::BadTag), false);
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
    g.on_initiator_end(g.epoch(), x, ticketed(HandshakeError::Abandoned), false);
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
    );
    g.on_initiator_end(g.epoch(), q_listener, bare(HandshakeError::BadTag), false);
    let x2 = addr(5003);
    g.record_verified_listener(g.epoch(), P, x2);
    g.on_initiator_end(g.epoch(), x2, bare(HandshakeError::BadTag), false);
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
    g.on_initiator_end(g.epoch(), x, ticketed(HandshakeError::BadTag), false);
    g.on_peer_proved(g.epoch(), P);
    assert_eq!(g.address_paused(x), None);
    assert!(g.address_backoff(x).is_some(), "only the stop is lifted");
}

// ---------- the hourly retry (spec 5.7 "1 時間たったとき") ----------

#[test]
fn the_hourly_retry_is_one_shared_right_per_address_per_hour() {
    let (g, clock) = guard();
    let a = addr(5000);
    assert!(
        !g.take_hourly_retry(a),
        "an address that is not stopped has nothing to retry"
    );
    g.on_initiator_end(g.epoch(), a, bare(HandshakeError::BadTag), false);
    assert!(!g.take_hourly_retry(a), "not before the hour is over");
    clock.advance(HOUR - SEC);
    assert!(!g.take_hourly_retry(a));
    clock.advance(SEC);
    // MirrorWatcher and msg send ask inside the same hour: only the first gets it.
    assert!(g.take_hourly_retry(a));
    assert!(!g.take_hourly_retry(a));
    assert!(!g.take_hourly_retry(a));
    // The stop is still there; the next right comes an hour after the last grant.
    assert!(g.address_paused(a).is_some());
    clock.advance(HOUR);
    assert!(g.take_hourly_retry(a));
    assert!(!g.take_hourly_retry(a));
}

#[test]
fn the_hourly_retry_right_is_per_address() {
    let (g, clock) = guard();
    g.on_initiator_end(g.epoch(), addr(5000), bare(HandshakeError::BadTag), false);
    g.on_initiator_end(g.epoch(), addr(5001), bare(HandshakeError::BadTag), false);
    clock.advance(HOUR);
    assert!(g.take_hourly_retry(addr(5000)));
    assert!(g.take_hourly_retry(addr(5001)));
}

#[test]
fn a_set_back_wall_clock_does_not_push_the_retry_out() {
    let (g, clock) = guard();
    let a = addr(5000);
    g.on_initiator_end(g.epoch(), a, bare(HandshakeError::BadTag), false);
    clock.rewind_wall(10 * HOUR);
    let shown = g.address_paused(a).expect("stopped");
    assert!(
        shown <= clock.wall() + HOUR,
        "shown resume time is at most one hour away"
    );
    clock.advance(HOUR);
    assert!(g.take_hourly_retry(a));
}

#[test]
fn a_failed_hourly_retry_renews_the_stop_and_is_flagged() {
    let (g, clock) = guard();
    let a = addr(5000);
    g.on_initiator_end(g.epoch(), a, bare(HandshakeError::BadTag), false);
    assert_eq!(
        g.status().hourly_retry_bad_tags,
        0,
        "the first strike is counted by the notifier"
    );
    clock.advance(HOUR);
    assert!(g.take_hourly_retry(a));
    g.on_initiator_end(g.epoch(), a, bare(HandshakeError::BadTag), true);
    assert_eq!(g.status().hourly_retry_bad_tags, 1);
    assert_eq!(
        g.address_paused(a),
        Some(clock.wall() + HOUR),
        "stopped for another hour"
    );
    // A retry that fails differently, or a ticketed BadTag, is not that flag.
    g.on_initiator_end(g.epoch(), a, ticketed(HandshakeError::BadTag), true);
    g.on_initiator_end(
        g.epoch(),
        a,
        bare(HandshakeError::Io(ErrorKind::TimedOut)),
        true,
    );
    assert_eq!(g.status().hourly_retry_bad_tags, 1);
}

// ---------- the record of a verified listener lifts the stop on its address (Q1) ----------

fn install_for(g: &ProjectGuard, p: InstanceId) {
    g.install_ticket(noriba_messaging::handshake::PendingTicket {
        id: [p[0]; 16],
        secret: zeroize::Zeroizing::new([p[0] | 0x80; 32]),
        peer: p,
        epoch: g.epoch(),
    });
}

fn guard_with_own() -> (ProjectGuard, Arc<FakeClock>) {
    let (g, clock) = guard();
    g.set_own_instance([0x0F; 16]);
    (g, clock)
}

#[test]
fn recording_the_verified_listener_lifts_the_stop_on_that_address() {
    // The address becomes P's verified listener through the very CPace that proves it: the stop was set
    // before any listener record existed, and the ticket arrives after the CPace is reported.
    let x = addr(5000);
    let (g, _clock) = guard_with_own();
    g.on_initiator_end(g.epoch(), x, bare(HandshakeError::BadTag), false);
    g.on_initiator_end(g.epoch(), x, Ok(()), true);
    assert!(
        g.address_paused(x).is_some(),
        "the CPace report alone lifts no stop"
    );
    install_for(&g, P);
    g.record_verified_listener(g.epoch(), P, x);
    assert_eq!(g.address_paused(x), None);
    assert!(!g.take_hourly_retry(x));
}

#[test]
fn a_record_that_is_not_kept_lifts_nothing() {
    let x = addr(5000);
    let (g, _clock) = guard_with_own();
    g.on_initiator_end(g.epoch(), x, bare(HandshakeError::BadTag), false);
    g.record_verified_listener(g.epoch(), P, x); // P holds no ticket: not kept
    assert!(g.address_paused(x).is_some());
    assert_eq!(g.verified_listeners(), vec![]);
}

#[test]
fn a_stale_epoch_record_lifts_nothing() {
    let x = addr(5000);
    let (g, _clock) = guard_with_own();
    install_for(&g, P);
    let old = g.epoch();
    g.advance_epoch();
    install_for(&g, P);
    g.on_initiator_end(g.epoch(), x, bare(HandshakeError::BadTag), false);
    g.record_verified_listener(old, P, x);
    assert!(g.address_paused(x).is_some());
}

#[test]
fn a_kept_record_leaves_a_running_address_backoff_and_other_stops() {
    let x = addr(5000);
    let other = addr(5001);
    let (g, _clock) = guard_with_own();
    g.on_initiator_end(g.epoch(), x, bare(HandshakeError::BadTag), false);
    g.on_initiator_end(g.epoch(), x, ticketed(HandshakeError::BadTag), false);
    g.on_initiator_end(g.epoch(), other, bare(HandshakeError::BadTag), false);
    install_for(&g, P);
    g.record_verified_listener(g.epoch(), P, x);
    assert_eq!(g.address_paused(x), None);
    assert!(g.address_backoff(x).is_some(), "the ticketed backoff stays");
    assert!(
        g.address_paused(other).is_some(),
        "another address's stop stays"
    );
}

#[test]
fn an_initiator_ok_alone_lifts_no_stop() {
    let x = addr(5000);
    let (g, _clock) = guard_with_own();
    g.on_initiator_end(g.epoch(), x, bare(HandshakeError::BadTag), false);
    g.on_initiator_end(g.epoch(), x, Ok(()), false);
    assert!(g.address_paused(x).is_some());
}

#[test]
fn a_successful_hourly_retry_lifts_the_stop_through_the_listener_record() {
    let x = addr(5000);
    let (g, clock) = guard_with_own();
    g.on_initiator_end(g.epoch(), x, bare(HandshakeError::BadTag), false);
    clock.advance(HOUR);
    assert!(g.take_hourly_retry(x));
    g.on_initiator_end(g.epoch(), x, Ok(()), true);
    install_for(&g, P);
    g.record_verified_listener(g.epoch(), P, x);
    assert_eq!(g.address_paused(x), None);
    assert!(!g.take_hourly_retry(x));
}

// ---------- several peers listed at one address (Q3) ----------

#[test]
fn a_new_instance_recorded_at_an_address_another_peer_is_listed_at_lifts_the_stop() {
    // (P, X) is listed first; Q, a new instance, proves X later. Spec 5.7: a full CPace with a peer whose
    // verified listener the address is lifts the stop, and Q is one.
    let x = addr(5000);
    let (g, _clock) = stopped_listener(x);
    g.record_verified_listener(g.epoch(), Q, x);
    assert!(
        g.verified_listeners().contains(&(Q, x)),
        "Q's record is kept"
    );
    assert_eq!(g.address_paused(x), None);
}

#[test]
fn a_proof_by_the_second_peer_listed_at_an_address_lifts_the_stop() {
    let x = addr(5000);
    let (g, _clock) = stopped_listener(x);
    g.record_verified_listener(g.epoch(), Q, x); // lifts the first stop
    g.on_initiator_end(g.epoch(), x, bare(HandshakeError::BadTag), false); // a fresh stop
    assert!(g.address_paused(x).is_some(), "set-up: stopped again");
    g.on_peer_proved(g.epoch(), Q);
    assert_eq!(g.address_paused(x), None);
}
