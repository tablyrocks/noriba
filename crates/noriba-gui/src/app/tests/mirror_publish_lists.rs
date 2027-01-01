//! #474: the sidebar lists Phase A hands to the mirror publisher.

use std::time::{Duration, Instant};

use noriba_messaging::mirror::{MirrorFrame, TerminalUuid, WireList};
use noriba_viewer::list::{ListOpen, ListRow};
use noriba_viewer::protocol::IpcRequest;

use super::mirror_publish::{connect_version, fixture, wait_for_viewer};
use crate::app::App;
use crate::messaging::mirror_test_client::TestMirrorClient;
use crate::state::ids::TerminalId;
use crate::viewer::ipc::PendingRequest;

const SOON: Duration = Duration::from_secs(3);
const INSERT: &str = "gh issue view 474";
const URL: &str = "https://example.com/private/474";

/// A row whose inserted text and target both differ from what it shows.
fn row(label: &str) -> ListRow {
    ListRow {
        label: label.into(),
        insert: INSERT.into(),
        open: Some(ListOpen::Url { url: URL.into() }),
    }
}

fn wire(label: &str) -> WireList {
    WireList {
        title: Some("Issues".into()),
        labels: vec![label.into()],
    }
}

fn set_list(app: &mut App, tid: TerminalId, label: &str) {
    app.state_mut()
        .lists
        .replace(tid, Some("Issues".into()), vec![row(label)], false);
}

fn uuid(tid: TerminalId) -> TerminalUuid {
    tid.into_uuid().into_bytes()
}

fn handed_rev(app: &App, tid: TerminalId) -> Option<u64> {
    let host = app.messaging_hosts().values().next().expect("a host");
    host.mirror_list_rev(uuid(tid))
}

/// A subscriber that understands `List` and wants `tid`.
fn viewer(app: &App, tid: TerminalId) -> TestMirrorClient {
    let mut c = connect_version(app, "1.2.0");
    wait_for_viewer(app);
    c.send(&MirrorFrame::Wants {
        terminals: vec![uuid(tid)],
    });
    c
}

fn next_list(c: &mut TestMirrorClient) -> MirrorFrame {
    c.wait_for(SOON, |f| matches!(f, MirrorFrame::List { .. }))
        .expect("a List frame")
}

fn assert_list(f: &MirrorFrame, tid: TerminalId, expected: Option<WireList>) {
    match f {
        MirrorFrame::List { terminal, list } => {
            assert_eq!(*terminal, uuid(tid));
            assert_eq!(*list, expected);
        }
        other => panic!("expected List, got {other:?}"),
    }
}

/// Publishes a new wait and returns every frame up to the terminal list that says so.
fn frames_to_a_new_wait(
    app: &mut App,
    tid: TerminalId,
    c: &mut TestMirrorClient,
) -> Vec<MirrorFrame> {
    app.test_set_waiting(tid, Some("marker"));
    app.sync_mirror_publish(Instant::now());
    frames_to_wait(c, true)
}

/// Every frame up to the first terminal list whose wait state is `waiting`.
fn frames_to_wait(c: &mut TestMirrorClient, waiting: bool) -> Vec<MirrorFrame> {
    let end = Instant::now() + SOON;
    let mut frames = Vec::new();
    loop {
        let left = end.saturating_duration_since(Instant::now());
        let f = c.recv_timeout(left).expect("the terminal list");
        let done = matches!(
            &f,
            MirrorFrame::TerminalsV2 { all, .. } if all.iter().any(|t| t.waiting.is_some() == waiting)
        );
        frames.push(f);
        if done {
            return frames;
        }
    }
}

fn has_list(frames: &[MirrorFrame]) -> bool {
    frames.iter().any(|f| matches!(f, MirrorFrame::List { .. }))
}

#[test]
fn a_list_set_on_a_sharing_terminal_reaches_a_viewer() {
    let (mut app, tid, _fake) = fixture();
    let mut c = viewer(&app, tid);
    app.sync_mirror_publish(Instant::now());
    // The list a newly wanted terminal is sent: none yet.
    assert_list(&next_list(&mut c), tid, None);

    set_list(&mut app, tid, "#474 remote list");
    app.sync_mirror_publish(Instant::now());
    let f = next_list(&mut c);
    assert_list(&f, tid, Some(wire("#474 remote list")));
    let text = format!("{f:?}");
    assert!(text.contains("#474 remote list"), "{text}");
    assert!(!text.contains(INSERT), "{text}");
    assert!(!text.contains(URL), "{text}");
}

