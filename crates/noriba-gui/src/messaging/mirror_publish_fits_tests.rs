//! #479: what a subscriber's `Fit` does to the publisher's slots, over a real connection on loopback.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::mirror::{FitTarget, MirrorFrame, TerminalUuid};

use super::MirrorPublishers;
use crate::messaging::guard::{ProjectGuard, SystemClock};
use crate::messaging::host::MessagingHost;
use crate::messaging::mirror_fits::{FIT_GRACE, FitSlot};
use crate::messaging::mirror_publish_wake_tests::{PASS, host_with_terminal, wait_until, want};
use crate::messaging::mirror_test_client::TestMirrorClient;
use crate::state::ids::TerminalId;

const PEER: [u8; 16] = [7; 16];

struct Fixture {
    host: MessagingHost,
    wakes: Arc<AtomicUsize>,
    tid: TerminalId,
    client: TestMirrorClient,
}

impl Fixture {
    fn new(share: bool) -> Self {
        let (host, wakes, tid) = host_with_terminal(share);
        let client = connect(&host);
        wait_until("registration", || host.viewers() > 0);
        Self {
            host,
            wakes,
            tid,
            client,
        }
    }

    fn id(&self) -> TerminalUuid {
        self.tid.into_uuid().into_bytes()
    }

    fn woken(&self) -> usize {
        self.wakes.load(Ordering::SeqCst)
    }

    /// Wants the terminal and fits it, and waits until the slot holds that.
    fn fitted(&mut self) {
        want(&mut self.client, Some(self.tid));
        wait_until("the Wants", || !self.host.mirror_wants().is_empty());
        let id = self.id();
        send_fit(&mut self.client, Some(id));
        wait_until("the fit", || {
            slots(&self.host).iter().any(|s| s.target.is_some())
        });
    }
}

fn connect(host: &MessagingHost) -> TestMirrorClient {
    let key = MasterKey::derive(host.project_name(), PASS);
    TestMirrorClient::connect_as_host(host.listener_port(), &key, PEER, "1.2.0", "lap\ttop")
}

fn target(terminal: TerminalUuid) -> FitTarget {
    FitTarget {
        terminal,
        cols: 160,
        lines: 45,
    }
}

fn send_fit(client: &mut TestMirrorClient, terminal: Option<TerminalUuid>) {
    client.send(&MirrorFrame::Fit {
        target: terminal.map(target),
        operated: true,
    });
}

fn slots(host: &MessagingHost) -> Vec<FitSlot> {
    host.take_remote_fits(Instant::now())
}

/// Sends a `Seen` behind whatever was sent before and waits for it: the reader has handled all of it.
fn read_up_to_here(f: &mut Fixture) {
    let id = f.id();
    f.client.send(&MirrorFrame::Seen {
        terminal: id,
        epoch: 0,
    });
    wait_until("the Seen", || !f.host.take_remote_seens().is_empty());
}

#[test]
fn a_fit_for_a_wanted_terminal_reaches_the_slots_and_wakes_the_ui() {
    let mut f = Fixture::new(true);
    want(&mut f.client, Some(f.tid));
    wait_until("the Wants", || !f.host.mirror_wants().is_empty());
    let before = f.woken();
    let id = f.id();
    send_fit(&mut f.client, Some(id));
    wait_until("a wake", || f.woken() > before);
    let got = slots(&f.host);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].instance, PEER);
    assert_eq!(got[0].host, "laptop");
    assert_eq!(got[0].target, Some(target(id)));
    assert!(got[0].operated);
    assert_eq!(got[0].lost_at, None);
    send_fit(&mut f.client, None);
    wait_until("the empty fit", || slots(&f.host)[0].target.is_none());
}

#[test]
fn a_fit_for_an_unwanted_or_no_screen_terminal_is_ignored() {
    for share in [true, false] {
        let mut f = Fixture::new(share);
        // Not wanted yet when sharing; wanted but never kept when not.
        if !share {
            want(&mut f.client, Some(f.tid));
        }
        let id = f.id();
        send_fit(&mut f.client, Some(id));
        // The empty fit behind it is stored, which proves the ignored one was read and the connection stayed.
        send_fit(&mut f.client, None);
        wait_until("the empty fit", || !slots(&f.host).is_empty());
        assert_eq!(slots(&f.host)[0].target, None, "share={share}");
        assert_eq!(f.host.viewers(), 1);
    }
}

#[test]
fn dropping_the_terminal_from_wants_clears_its_fit_and_wakes_the_ui() {
    let mut f = Fixture::new(true);
    f.fitted();
    let before = f.woken();
    want(&mut f.client, None);
    wait_until("the fit cleared", || slots(&f.host)[0].target.is_none());
    wait_until("a wake", || f.woken() > before);
}

#[test]
fn stopping_to_share_clears_its_fit_at_once() {
    let mut f = Fixture::new(true);
    f.fitted();
    let before = f.woken();
    let publishers = f.host.publishers.clone();
    publishers.set_sharing(f.id(), false);
    assert_eq!(slots(&f.host)[0].target, None);
    assert!(f.woken() > before);
    // Still in the subscriber's wants, but no longer shared: a late fit is ignored.
    let id = f.id();
    send_fit(&mut f.client, Some(id));
    read_up_to_here(&mut f);
    assert_eq!(slots(&f.host)[0].target, None);
}

#[test]
fn a_closed_connection_marks_the_slot_lost_and_wakes_the_ui() {
    let mut f = Fixture::new(true);
    f.fitted();
    let before = f.woken();
    let Fixture {
        host,
        wakes,
        client,
        ..
    } = f;
    drop(client);
    wait_until("the lost mark", || {
        slots(&host).iter().any(|s| s.lost_at.is_some())
    });
    wait_until("a wake", || wakes.load(Ordering::SeqCst) > before);
    assert!(host.take_remote_fits(Instant::now() + FIT_GRACE).is_empty());
}

#[test]
fn a_replaced_connection_of_the_same_instance_does_not_mark_the_new_one_lost() {
    let mut f = Fixture::new(true);
    f.fitted();
    let mut newer = connect(&f.host);
    let (_, closed) = f.client.frames_until_closed(FIT_GRACE);
    assert!(closed, "the older connection is replaced");
    // The older reader unregisters after its socket closed: a round trip on the newer one gives it time.
    want(&mut newer, Some(f.tid));
    f.client = newer;
    let id = f.id();
    send_fit(&mut f.client, Some(id));
    read_up_to_here(&mut f);
    let end = Instant::now() + std::time::Duration::from_millis(300);
    while Instant::now() < end {
        assert!(slots(&f.host).iter().all(|s| s.lost_at.is_none()));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn a_fit_under_an_ended_epoch_is_not_stored() {
    let project = ProjectGuard::new(Arc::new(SystemClock));
    let host_guard = project.for_host();
    let publishers = MirrorPublishers::new(Arc::new(|| {}));
    let fit = |instance| FitSlot {
        instance,
        host: "h".into(),
        target: Some(target([1; 16])),
        operated: true,
        epoch: 0,
        lost_at: None,
    };
    publishers.set_sharing([1; 16], true);
    assert!(publishers.push_fit(fit([1; 16]), &host_guard));
    project.advance_epoch();
    assert!(!publishers.push_fit(fit([2; 16]), &host_guard));
    let stored: HashSet<[u8; 16]> = publishers
        .take_fits(Instant::now())
        .iter()
        .map(|s| s.instance)
        .collect();
    assert_eq!(stored, HashSet::from([[1; 16]]));
}
