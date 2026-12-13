//! #155: a `Seen` frame acknowledges a wait on the publishing side through the
//! local rules (`acknowledge_wait`), only for the current epoch of a wanted,
//! joined, sharing terminal.

use crate::state::project::ProjectPasscode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::mirror::{MirrorFrame, TerminalState, TerminalUuid};
use noriba_pty::FakePty;
use noriba_viewer::protocol::IpcRequest;

use crate::app::App;
use crate::messaging::mirror_test_client::TestMirrorClient;
use crate::messaging::remote_input::MAX_PENDING_INPUTS;
use crate::state::ids::TerminalId;

const PASS: &str = "seen-test-passcode";

/// A test app with one joined terminal sharing its screen; the window is not
/// active, so nothing is acknowledged locally by being looked at.
fn fixture() -> (App, TerminalId, Arc<Mutex<FakePty>>) {
    let mut app = App::new_test_app().unwrap();
    let pid = app.state().active_project.expect("seeded project");
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .passcode = ProjectPasscode::set_in_store(PASS);
    let (tid, fake) = app.test_seed_fake_session();
    let resp = app.handle_ipc_request(IpcRequest::MsgJoin {
        terminal: tid.into_uuid().to_string(),
        role: "dev".into(),
        desc: None,
        auto_enter: true,
        raw: false,
        share_screen: true,
    });
    assert!(resp.ok, "{resp:?}");
    app.set_window_active_for_test(false);
    (app, tid, fake)
}

fn connect(app: &App, instance: u8) -> TestMirrorClient {
    let host = app.messaging_hosts().values().next().expect("a host");
    let key = MasterKey::derive(host.project_name(), PASS);
    TestMirrorClient::connect_with_version(host.listener_port(), &key, [instance; 16], "0.5.31")
}