#[test]
fn a_cleared_list_reaches_the_viewer_as_none() {
    let (mut app, tid, _fake) = fixture();
    set_list(&mut app, tid, "a");
    let mut c = viewer(&app, tid);
    app.sync_mirror_publish(Instant::now());
    assert_list(&next_list(&mut c), tid, Some(wire("a")));

    let resp = app.handle_ipc_request(IpcRequest::ListClear {
        terminal: tid.into_uuid().to_string(),
    });
    assert!(resp.ok, "{resp:?}");
    app.sync_mirror_publish(Instant::now());
    assert_list(&next_list(&mut c), tid, None);
    assert_eq!(handed_rev(&app, tid), None);
}

#[test]
fn a_list_is_handed_over_once_not_every_frame() {
    let (mut app, tid, _fake) = fixture();
    let mut c = viewer(&app, tid);
    app.sync_mirror_publish(Instant::now());
    assert_list(&next_list(&mut c), tid, None);

    set_list(&mut app, tid, "a");
    app.sync_mirror_publish(Instant::now());
    app.sync_mirror_publish(Instant::now());
    assert_list(&next_list(&mut c), tid, Some(wire("a")));
    // A later frame arrives with no second List before it.
    let frames = frames_to_a_new_wait(&mut app, tid, &mut c);
    assert!(!has_list(&frames), "{frames:?}");
    // The writer's turn after that frame is over once the next one arrives.
    app.state_mut().attention.remove(&tid);
    app.sync_mirror_publish(Instant::now());
    let frames = frames_to_wait(&mut c, false);
    assert!(!has_list(&frames), "{frames:?}");
}

#[test]
fn a_no_screen_terminal_hands_no_list_over() {
    let (mut app, tid, _fake) = fixture();
    join(&mut app, tid, false);
    set_list(&mut app, tid, "private");
    let mut c = viewer(&app, tid);
    app.sync_mirror_publish(Instant::now());
    assert_eq!(handed_rev(&app, tid), None);

    let mut frames = frames_to_wait(&mut c, false);
    frames.extend(frames_to_a_new_wait(&mut app, tid, &mut c));
    app.state_mut().attention.remove(&tid);
    app.sync_mirror_publish(Instant::now());
    frames.extend(frames_to_wait(&mut c, false));
    assert!(!has_list(&frames), "{frames:?}");
}

#[test]
fn a_rejoin_with_the_screen_hands_the_list_over() {
    let (mut app, tid, _fake) = fixture();
    join(&mut app, tid, false);
    set_list(&mut app, tid, "a");
    app.sync_mirror_publish(Instant::now());
    assert_eq!(handed_rev(&app, tid), None);

    join(&mut app, tid, true);
    app.sync_mirror_publish(Instant::now());
    assert_eq!(
        handed_rev(&app, tid),
        app.state().lists.get(tid).map(|l| l.rev)
    );
}

fn join(app: &mut App, tid: TerminalId, share_screen: bool) {
    let resp = app.handle_ipc_request(IpcRequest::MsgJoin {
        terminal: tid.into_uuid().to_string(),
        role: "dev".into(),
        desc: None,
        auto_enter: true,
        raw: false,
        share_screen,
    });
    assert!(resp.ok, "{resp:?}");
}

#[test]
fn a_list_set_with_no_viewer_is_there_for_the_first_viewer() {
    let (mut app, tid, _fake) = fixture();
    set_list(&mut app, tid, "early");
    app.sync_mirror_publish(Instant::now());
    // No Phase A pass after the connection: the list comes from the publisher itself.
    let mut c = viewer(&app, tid);
    assert_list(&next_list(&mut c), tid, Some(wire("early")));
}

#[test]
fn a_hidden_window_still_publishes_a_list() {
    let (mut app, tid, _fake) = fixture();
    let mut c = viewer(&app, tid);
    app.sync_mirror_publish(Instant::now());
    assert_list(&next_list(&mut c), tid, None);
    app.set_window_minimized(true);

    let (request, answer) = PendingRequest::pair(IpcRequest::ListSet {
        terminal: tid.into_uuid().to_string(),
        title: Some("Issues".into()),
        rows: vec![row("while hidden")],
        display_only: false,
    });
    app.test_phase_a_request(request);
    assert!(answer.try_recv().expect("answered").ok);
    app.render().expect("render");
    assert_list(&next_list(&mut c), tid, Some(wire("while hidden")));
}
