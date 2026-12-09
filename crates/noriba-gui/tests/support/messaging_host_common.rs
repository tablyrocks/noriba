//! Helpers shared by the `messaging_host` integration test files: a host with a counting wake, a sender
//! environment and one send attempt through the production path.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use noriba_gui::messaging::{MessagingHost, SendEnv, send_to};
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::discovery::DiscoveryService;
use noriba_messaging::net::SendOutcome;
use noriba_messaging::protocol::MessagePayload;
use noriba_pty::WakeFn;

pub const PROJECT: &str = "wake-test";
pub const PASSCODE: &str = "correct horse battery staple";

/// A sender instance no host here shares.
pub const SENDER: [u8; 16] = [0xAB; 16];

/// The environment of a test sender: a port no listener uses, so the dial scope never calls it ours.
pub fn env(key: &MasterKey) -> SendEnv<'_> {
    SendEnv {
        key,
        instance: SENDER,
        listener_port: 0,
    }
}

/// One send attempt on `addr` through the production path (dial, handshake, frame).
pub fn send(addr: SocketAddr, key: &MasterKey, payload: &MessagePayload) -> SendOutcome {
    send_to(addr, &env(key), payload, Duration::from_secs(3))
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
    let host =
        MessagingHost::new_with_discovery(PROJECT, PASSCODE, wake, DiscoveryService::disabled())
            .expect("messaging host");
    (host, count)
}

pub const A: &str = "0b3f2c1a-1111-4aaa-8bbb-000000000001";
