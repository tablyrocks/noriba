//! #87 Task 10: what Phase A publishes to a mirror subscriber.

use std::time::{Duration, Instant};

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::mirror::{MirrorFrame, WireRow};
use noriba_viewer::protocol::IpcRequest;

use crate::app::{App, DeadlineKind};
use crate::messaging::mirror_test_client::TestMirrorClient;
use crate::state::ids::TerminalId;

const PASS: &str = "mirror-pass";

/// A test app with one joined terminal (role "dev", sharing its screen).
fn fixture() -> (
    App,
    TerminalId,
    std::sync::Arc<std::sync::Mutex<noriba_pty::FakePty>>,
) {
    let mut app = App::new_test_app().unwrap();
    let pid = app.state().active_project.expect("seeded project");
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .passcode = Some(PASS.into());
    let (tid, fake) = app.test_seed_fake_session();
    let resp = app.handle_ipc_request(IpcRequest::MsgJoin {
        terminal: tid.into_uuid().to_string(),
        role: "dev".into(),
        desc: None,
        auto_enter: true,
        raw: false,
    });
    assert!(resp.ok, "{resp:?}");
    (app, tid, fake)
}

fn connect(app: &App) -> TestMirrorClient {
    let host = app.messaging_hosts().values().next().expect("a host");
    let key = MasterKey::derive(host.project_name(), PASS);
    TestMirrorClient::connect(host.listener_port(), &key, [7; 16])
}

fn wait_for_viewer(app: &App) {
    let host = app.messaging_hosts().values().next().unwrap();
    let end = Instant::now() + Duration::from_secs(3);
    while host.viewers() == 0 {
        assert!(Instant::now() < end, "the subscriber never registered");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn is_terminals(f: &MirrorFrame) -> bool {
    matches!(f, MirrorFrame::Terminals { .. })
}

fn is_screen(f: &MirrorFrame) -> bool {
    matches!(f, MirrorFrame::Screen { .. })
}

fn row_text(row: &WireRow) -> String {
    row.cells.iter().map(|c| c.text.as_str()).collect()
}

#[test]
fn nothing_is_published_without_viewers() {
    let (mut app, tid, _fake) = fixture();
    for _ in 0..5 {
        app.test_pump_all_sessions();
        app.sync_mirror_publish(Instant::now());
    }
    let mut c = connect(&app);
    wait_for_viewer(&app);
    app.sync_mirror_publish(Instant::now());
    app.sync_mirror_publish(Instant::now());

    let first = c.wait_for(Duration::from_secs(3), is_terminals);
    match first {
        Some(MirrorFrame::Terminals { all }) => {
            assert_eq!(all.len(), 1);
            assert_eq!(all[0].id, tid.into_uuid().into_bytes());
            assert_eq!(all[0].role, "dev");
            assert!(all[0].shares_screen);
        }
        other => panic!("expected Terminals, got {other:?}"),
    }
    assert!(
        c.wait_for(Duration::from_millis(500), is_terminals)
            .is_none(),
        "nothing was queued or duplicated"
    );
}

#[test]
fn a_screen_follows_the_session_output_at_most_every_100ms() {
    let (mut app, tid, fake) = fixture();
    let mut c = connect(&app);
    wait_for_viewer(&app);
    c.send(&MirrorFrame::Wants {
        terminals: vec![tid.into_uuid().into_bytes()],
    });
    // Wants is read on the subscriber's thread.
    let host = app.messaging_hosts().values().next().unwrap();
    let end = Instant::now() + Duration::from_secs(3);
    while host.mirror_wants().is_empty() {
        assert!(Instant::now() < end, "the Wants never arrived");
        std::thread::sleep(Duration::from_millis(10));
    }

    let mut deadline_armed = false;
    for i in 0..5 {
        fake.lock()
            .unwrap()
            .push_incoming(format!("line{i}\r\n").as_bytes());
        app.test_pump_all_sessions();
        app.sync_mirror_publish(Instant::now());
        deadline_armed |= app.frame_deadlines.earliest().is_some();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        deadline_armed,
        "a held-back screen arms a {:?} deadline",
        DeadlineKind::Mirror
    );
    // The held-back last state goes out once the interval has passed.
    std::thread::sleep(Duration::from_millis(120));
    app.sync_mirror_publish(Instant::now());

    let mut screens = Vec::new();
    while let Some(f) = c.wait_for(Duration::from_millis(400), is_screen) {
        screens.push(f);
    }
    assert!(
        (1..=3).contains(&screens.len()),
        "a screen every 100 ms at most, got {}",
        screens.len()
    );
    let Some(MirrorFrame::Screen { rows, .. }) = screens.last() else {
        unreachable!()
    };
    assert!(
        rows.iter().any(|(_, r)| row_text(r).contains("line4")),
        "the last bytes are in the last screen"
    );
}

#[test]
fn a_wait_publishes_one_epoch_with_its_text_and_age_changes_do_not_republish() {
    let (mut app, tid, _fake) = fixture();
    let mut c = connect(&app);
    wait_for_viewer(&app);
    app.sync_mirror_publish(Instant::now());
    assert!(c.wait_for(Duration::from_secs(3), is_terminals).is_some());

    app.test_set_waiting(tid, Some("Allow this command?"));
    app.sync_mirror_publish(Instant::now());
    match c.wait_for(Duration::from_secs(3), is_terminals) {
        Some(MirrorFrame::Terminals { all }) => {
            let wait = all[0].waiting.clone().expect("waiting");
            assert_eq!(wait.epoch, 1);
            assert_eq!(wait.text.as_deref(), Some("Allow this command?"));
        }
        other => panic!("expected Terminals, got {other:?}"),
    }

    std::thread::sleep(Duration::from_millis(500));
    app.sync_mirror_publish(Instant::now());
    assert!(
        c.wait_for(Duration::from_millis(500), is_terminals)
            .is_none(),
        "a growing age alone does not republish"
    );
}

#[test]
fn leave_publishes_gone() {
    let (mut app, tid, _fake) = fixture();
    let mut c = connect(&app);
    wait_for_viewer(&app);
    app.sync_mirror_publish(Instant::now());
    assert!(c.wait_for(Duration::from_secs(3), is_terminals).is_some());

    let resp = app.handle_ipc_request(IpcRequest::MsgLeave {
        terminal: tid.into_uuid().to_string(),
    });
    assert!(resp.ok, "{resp:?}");
    let gone = c.wait_for(Duration::from_secs(3), |f| {
        matches!(f, MirrorFrame::Gone { .. })
    });
    match gone {
        Some(MirrorFrame::Gone { terminal }) => assert_eq!(terminal, tid.into_uuid().into_bytes()),
        other => panic!("expected Gone, got {other:?}"),
    }
}
