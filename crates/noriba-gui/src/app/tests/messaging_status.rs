//! The diagnostic lines of `msg status` (spec 5.3 / 5.4 / 5.7, N4) as `noriba-cli msg status` gets them: the
//! incoming messages the host dropped, the reports discarded for a stale epoch and the route refusals, each line
//! only when it has something to say. The lines themselves are unit tested in `messaging/status_view`.

use std::net::{Ipv4Addr, SocketAddrV4};

use noriba_messaging::route::RouteError;
use noriba_viewer::protocol::IpcRequest;

use crate::app::App;
use crate::messaging::{INCOMING_QUEUE_CAP, IncomingMessage};
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::project::ProjectPasscode;

fn app_with_joined_terminal() -> (App, ProjectId, TerminalId) {
    let mut app = App::new_test_app().unwrap();
    let pid = app.state().active_project.expect("seeded project");
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .passcode = ProjectPasscode::set_in_store("status-pass");
    let tid = app.test_seed_active_terminal();
    let resp = app.handle_ipc_request(IpcRequest::MsgJoin {
        terminal: tid.into_uuid().to_string(),
        role: "dev".into(),
        desc: None,
        auto_enter: false,
        raw: true,
        share_screen: false,
    });
    assert!(resp.ok, "{resp:?}");
    (app, pid, tid)
}

fn status(app: &mut App, tid: TerminalId) -> String {
    app.handle_ipc_request(IpcRequest::MsgStatus {
        terminal: tid.into_uuid().to_string(),
    })
    .data
    .unwrap_or_default()
}

fn msg() -> IncomingMessage {
    IncomingMessage {
        target_id: None,
        target_role: None,
        content: "x".into(),
        no_enter: false,
        sender_host: "H".into(),
        sender_term: None,
        sender_role: None,
        epoch: 0,
    }
}

fn addr(last: u8) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, last), 7000)
}

#[test]
fn a_quiet_host_answers_status_exactly_as_before() {
    let (mut app, _, tid) = app_with_joined_terminal();
    assert_eq!(
        status(&mut app, tid),
        "Joined: true\nRole: dev\nAuto-Enter: OFF\nSender-Header: OFF\nScreen: off\nViewers: 0"
    );
    // A terminal that never joined gets its two lines and nothing else.
    let (mut app, _, _) = app_with_joined_terminal();
    let other = app.test_seed_active_terminal();
    assert_eq!(status(&mut app, other), "Joined: false\nRole: none");
}

#[test]
fn status_shows_the_dropped_incoming_count() {
    let (mut app, pid, tid) = app_with_joined_terminal();
    let host = &app.messaging_hosts()[&pid];
    for _ in 0..INCOMING_QUEUE_CAP {
        assert!(host.enqueue_local(msg()));
    }
    assert!(!host.enqueue_local(msg()) && !host.enqueue_local(msg()));
    let text = status(&mut app, tid);
    assert!(text.ends_with("\nIncoming-Dropped: 2"), "{text}");
}

#[test]
fn status_shows_the_epoch_discard_count() {
    let (mut app, pid, tid) = app_with_joined_terminal();
    app.messaging_hosts()[&pid].guard().add_epoch_discards(3);
    let text = status(&mut app, tid);
    assert!(text.ends_with("\nEpoch-Discards: 3"), "{text}");
}

#[test]
fn status_gives_a_leaving_route_and_an_unreadable_interface_list_different_lines() {
    let (mut app, pid, tid) = app_with_joined_terminal();
    let guard = app.messaging_hosts()[&pid].guard();
    let epoch = guard.epoch();
    guard.record_route_refusal(epoch, addr(5), RouteError::LeavesLan);
    guard.record_route_refusal(epoch, addr(6), RouteError::InterfacesUnavailable);
    let text = status(&mut app, tid);
    assert!(
        text.contains("\nRoute-Refused: 192.168.1.5:7000 (route leaves the LAN)"),
        "{text}"
    );
    assert!(
        text.contains("\nRoute-Refused: 192.168.1.6:7000 (network interface list unavailable)"),
        "{text}"
    );
}

#[test]
fn a_terminal_that_never_joined_still_sees_the_diagnostics() {
    let (mut app, pid, _) = app_with_joined_terminal();
    let other = app.test_seed_active_terminal();
    app.messaging_hosts()[&pid].guard().add_epoch_discards(1);
    let text = status(&mut app, other);
    assert_eq!(text, "Joined: false\nRole: none\nEpoch-Discards: 1");
}
