//! #154: the publisher's UI thread is woken when a viewer registers or
//! newly wants a terminal, so Phase A publishes what the cached replay lacks.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::discovery::DiscoveryService;
use noriba_messaging::mirror::MirrorFrame;

use super::host::MessagingHost;
use super::mirror_test_client::TestMirrorClient;
use crate::state::ids::TerminalId;

pub(super) const PASS: &str = "wake-pass";

pub(super) fn wait_until(what: &str, mut cond: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(3);
    while !cond() {
        assert!(Instant::now() < end, "{what} never happened");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A host counting its wakes with one joined terminal that shares its screen or not; no subscriber yet.
pub(super) fn host_with_terminal(share: bool) -> (MessagingHost, Arc<AtomicUsize>, TerminalId) {
    let wakes = Arc::new(AtomicUsize::new(0));
    let counter = wakes.clone();
    let mut host = MessagingHost::new_for_test(
        "wake",
        PASS,
        Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        }),
        DiscoveryService::disabled(),
    )
    .unwrap();
    let tid = TerminalId::new();
    host.join(tid, "dev", None, true, false, share).unwrap();
    (host, wakes, tid)
}

/// A host counting its wakes, one joined sharing terminal and a registered subscriber.
fn fixture() -> (
    MessagingHost,
    Arc<AtomicUsize>,
    TerminalId,
    TestMirrorClient,
) {
    let (host, wakes, tid) = host_with_terminal(true);
    let key = MasterKey::derive(host.project_name(), PASS);
    let client = TestMirrorClient::connect(host.listener_port(), &key, [7; 16]);
    wait_until("registration", || host.viewers() > 0);
    (host, wakes, tid, client)
}

pub(super) fn want(client: &mut TestMirrorClient, tid: Option<TerminalId>) {
    client.send(&MirrorFrame::Wants {
        terminals: tid
            .map(|t| t.into_uuid().into_bytes())
            .into_iter()
            .collect(),
    });
}

#[test]
fn a_new_subscriber_wakes_the_ui_thread() {
    let (_host, wakes, _tid, _client) = fixture();
    wait_until("a wake", || wakes.load(Ordering::SeqCst) >= 1);
}

#[test]
fn a_new_want_wakes_the_ui_thread() {
    let (host, wakes, tid, mut client) = fixture();
    std::thread::sleep(Duration::from_millis(100));
    let before = wakes.load(Ordering::SeqCst);
    want(&mut client, Some(tid));
    wait_until("the Wants", || !host.mirror_wants().is_empty());
    wait_until("a wake", || wakes.load(Ordering::SeqCst) > before);
}

#[test]
fn a_want_that_adds_nothing_does_not_wake() {
    let (host, wakes, tid, mut client) = fixture();
    want(&mut client, Some(tid));
    wait_until("the Wants", || !host.mirror_wants().is_empty());
    std::thread::sleep(Duration::from_millis(200));
    let before = wakes.load(Ordering::SeqCst);
    want(&mut client, Some(tid));
    std::thread::sleep(Duration::from_millis(200));
    want(&mut client, None);
    wait_until("the empty Wants", || host.mirror_wants().is_empty());
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(wakes.load(Ordering::SeqCst), before);
}
