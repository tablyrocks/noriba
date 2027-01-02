//! #479: what a subscriber's `Fit` does to the publisher's slots, over a real connection on loopback.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::mirror::{FitTarget, InputAction, InputKey, MirrorFrame, TerminalUuid};

use super::MirrorPublishers;
use crate::messaging::guard::{ProjectGuard, SystemClock};
use crate::messaging::host::MessagingHost;
use crate::messaging::mirror_fits::{FIT_GRACE, FitSlot};
use crate::messaging::mirror_publish_wake_tests::{PASS, host_with_terminal, wait_until, want};
use crate::messaging::mirror_test_client::TestMirrorClient;
use crate::state::ids::TerminalId;

const PEER: [u8; 16] = [7; 16];

/// Test seams of the publisher this file needs.
impl MirrorPublishers {
    /// The shared half of the only subscriber: its count drops to one when both of its threads have ended.
    fn subscriber_handle(&self) -> Arc<super::Shared> {
        super::lock(&self.inner).subs[0].shared.clone()
    }

    fn hold_next_unregister(&self, hook: impl FnOnce() + Send + 'static) {
        *super::lock(&self.unregister_hook) = Some(Box::new(hook));
    }
}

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
        // The wake comes a moment after the slot is stored: it must not be counted as a later one.
        read_up_to_here(&mut self.client);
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

/// Sends an `Input` for a terminal nobody wants and waits for its refusal, which wakes nobody: the reader has
/// handled everything sent before it.
fn read_up_to_here(client: &mut TestMirrorClient) {
    client.send(&MirrorFrame::Input {
        seq: 1,
        terminal: [0xee; 16],
        action: InputAction::Key(InputKey::Enter),
    });
    let reply = client.wait_for(Duration::from_secs(5), |f| {
        matches!(f, MirrorFrame::InputResult { .. })
    });
    assert!(reply.is_some(), "no answer to the barrier");
}

/// Connects a second time as the same instance in place of the first, which is closed once the host has replaced it:
/// on Windows the host's blocked read of a replaced connection returns only when the peer closes (or goes stale).
fn reconnect(f: &mut Fixture) {
    let newer = connect(&f.host);
    let mut older = std::mem::replace(&mut f.client, newer);
    let (_, closed) = older.frames_until_closed(Duration::from_secs(5));
    assert!(closed, "the older connection is replaced");
}

#[test]
fn a_fit_for_a_wanted_terminal_reaches_the_slots_and_wakes_the_ui() {
    let mut f = Fixture::new(true);
    want(&mut f.client, Some(f.tid));
    read_up_to_here(&mut f.client);
    let before = f.woken();
    let id = f.id();
    send_fit(&mut f.client, Some(id));
    // A take clears `operated`, so the first one that finds the slot is the one to look at.
    let mut got = Vec::new();
    wait_until("the fit", || {
        got = slots(&f.host);
        !got.is_empty()
    });
    wait_until("a wake", || f.woken() > before);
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
        read_up_to_here(&mut f.client);
        assert!(slots(&f.host).is_empty(), "share={share}");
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
    read_up_to_here(&mut f.client);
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
    let older = f.host.publishers.subscriber_handle();
    // Holds the older reader before it unregisters, until the newer connection's fit is stored.
    let (entered_tx, entered) = mpsc::channel();
    let (release, released) = mpsc::channel::<()>();
    f.host.publishers.hold_next_unregister(move || {
        let _ = entered_tx.send(());
        let _ = released.recv_timeout(Duration::from_secs(5));
    });
    reconnect(&mut f);
    entered
        .recv_timeout(Duration::from_secs(5))
        .expect("the older reader ends");
    want(&mut f.client, Some(f.tid));
    let id = f.id();
    f.client.send(&MirrorFrame::Fit {
        target: Some(FitTarget {
            cols: 150,
            ..target(id)
        }),
        operated: false,
    });
    read_up_to_here(&mut f.client);
    assert_eq!(slots(&f.host)[0].target.map(|t| t.cols), Some(150));
    release.send(()).unwrap();
    wait_until("the end of the older connection", || {
        Arc::strong_count(&older) == 1
    });
    assert_eq!(slots(&f.host)[0].lost_at, None);
}

#[test]
fn a_replaced_connection_without_a_new_fit_expires_its_fit() {
    let mut f = Fixture::new(true);
    f.fitted();
    let older = f.host.publishers.subscriber_handle();
    reconnect(&mut f);
    want(&mut f.client, Some(f.tid));
    read_up_to_here(&mut f.client);
    wait_until("the end of the older connection", || {
        Arc::strong_count(&older) == 1
    });
    let got = slots(&f.host);
    assert!(got[0].target.is_some(), "still wanted");
    assert!(got[0].lost_at.is_some());
    assert!(
        f.host
            .take_remote_fits(Instant::now() + FIT_GRACE)
            .is_empty()
    );
}

#[test]
fn a_terminal_that_is_gone_loses_its_fit_at_once() {
    let mut f = Fixture::new(true);
    f.fitted();
    f.host.publish_gone(f.id());
    assert_eq!(slots(&f.host)[0].target, None);
}

#[test]
fn a_fit_stored_after_sharing_stopped_is_cleared() {
    let guard = ProjectGuard::new(Arc::new(SystemClock)).for_host();
    let publishers = MirrorPublishers::new(Arc::new(|| {}));
    // The reader looked while the terminal was shared; sharing stopped before the insert.
    let late = FitSlot {
        instance: PEER,
        host: "h".into(),
        target: Some(target([1; 16])),
        operated: true,
        epoch: 0,
        lost_at: None,
    };
    assert!(publishers.push_fit(late, 1, &guard));
    assert_eq!(publishers.take_fits(Instant::now())[0].target, None);
}

#[test]
fn an_input_carries_the_authenticated_instance_of_its_connection() {
    let mut f = Fixture::new(true);
    want(&mut f.client, Some(f.tid));
    let terminal = f.id();
    f.client.send(&MirrorFrame::Input {
        seq: 1,
        terminal,
        action: InputAction::Key(InputKey::Enter),
    });
    let mut got = Vec::new();
    wait_until("the input", || {
        got = f.host.take_remote_inputs();
        !got.is_empty()
    });
    assert_eq!(got[0].instance, PEER);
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
    assert!(publishers.push_fit(fit([1; 16]), 1, &host_guard));
    project.advance_epoch();
    assert!(!publishers.push_fit(fit([2; 16]), 2, &host_guard));
    let stored: HashSet<[u8; 16]> = publishers
        .take_fits(Instant::now())
        .iter()
        .map(|s| s.instance)
        .collect();
    assert_eq!(stored, HashSet::from([[1; 16]]));
}