fn wait_until(what: &str, mut cond: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(3);
    while !cond() {
        assert!(Instant::now() < end, "{what} never happened");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn id(tid: TerminalId) -> TerminalUuid {
    tid.into_uuid().into_bytes()
}

fn is_list(f: &MirrorFrame) -> bool {
    matches!(f, MirrorFrame::TerminalsV2 { .. })
}

fn next_list(c: &mut TestMirrorClient) -> Vec<TerminalState> {
    match c.wait_for(Duration::from_secs(3), is_list) {
        Some(MirrorFrame::TerminalsV2 { all, .. }) => all,
        other => panic!("expected TerminalsV2, got {other:?}"),
    }
}

/// Connects a subscriber that wants `tid` and has taken the list sent on registration and the first published one.
fn watch(app: &mut App, tid: TerminalId, instance: u8) -> TestMirrorClient {
    let mut c = connect(app, instance);
    // The list every subscriber is sent on registration (whatever the publisher held), before Phase A publishes.
    let _ = next_list(&mut c);
    c.send(&MirrorFrame::Wants {
        terminals: vec![id(tid)],
    });
    wait_until("the Wants", || {
        !app.messaging_hosts()
            .values()
            .next()
            .unwrap()
            .mirror_wants()
            .is_empty()
    });
    app.sync_mirror_publish(Instant::now());
    let _ = next_list(&mut c);
    c
}

/// Feeds an OSC 7501 report through the fake PTY and publishes; answers the wait epoch.
fn report(
    app: &mut App,
    fake: &Arc<Mutex<FakePty>>,
    c: &mut TestMirrorClient,
    osc: &[u8],
) -> Option<u64> {
    fake.lock().unwrap().push_incoming(osc);
    app.test_pump_all_sessions();
    app.test_run_notification_syncs();
    app.sync_mirror_publish(Instant::now());
    next_list(c)[0].waiting.as_ref().map(|w| w.epoch)
}

/// Hands a `Seen` to the publisher, then runs the Phase A steps that apply and publish it.
fn deliver_seen(app: &mut App, c: &mut TestMirrorClient, tid: TerminalId, epoch: u64) {
    c.send(&MirrorFrame::Seen {
        terminal: id(tid),
        epoch,
    });
    std::thread::sleep(Duration::from_millis(300));
    app.sync_remote_seen();
    app.sync_mirror_publish(Instant::now());
}

#[test]
fn seen_with_the_current_epoch_clears_a_done_wait_and_republishes() {
    let (mut app, tid, fake) = fixture();
    let mut c = watch(&mut app, tid, 7);
    let epoch = report(&mut app, &fake, &mut c, b"]7501;state=done").expect("waiting");

    deliver_seen(&mut app, &mut c, tid, epoch);

    assert!(
        next_list(&mut c)[0].waiting.is_none(),
        "the Done was acknowledged"
    );
    assert!(!app.state().attention.contains_key(&tid));
}

#[test]
fn seen_never_clears_a_permission_wait() {
    let (mut app, tid, fake) = fixture();
    let mut c = watch(&mut app, tid, 7);
    let epoch = report(
        &mut app,
        &fake,
        &mut c,
        b"]7501;state=blocked:kind=permission",
    )
    .expect("waiting");

    deliver_seen(&mut app, &mut c, tid, epoch);

    assert!(
        c.wait_for(Duration::from_millis(500), is_list).is_none(),
        "nothing changed, nothing republished"
    );
    assert!(
        app.state().attention.contains_key(&tid),
        "a permission wait stays"
    );
}

#[test]
fn seen_for_an_older_epoch_is_ignored() {
    let (mut app, tid, fake) = fixture();
    let mut c = watch(&mut app, tid, 7);
    let first = report(&mut app, &fake, &mut c, b"]7501;state=done").expect("waiting");
    assert_eq!(
        report(&mut app, &fake, &mut c, b"]7501;state=working"),
        None
    );
    let second = report(&mut app, &fake, &mut c, b"]7501;state=done").expect("waiting again");
    assert!(second > first);

    deliver_seen(&mut app, &mut c, tid, first);

    assert!(
        app.state().attention.contains_key(&tid),
        "the newer wait stays"
    );
}

#[test]
fn seen_for_an_unwanted_terminal_is_ignored() {
    let (app, tid, _fake) = fixture();
    let mut c = connect(&app, 7);
    wait_until("the subscriber", || {
        app.messaging_hosts().values().next().unwrap().viewers() == 1
    });
    c.send(&MirrorFrame::Seen {
        terminal: id(tid),
        epoch: 1,
    });
    std::thread::sleep(Duration::from_millis(300));
    let host = app.messaging_hosts().values().next().unwrap();
    assert!(host.take_remote_seens().is_empty());
}

#[test]
fn seen_after_leave_is_ignored() {
    let (mut app, tid, fake) = fixture();
    let mut c = watch(&mut app, tid, 7);
    let epoch = report(&mut app, &fake, &mut c, b"]7501;state=done").expect("waiting");
    c.send(&MirrorFrame::Seen {
        terminal: id(tid),
        epoch,
    });
    std::thread::sleep(Duration::from_millis(300));
    let resp = app.handle_ipc_request(IpcRequest::MsgLeave {
        terminal: tid.into_uuid().to_string(),
    });
    assert!(resp.ok, "{resp:?}");

    app.sync_remote_seen();

    assert!(
        app.state().attention.contains_key(&tid),
        "a terminal that left is not acknowledged"
    );
}

#[test]
fn seen_floods_are_capped() {
    let (mut app, tid, _fake) = fixture();
    let mut c = watch(&mut app, tid, 7);
    for epoch in 0..200 {
        c.send(&MirrorFrame::Seen {
            terminal: id(tid),
            epoch,
        });
    }
    std::thread::sleep(Duration::from_millis(500));
    let host = app.messaging_hosts().values().next().unwrap();
    let taken = host.take_remote_seens().len();
    assert!(taken > 0 && taken <= MAX_PENDING_INPUTS, "took {taken}");
}

#[test]
fn a_seen_from_one_viewer_clears_the_wait_for_every_viewer() {
    let (mut app, tid, fake) = fixture();
    let mut first = watch(&mut app, tid, 7);
    let mut second = connect(&app, 8);
    second.send(&MirrorFrame::Wants {
        terminals: vec![id(tid)],
    });
    wait_until("the second subscriber", || {
        app.messaging_hosts().values().next().unwrap().viewers() == 2
    });
    std::thread::sleep(Duration::from_millis(200));
    let epoch = report(&mut app, &fake, &mut first, b"]7501;state=done").expect("waiting");
    // The second viewer sees the same wait before the acknowledgement.
    let mut shown = None;
    while shown.is_none() {
        shown = next_list(&mut second)[0].waiting.as_ref().map(|w| w.epoch);
    }
    assert_eq!(shown, Some(epoch));

    deliver_seen(&mut app, &mut first, tid, epoch);

    assert!(next_list(&mut first)[0].waiting.is_none());
    assert!(next_list(&mut second)[0].waiting.is_none());
}
