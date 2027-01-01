//! #87 Task 10: what Phase A publishes to a mirror subscriber.

use crate::state::project::ProjectPasscode;
use std::time::{Duration, Instant};

use noriba_gallery::widgets::WaitKind;
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::mirror::{MirrorFrame, TerminalState, WaitKinds, WireRow, WireWaitKind};
use noriba_viewer::protocol::IpcRequest;

use crate::app::{App, DeadlineKind, MIRROR_MIN_INTERVAL};
use crate::messaging::mirror_test_client::TestMirrorClient;
use crate::state::ids::TerminalId;

const PASS: &str = "mirror-pass";

/// A test app with one joined terminal (role "dev", sharing its screen).
pub(super) fn fixture() -> (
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
    (app, tid, fake)
}

/// A subscriber with nothing read yet: the publisher says its `Hello` and then always one list (what it last
/// held, empty when it was given none).
fn connect_raw(app: &App) -> TestMirrorClient {
    let host = app.messaging_hosts().values().next().expect("a host");
    let key = MasterKey::derive(host.project_name(), PASS);
    TestMirrorClient::connect(host.listener_port(), &key, [7; 16])
}

/// Reads past the list every subscriber is sent on registration, so a test sees what Phase A publishes next.
fn skip_registration_list(c: &mut TestMirrorClient) {
    assert!(
        c.wait_for(Duration::from_secs(3), |f| is_terminals(f)
            || is_terminals_v2(f))
            .is_some(),
        "no list on registration"
    );
}

/// `connect_raw` past the list sent on registration.
fn connect(app: &App) -> TestMirrorClient {
    let mut c = connect_raw(app);
    skip_registration_list(&mut c);
    c
}

/// A subscriber that announces 0.5.25, so it is sent `TerminalsV2` (past the list sent on registration).
pub(super) fn connect_v2(app: &App) -> TestMirrorClient {
    connect_version(app, "0.5.25")
}

/// A subscriber that announces `version`, which must be one that is sent `TerminalsV2`.
pub(super) fn connect_version(app: &App, version: &str) -> TestMirrorClient {
    let host = app.messaging_hosts().values().next().expect("a host");
    let key = MasterKey::derive(host.project_name(), PASS);
    let mut c =
        TestMirrorClient::connect_with_version(host.listener_port(), &key, [7; 16], version);
    skip_registration_list(&mut c);
    c
}

