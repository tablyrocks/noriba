//! Bounded listener and bounded sender of the messaging host (receive DoS, Gate 2): a stalled or trickling
//! peer never delays another sender, is cut at the msg1 deadline (1 s from accept) and the absolute handshake
//! deadline (3 s from accept), and a third stalled connection of one IP is refused at accept; the sender's own
//! budget holds while the listener trickles. Split out of
//! `messaging_host.rs` (Directive 4); every host binds its own port-0 listener with discovery disabled.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use noriba_gui::messaging::{MessagingHost, PEER_DEADLINE, send_to};
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::handshake::HandshakeError;
use noriba_messaging::net::{NotSentReason, SendOutcome};
use noriba_messaging::protocol::MessagePayload;

#[path = "support/messaging_host_common.rs"]
mod common;
use common::*;

fn stalled_connection(host: &MessagingHost) -> TcpStream {
    let mut s = TcpStream::connect(("127.0.0.1", host.listener_port())).expect("connect");
    // One byte: accepted and mid-handshake, never completing.
    s.write_all(&[0u8]).expect("first byte");
    s
}

#[test]
fn a_trickling_peer_does_not_delay_a_legitimate_message() {
    let (host, _) = host();
    let _stalled = stalled_connection(&host);

    let addr: SocketAddr = format!("127.0.0.1:{}", host.listener_port())
        .parse()
        .unwrap();
    let key = MasterKey::derive(PROJECT, PASSCODE);
    let started = Instant::now();
    assert_eq!(
        send(
            addr,
            &key,
            &MessagePayload::new("PEER", Some(A.into()), None, "ls"),
        ),
        SendOutcome::Written,
        "a legitimate peer is served while another stalls"
    );
    let mut got = Vec::new();
    while got.is_empty() && started.elapsed() < Duration::from_secs(2) {
        got = host.drain_incoming();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        got.len(),
        1,
        "queued within 2 s, not after the stalled peer's timeout"
    );
}

/// The sender's side: connect, handshake and frame share one absolute budget, so a listener that answers a
/// byte at a time cannot hold `send_to` past it (Gate 2 re-review B). The listener writes a valid msg2 head
/// (`NRB2`, type 1) in one go, which the initiator accepts, and only then trickles the body: a wrong head
/// would end the send at once whatever the deadline, and 35 body bytes never complete the 81-byte body. The
/// outcome is pinned to the timeout the deadline produces, with a lower bound, so an early refusal of any
/// other kind cannot satisfy it.
#[test]
fn a_sender_is_cut_at_its_absolute_budget_while_the_listener_trickles() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let trickler = std::thread::spawn(move || {
        let (mut peer, _) = listener.accept().expect("accept");
        if peer.write_all(b"NRB2\x01").is_err() {
            return;
        }
        for _ in 0..35 {
            if peer.write_all(&[7u8]).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    let key = MasterKey::derive(PROJECT, PASSCODE);
    let budget = Duration::from_millis(300);
    let started = Instant::now();
    let outcome = send_to(
        addr,
        &env(&kit(), &key),
        &MessagePayload::new("PEER", Some(A.into()), None, "ls"),
        budget,
    );
    let took = started.elapsed();
    assert_eq!(
        outcome,
        SendOutcome::NotSent(NotSentReason::Handshake(HandshakeError::Io(
            std::io::ErrorKind::TimedOut
        ))),
        "after {took:?}"
    );
    assert!(
        took >= budget - Duration::from_millis(100),
        "cut before the budget: {took:?}"
    );
    assert!(
        took < budget + Duration::from_millis(700),
        "held past the budget: {took:?}"
    );
    trickler.join().unwrap();
}

#[test]
fn a_trickling_peer_is_cut_at_the_msg1_deadline_counted_from_the_accept() {
    let (host, _) = host();
    let mut s = TcpStream::connect(("127.0.0.1", host.listener_port())).expect("connect");
    s.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
    // The NRB2 magic first (anything else is refused at once), then zeros: a msg1 that never completes.
    let mut trickle = b"NRB2".iter().copied().chain(std::iter::repeat(0u8));
    let started = Instant::now();
    let closed_after = loop {
        if started.elapsed() > PEER_DEADLINE + Duration::from_millis(1500) {
            panic!(
                "the server kept the trickling peer for {:?}",
                started.elapsed()
            );
        }
        // Trickle keeps a per-read timeout alive; only an absolute deadline cuts it.
        let next = trickle.next().expect("endless");
        if s.write_all(&[next]).is_err() {
            break started.elapsed();
        }
        let mut buf = [0u8; 1];
        match s.read(&mut buf) {
            Ok(0) => break started.elapsed(),
            Ok(_) => {}
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => break started.elapsed(),
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    // 1 s from the accept (not from the first byte, and not the 3 s of the whole handshake).
    assert!(
        closed_after >= Duration::from_millis(800),
        "cut too early: {closed_after:?}"
    );
    assert!(
        closed_after < Duration::from_millis(2000),
        "msg1 must be complete within 1 s of the accept, cut after {closed_after:?}"
    );
}

#[test]
fn a_third_stalled_connection_of_one_ip_is_refused_at_once() {
    let (host, _) = host();
    // Two pre-msg1 slots per IP: both are taken by connections that never complete.
    let _stalled: Vec<TcpStream> = (0..2).map(|_| stalled_connection(&host)).collect();
    // Let the listener accept and park both.
    std::thread::sleep(Duration::from_millis(200));

    let mut extra = TcpStream::connect(("127.0.0.1", host.listener_port())).expect("connect");
    extra
        .set_read_timeout(Some(Duration::from_millis(600)))
        .unwrap();
    let mut buf = [0u8; 32];
    let started = Instant::now();
    let outcome = extra.read(&mut buf);
    let refused = match &outcome {
        Ok(0) => true,
        Ok(_) => false,
        Err(e) => !matches!(
            e.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
        ),
    };
    assert!(
        refused,
        "the third peer of one IP must be closed at once, got {outcome:?} after {:?}",
        started.elapsed()
    );
}
