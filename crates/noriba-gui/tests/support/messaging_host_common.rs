//! Helpers shared by the `messaging_host` integration test files: a host with a counting wake, a sender
//! environment and one send attempt through the production path.

use std::net::{SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use noriba_gui::messaging::{Destination, MessagingHost, SendKit, send_to};
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::discovery::DiscoveryService;
use noriba_messaging::net::SendOutcome;
use noriba_messaging::protocol::MessagePayload;
use noriba_pty::WakeFn;

pub const PROJECT: &str = "wake-test";
pub const PASSCODE: &str = "correct horse battery staple";

/// A sender instance no host here shares.
pub const SENDER: [u8; 16] = [0xAB; 16];

/// A sender of its own (a guard nobody else uses, so another test's failed sends never empty its budget).
pub fn kit() -> SendKit {
    SendKit::new()
}

/// The environment of a test sender: a port no listener uses, so the dial scope never calls it ours.
pub fn env<'a>(kit: &'a SendKit, key: &'a MasterKey) -> noriba_gui::messaging::SendEnv<'a> {
    kit.env(key, SENDER, 0)
}

/// The destination of a test send: `addr`, and `instance` is the one expected there.
pub fn dest(addr: SocketAddr, instance: [u8; 16]) -> Destination {
    let SocketAddr::V4(v4) = addr else {
        panic!("a test peer is on IPv4 loopback");
    };
    Destination::at(SocketAddrV4::new(*v4.ip(), v4.port()), instance)
}

/// One send attempt at `host`'s listener through the production path (dial, handshake, frame).
pub fn send(host: &MessagingHost, key: &MasterKey, payload: &MessagePayload) -> SendOutcome {
    let kit = kit();
    let addr = SocketAddr::from(([127, 0, 0, 1], host.listener_port()));
    send_to(
        &dest(addr, host.instance()),
        &env(&kit, key),
        payload,
        Duration::from_secs(3),
    )
}

pub fn counting_wake() -> (WakeFn, Arc<AtomicUsize>) {
    let count = Arc::new(AtomicUsize::new(0));
    let c = count.clone();
    let wake: WakeFn = Arc::new(move || {
        c.fetch_add(1, Ordering::SeqCst);
    });
    (wake, count)
}

pub fn host() -> (MessagingHost, Arc<AtomicUsize>) {
    let (wake, count) = counting_wake();
    let host = MessagingHost::new_for_test(PROJECT, PASSCODE, wake, DiscoveryService::disabled())
        .expect("messaging host");
    (host, count)
}

pub const A: &str = "0b3f2c1a-1111-4aaa-8bbb-000000000001";