pub(super) fn wait_for_viewer(app: &App) {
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

fn is_terminals_v2(f: &MirrorFrame) -> bool {
    matches!(f, MirrorFrame::TerminalsV2 { .. })
}

fn is_screen(f: &MirrorFrame) -> bool {
    matches!(f, MirrorFrame::Screen { .. })
}

pub(super) fn row_text(row: &WireRow) -> String {
    row.cells.iter().map(|c| c.text.as_str()).collect()
}

#[test]
fn the_first_viewer_is_sent_the_list_once_after_phase_a_ran_with_no_viewers() {
    let (mut app, tid, _fake) = fixture();
    for _ in 0..5 {
        app.test_pump_all_sessions();
        app.sync_mirror_publish(Instant::now());
    }
    let mut c = connect_raw(&app);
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

/// The wait age of the first `Terminals` a fresh connection is sent.
fn first_wait_age(c: &mut TestMirrorClient) -> u64 {
    match c.wait_for(Duration::from_secs(3), is_terminals) {
        Some(MirrorFrame::Terminals { all }) => all[0].waiting.clone().expect("waiting").age_ms,
        other => panic!("expected Terminals, got {other:?}"),
    }
}

#[test]
fn a_viewer_that_registers_after_a_wait_began_is_sent_its_true_age() {
    let (mut app, tid, _fake) = fixture();
    app.test_set_waiting(tid, Some("Allow this command?"));
    // The wait begins while nobody watches: the list is published (age about 0) and kept.
    app.sync_mirror_publish(Instant::now());
    std::thread::sleep(Duration::from_millis(400));
    let mut c = connect_raw(&app);
    wait_for_viewer(&app);
    let age = first_wait_age(&mut c);
    assert!(
        age >= 400,
        "the registration list carries the age at the moment it is sent, got {age} ms"
    );
}

#[test]
fn a_second_viewer_is_sent_the_age_at_its_own_registration() {
    let (mut app, tid, _fake) = fixture();
    let _first = connect(&app);
    wait_for_viewer(&app);
    app.test_set_waiting(tid, Some("Allow this command?"));
    app.sync_mirror_publish(Instant::now());
    std::thread::sleep(Duration::from_millis(400));
    // Another instance joins while the first watches: the cached list is replayed to it.
    let host = app.messaging_hosts().values().next().expect("a host");
    let key = MasterKey::derive(host.project_name(), PASS);
    let mut second = TestMirrorClient::connect(host.listener_port(), &key, [8; 16]);
    let age = first_wait_age(&mut second);
    assert!(
        age >= 400,
        "the replayed list carries the age at the moment it is sent, got {age} ms"
    );
}

#[test]
fn no_screen_reaches_a_viewer_for_output_made_while_nobody_watched() {
    let (mut app, _tid, fake) = fixture();
    for i in 0..3 {
        fake.lock()
            .unwrap()
            .push_incoming(format!("unwatched{i}\n").as_bytes());
        app.test_pump_all_sessions();
        app.sync_mirror_publish(Instant::now());
    }
    let mut c = connect_raw(&app);
    wait_for_viewer(&app);
    app.sync_mirror_publish(Instant::now());
    assert!(
        c.wait_for(Duration::from_millis(700), is_screen).is_none(),
        "a screen was published although the viewer never sent wants"
    );
}

#[test]
fn the_last_list_is_kept_for_a_viewer_that_connects_later() {
    let (mut app, tid, _fake) = fixture();
    // Phase A runs with nobody watching; the publisher still keeps what it was last given.
    for _ in 0..3 {
        app.test_pump_all_sessions();
        app.sync_mirror_publish(Instant::now());
    }
    let mut c = connect_raw(&app);
    wait_for_viewer(&app);
    // No Phase A pass after the connection: the list comes from the publisher itself.
    match c.wait_for(Duration::from_secs(3), is_terminals) {
        Some(MirrorFrame::Terminals { all }) => {
            assert_eq!(all.len(), 1);
            assert_eq!(all[0].id, tid.into_uuid().into_bytes());
        }
        other => panic!("expected the kept list, got {other:?}"),
    }
}

#[test]
fn a_rebuilt_host_is_given_the_list_again() {
    let (mut app, tid, _fake) = fixture();
    let old_instance = app
        .messaging_hosts()
        .values()
        .next()
        .expect("a host")
        .instance();
    app.sync_mirror_publish(Instant::now());
    // A new project name rebuilds the host with its joins: its publisher starts with no list.
    let pid = app.state().active_project.expect("seeded project");
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .name = "renamed-mirror-project".into();
    app.sync_messaging_hosts();
    let host = app.messaging_hosts().values().next().expect("a host");
    assert_eq!(host.project_name(), "renamed-mirror-project");
    assert_ne!(host.instance(), old_instance, "the host was rebuilt");
    app.sync_mirror_publish(Instant::now());
    let mut c = connect_raw(&app);
    wait_for_viewer(&app);
    match c.wait_for(Duration::from_secs(3), is_terminals) {
        Some(MirrorFrame::Terminals { all }) => {
            assert_eq!(all.len(), 1, "the new host's publisher was given the list");
            assert_eq!(all[0].id, tid.into_uuid().into_bytes());
        }
        other => panic!("expected the list, got {other:?}"),
    }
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

    // Virtual time keeps the throttle exact: five pushes 10 ms apart.
    let base = Instant::now();
    for i in 0..5u32 {
        fake.lock().unwrap().push_incoming(
            format!(
                "line{i}
"
            )
            .as_bytes(),
        );
        app.test_pump_all_sessions();
        app.sync_mirror_publish(base + Duration::from_millis(10 * u64::from(i)));
        if i == 0 {
            // Taken off the queue before the next one, so the writer's
            // latest-wins coalescing cannot merge it with the held-back screen.
            assert!(
                c.wait_for(Duration::from_secs(3), is_screen).is_some(),
                "the first push goes out at once"
            );
        }
    }
    let armed = app
        .frame_deadlines
        .deadline_of(DeadlineKind::Mirror)
        .expect("the held-back screens arm the Mirror deadline");
    let want = base + MIRROR_MIN_INTERVAL;
    let off = if armed > want {
        armed - want
    } else {
        want - armed
    };
    assert!(
        off <= Duration::from_millis(20),
        "the deadline is the last send plus 100 ms, off by {off:?}"
    );
    // The held-back last state goes out once the interval has passed.
    app.sync_mirror_publish(base + Duration::from_millis(110));

    let mut screens = Vec::new();
    while let Some(f) = c.wait_for(Duration::from_millis(400), is_screen) {
        screens.push(f);
    }
    assert_eq!(
        screens.len(),
        1,
        "the other four go out as one screen 100 ms later"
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

fn next_terminals(c: &mut TestMirrorClient) -> Vec<noriba_messaging::mirror::TerminalState> {
    match c.wait_for(Duration::from_secs(3), is_terminals) {
        Some(MirrorFrame::Terminals { all }) => all,
        other => panic!("expected Terminals, got {other:?}"),
    }
}

#[test]
fn a_wait_that_ends_publishes_none_and_the_next_wait_has_a_larger_epoch() {
    let (mut app, tid, _fake) = fixture();
    let mut c = connect(&app);
    wait_for_viewer(&app);
    app.sync_mirror_publish(Instant::now());
    assert!(next_terminals(&mut c)[0].waiting.is_none());

    app.test_set_waiting(tid, Some("first"));
    app.sync_mirror_publish(Instant::now());
    let first = next_terminals(&mut c)[0].waiting.clone().expect("waiting");

    app.state_mut().attention.remove(&tid);
    app.sync_mirror_publish(Instant::now());
    assert!(
        next_terminals(&mut c)[0].waiting.is_none(),
        "the end of the wait is published"
    );

    app.test_set_waiting(tid, Some("second"));
    app.sync_mirror_publish(Instant::now());
    let second = next_terminals(&mut c)[0].waiting.clone().expect("waiting");
    assert!(second.epoch > first.epoch, "{first:?} then {second:?}");
    assert_eq!(second.text.as_deref(), Some("second"));
}

#[test]
fn a_terminal_that_does_not_share_its_screen_publishes_a_wait_without_text() {
    let (mut app, tid, _fake) = fixture();
    app.messaging
        .values_mut()
        .next()
        .unwrap()
        .join(tid, "dev", None, true, false, false)
        .unwrap();
    let mut c = connect(&app);
    wait_for_viewer(&app);
    app.test_set_waiting(tid, Some("secret prompt"));
    app.sync_mirror_publish(Instant::now());
    let state = next_terminals(&mut c).remove(0);
    assert!(!state.shares_screen);
    let wait = state.waiting.expect("waiting");
    assert_eq!(wait.text, None);
}

#[test]
fn a_viewer_that_reconnects_mid_wait_sees_the_same_epoch_and_text() {
    let (mut app, tid, _fake) = fixture();
    let mut first = connect(&app);
    wait_for_viewer(&app);
    app.test_set_waiting(tid, Some("Allow this command?"));
    app.sync_mirror_publish(Instant::now());
    let before = next_terminals(&mut first)[0]
        .waiting
        .clone()
        .expect("waiting");
    assert_eq!(before.text.as_deref(), Some("Allow this command?"));

    // The only viewer leaves; Phase A runs with 0 viewers during the wait.
    drop(first);
    let host = app.messaging_hosts().values().next().unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    while host.viewers() != 0 {
        assert!(Instant::now() < end, "the viewer never went away");
        std::thread::sleep(Duration::from_millis(10));
    }
    app.sync_mirror_publish(Instant::now());
    app.sync_mirror_publish(Instant::now());

    let mut second = connect_raw(&app);
    wait_for_viewer(&app);
    app.sync_mirror_publish(Instant::now());
    let after = next_terminals(&mut second)[0]
        .waiting
        .clone()
        .expect("still waiting");
    assert_eq!(
        after.epoch, before.epoch,
        "no new epoch: no second notification"
    );
    assert_eq!(after.text, before.text, "the agent's text is kept");
}

fn next_v2(c: &mut TestMirrorClient) -> (Vec<TerminalState>, WaitKinds) {
    match c.wait_for(Duration::from_secs(3), is_terminals_v2) {
        Some(MirrorFrame::TerminalsV2 { all, kinds }) => (all, kinds),
        other => panic!("expected TerminalsV2, got {other:?}"),
    }
}

#[test]
fn a_kind_change_republishes_with_the_same_epoch() {
    let (mut app, tid, _fake) = fixture();
    let mut c = connect_v2(&app);
    wait_for_viewer(&app);
    app.sync_mirror_publish(Instant::now());
    let _ = next_v2(&mut c);
    let id = tid.into_uuid().into_bytes();

    app.test_set_waiting_osc7501(tid, WaitKind::Permission, Some("Allow Bash?"));
    app.sync_mirror_publish(Instant::now());
    let (all, kinds) = next_v2(&mut c);
    assert_eq!(all[0].waiting.as_ref().unwrap().epoch, 1);
    assert_eq!(kinds, vec![(id, WireWaitKind::Permission)]);

    app.test_set_waiting_osc7501(tid, WaitKind::Done, None);
    app.sync_mirror_publish(Instant::now());
    let (all, kinds) = next_v2(&mut c);
    assert_eq!(
        all[0].waiting.as_ref().unwrap().epoch,
        1,
        "a kind change is not a new wait"
    );
    assert_eq!(kinds, vec![(id, WireWaitKind::Done)]);

    std::thread::sleep(Duration::from_millis(300));
    app.sync_mirror_publish(Instant::now());
    assert!(
        c.wait_for(Duration::from_millis(500), is_terminals_v2)
            .is_none(),
        "age alone does not republish"
    );
}

#[test]
fn a_kind_change_without_a_new_text_publishes_no_text() {
    let (mut app, tid, fake) = fixture();
    app.set_window_active_for_test(false);
    let mut c = connect_v2(&app);
    wait_for_viewer(&app);
    app.sync_mirror_publish(Instant::now());
    let _ = next_v2(&mut c);
    let id = tid.into_uuid().into_bytes();

    fake.lock()
        .unwrap()
        .push_incoming(b"]7501;state=blocked:kind=permission:msg=QWxsb3cgQmFzaD8=");
    app.test_pump_all_sessions();
    app.test_run_notification_syncs();
    app.sync_mirror_publish(Instant::now());
    let (all, kinds) = next_v2(&mut c);
    assert_eq!(kinds, vec![(id, WireWaitKind::Permission)]);
    let w = all[0].waiting.clone().expect("waiting");
    assert_eq!(w.text.as_deref(), Some("Allow Bash?"));

    fake.lock().unwrap().push_incoming(b"]7501;state=done");
    app.test_pump_all_sessions();
    app.test_run_notification_syncs();
    app.sync_mirror_publish(Instant::now());
    let (all, kinds) = next_v2(&mut c);
    assert_eq!(kinds, vec![(id, WireWaitKind::Done)]);
    let w2 = all[0].waiting.clone().expect("still waiting");
    assert_eq!(w2.epoch, w.epoch, "a kind change is not a new wait");
    assert_eq!(w2.text, None, "the old kind's text is not carried over");

    // A viewer that connects later gets the replay without the stale text.
    let host = app.messaging_hosts().values().next().expect("a host");
    let key = MasterKey::derive(host.project_name(), PASS);
    let mut late =
        TestMirrorClient::connect_with_version(host.listener_port(), &key, [8; 16], "0.5.25");
    let end = Instant::now() + Duration::from_secs(3);
    while app.messaging_hosts().values().next().unwrap().viewers() < 2 {
        assert!(
            Instant::now() < end,
            "the second subscriber never registered"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    app.sync_mirror_publish(Instant::now());
    let (all, kinds) = next_v2(&mut late);
    assert_eq!(kinds, vec![(id, WireWaitKind::Done)]);
    assert_eq!(all[0].waiting.as_ref().unwrap().text, None);
}

#[test]
fn a_text_change_in_the_same_epoch_republishes_the_latest_text() {
    let (mut app, tid, _fake) = fixture();
    let mut c = connect_v2(&app);
    wait_for_viewer(&app);
    app.sync_mirror_publish(Instant::now());
    let _ = next_v2(&mut c);
    let id = tid.into_uuid().into_bytes();

    app.test_set_waiting_osc7501(tid, WaitKind::Permission, Some("Allow Bash?"));
    app.sync_mirror_publish(Instant::now());
    let (all, _) = next_v2(&mut c);
    assert_eq!(
        all[0].waiting.as_ref().unwrap().text.as_deref(),
        Some("Allow Bash?")
    );

    // Same kind, new text: the epoch stays 1 and the new text goes out.
    app.test_set_waiting_osc7501(tid, WaitKind::Permission, Some("Allow Edit?"));
    app.sync_mirror_publish(Instant::now());
    let (all, kinds) = next_v2(&mut c);
    let wait = all[0].waiting.as_ref().unwrap();
    assert_eq!(wait.epoch, 1);
    assert_eq!(wait.text.as_deref(), Some("Allow Edit?"));
    assert_eq!(kinds, vec![(id, WireWaitKind::Permission)]);
}

#[test]
fn a_legacy_wait_has_no_kind_on_the_wire() {
    let (mut app, tid, _fake) = fixture();
    let mut c = connect_v2(&app);
    wait_for_viewer(&app);
    app.sync_mirror_publish(Instant::now());
    let _ = next_v2(&mut c);

    // A notification wait (source Notification) is not an OSC 7501 wait.
    app.test_set_waiting(tid, Some("x"));
    app.sync_mirror_publish(Instant::now());
    let (all, kinds) = next_v2(&mut c);
    assert!(all[0].waiting.is_some());
    assert!(kinds.is_empty(), "{kinds:?}");
}

#[test]
fn a_no_screen_terminal_publishes_its_kind_but_no_text() {
    let (mut app, tid, _fake) = fixture();
    app.messaging
        .values_mut()
        .next()
        .unwrap()
        .join(tid, "dev", None, true, false, false)
        .unwrap();
    let mut c = connect_v2(&app);
    wait_for_viewer(&app);
    let id = tid.into_uuid().into_bytes();

    app.test_set_waiting_osc7501(tid, WaitKind::Question, Some("secret"));
    app.sync_mirror_publish(Instant::now());
    let (all, kinds) = next_v2(&mut c);
    assert!(!all[0].shares_screen);
    assert_eq!(kinds, vec![(id, WireWaitKind::Question)]);
    assert_eq!(all[0].waiting.as_ref().unwrap().text, None);
}

/// #154: a minimized window gets no `WM_PAINT`, so a due publish deadline wakes Phase A
/// instead (and is disarmed: Phase A re-arms it while the throttle still holds a screen back).
#[cfg(target_os = "windows")]
#[test]
fn a_due_publish_deadline_wakes_a_minimized_window() {
    let (mut app, _tid, _fake) = fixture();
    app.state_mut().window_state.minimized = true;
    let now = Instant::now();
    let past = now.checked_sub(Duration::from_secs(1)).expect("clock");
    app.frame_deadlines.arm(DeadlineKind::Mirror, past, now);
    let (full_before, _) = app.window().test_invalidation_counts();

    crate::app::InputRouter::new().on_deadline(&mut app);

    let (full_after, _) = app.window().test_invalidation_counts();
    assert_eq!(full_after, full_before + 1, "one wake-up was requested");
    assert_eq!(
        app.frame_deadlines.deadline_of(DeadlineKind::Mirror),
        None,
        "the hidden wake-up took the deadline"
    );
}

/// #154: a visible window still paints for a due publish deadline; Phase B clears it.
#[cfg(target_os = "windows")]
#[test]
fn a_due_publish_deadline_on_a_visible_window_still_paints() {
    let (mut app, _tid, _fake) = fixture();
    let now = Instant::now();
    let past = now.checked_sub(Duration::from_secs(1)).expect("clock");
    app.frame_deadlines.arm(DeadlineKind::Mirror, past, now);
    let (full_before, _) = app.window().test_invalidation_counts();

    crate::app::InputRouter::new().on_deadline(&mut app);

    let (full_after, _) = app.window().test_invalidation_counts();
    assert_eq!(full_after, full_before + 1);
    assert!(
        app.frame_deadlines
            .deadline_of(DeadlineKind::Mirror)
            .is_some()
    );
}

/// #154 review: on a minimized window a stale deadline of another kind fires the
/// wake-up first; the publish deadline that is not due yet must still be asked for.
#[cfg(target_os = "windows")]
#[test]
fn a_pending_publish_deadline_is_asked_for_behind_a_stale_one_while_minimized() {
    let (mut app, _tid, _fake) = fixture();
    app.state_mut().window_state.minimized = true;
    let now = Instant::now();
    let past = now.checked_sub(Duration::from_secs(1)).expect("clock");
    let later = now + Duration::from_secs(30);
    app.frame_deadlines
        .arm(DeadlineKind::PreviewRefresh, past, now);
    app.frame_deadlines.arm(DeadlineKind::Mirror, later, now);
    assert!(
        app.window()
            .test_pending_frame_at()
            .is_none_or(|at| at > later),
        "precondition: nothing earlier is pending"
    );

    crate::app::InputRouter::new().on_deadline(&mut app);

    assert_eq!(app.window().test_pending_frame_at(), Some(later));
}

/// #288: a minimized window gets no `WM_PAINT`, so a due delivery deadline wakes Phase A through
/// `on_deadline` (one wake-up requested) and is disarmed; Phase A re-arms it for the next step.
#[cfg(target_os = "windows")]
#[test]
fn a_due_delivery_deadline_wakes_a_minimized_window() {
    let (mut app, _tid, _fake) = fixture();
    app.state_mut().window_state.minimized = true;
    let now = Instant::now();
    let past = now.checked_sub(Duration::from_secs(1)).expect("clock");
    app.frame_deadlines.arm(DeadlineKind::Delivery, past, now);
    let (full_before, _) = app.window().test_invalidation_counts();

    crate::app::InputRouter::new().on_deadline(&mut app);

    let (full_after, _) = app.window().test_invalidation_counts();
    assert_eq!(full_after, full_before + 1, "one wake-up was requested");
    assert_eq!(
        app.frame_deadlines.deadline_of(DeadlineKind::Delivery),
        None,
        "the hidden wake-up took the deadline"
    );
}

/// #288: on a minimized window a stale deadline of another kind fires the wake-up first; the
/// delivery deadline that is not due yet must still be asked for, or a held paste or Enter is lost.
#[cfg(target_os = "windows")]
#[test]
fn a_pending_delivery_deadline_is_asked_for_behind_a_stale_one_while_minimized() {
    let (mut app, _tid, _fake) = fixture();
    app.state_mut().window_state.minimized = true;
    let now = Instant::now();
    let past = now.checked_sub(Duration::from_secs(1)).expect("clock");
    let later = now + Duration::from_secs(30);
    app.frame_deadlines
        .arm(DeadlineKind::PreviewRefresh, past, now);
    app.frame_deadlines.arm(DeadlineKind::Delivery, later, now);
    assert!(
        app.window()
            .test_pending_frame_at()
            .is_none_or(|at| at > later),
        "precondition: nothing earlier is pending"
    );

    crate::app::InputRouter::new().on_deadline(&mut app);

    assert_eq!(app.window().test_pending_frame_at(), Some(later));
}

/// #288: a due delivery deadline is served by Phase A on a hidden window, like the publish one.
#[test]
fn a_due_delivery_deadline_wakes_phase_a_on_a_hidden_window() {
    let (mut app, _tid, _fake) = fixture();
    let now = Instant::now();
    let past = now.checked_sub(Duration::from_secs(1)).expect("clock");
    app.frame_deadlines.arm(DeadlineKind::Delivery, past, now);

    assert!(app.wake_hidden_for_phase_a_deadlines(now));

    assert_eq!(
        app.frame_deadlines.deadline_of(DeadlineKind::Delivery),
        None,
        "the hidden wake-up took the deadline"
    );
}

/// #288: a delivery deadline not due yet is kept and nothing is woken.
#[test]
fn a_pending_delivery_deadline_is_kept_on_a_hidden_window() {
    let (mut app, _tid, _fake) = fixture();
    let now = Instant::now();
    let later = now + Duration::from_secs(30);
    app.frame_deadlines.arm(DeadlineKind::Delivery, later, now);

    assert!(!app.wake_hidden_for_phase_a_deadlines(now));

    assert_eq!(
        app.frame_deadlines.deadline_of(DeadlineKind::Delivery),
        Some(later)
    );
}

/// #288: a due delivery deadline leaves a pending publish deadline and tray age alone.
#[test]
fn a_due_delivery_deadline_does_not_disturb_mirror_or_status_item_age() {
    let (mut app, _tid, _fake) = fixture();
    let now = Instant::now();
    let past = now.checked_sub(Duration::from_secs(1)).expect("clock");
    let later = now + Duration::from_secs(30);
    app.frame_deadlines.arm(DeadlineKind::Delivery, past, now);
    app.frame_deadlines.arm(DeadlineKind::Mirror, later, now);
    app.frame_deadlines
        .arm(DeadlineKind::StatusItemAge, later, now);

    assert!(app.wake_hidden_for_phase_a_deadlines(now));

    assert_eq!(
        app.frame_deadlines.deadline_of(DeadlineKind::Delivery),
        None
    );
    assert_eq!(
        app.frame_deadlines.deadline_of(DeadlineKind::Mirror),
        Some(later)
    );
    assert_eq!(
        app.frame_deadlines.deadline_of(DeadlineKind::StatusItemAge),
        Some(later)
    );
}

#[test]
fn snapshot_of_scrolled_session_delivers_visible_rows_and_hidden_cursor() {
    let (mut app, tid, fake) = fixture();
    for i in 0..50 {
        fake.lock()
            .unwrap()
            .push_incoming(format!("line {i:02}\r\n").as_bytes());
    }
    app.test_pump_all_sessions();

    let session = app.sessions.get_mut(&tid).unwrap();
    let id = tid.into_uuid().into_bytes();

    let snap_text = |rows: &[noriba_terminal::Row]| -> Vec<String> {
        rows.iter()
            .map(|r| r.cells.iter().map(|c| c.ch).collect())
            .collect()
    };

    let live_snap = crate::app::snapshot_of(session, id);
    assert!(!session.is_scrolled());
    assert!(live_snap.cursor.visible);
    let live_text = snap_text(&live_snap.rows);
    assert!(live_text.iter().any(|line| line.contains("line 49")));

    session.scroll_by(10);
    assert!(session.is_scrolled());
    let scrolled_snap = crate::app::snapshot_of(session, id);
    assert!(
        !scrolled_snap.cursor.visible,
        "cursor should be hidden when scrolled"
    );
    let scrolled_text = snap_text(&scrolled_snap.rows);
    assert_ne!(live_text, scrolled_text);
    assert!(!scrolled_text.iter().any(|line| line.contains("line 49")));

    session.scroll_by(-10);
    assert!(!session.is_scrolled());
    let back_to_live_snap = crate::app::snapshot_of(session, id);
    assert!(
        back_to_live_snap.cursor.visible,
        "cursor should be visible when back to live"
    );
    let back_to_live_text = snap_text(&back_to_live_snap.rows);
    assert_eq!(live_text, back_to_live_text);
}
