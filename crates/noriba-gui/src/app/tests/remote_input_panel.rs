//! v0.5.17 Task 6: the remote reply panel's state on the viewing side - when it
//! opens and closes, how sends are tracked by seq and how results, drops and
//! the 5 s timeout land in `last_result`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_messaging::mirror::{InputAction, InputKey, InputOutcome};

use crate::app::App;
use crate::messaging::mirror_watch::{InboxEvent, PeerKey, RemoteInbox};
use crate::state::ids::TerminalId;
use crate::state::modal::Modal;
use crate::state::remote::LinkState;
use crate::state::remote_input::{REPLY_TIMEOUT, ReplyBlocked, ReplyFailure, ReplyStatus};
use crate::widget_id::WidgetId;

const REMOTE_ID: [u8; 16] = [9; 16];

fn peer() -> PeerKey {
    PeerKey { instance: [7; 16] }
}

/// A test app with a messaging host, one shared remote terminal (active) of a
/// 0.5.17 peer, and the sends recorded (accepted) instead of reaching a host.
fn setup() -> (App, TerminalId, Arc<Mutex<RemoteInbox>>) {
    let mut app = App::new_test_app().unwrap();
    let pid = app.state().active_project.expect("seeded project");
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .passcode = Some("pw".into());
    app.sync_messaging_hosts();
    let rid = app.test_seed_remote_terminal(pid, 80, 24, b"$ ");
    let inbox = app.test_remote_inbox(pid);
    app.test_record_remote_input_sends(true);
    (app, rid, inbox)
}

fn push(inbox: &Arc<Mutex<RemoteInbox>>, event: InboxEvent) {
    inbox.lock().unwrap().events.push(event);
}

fn type_text(app: &mut App, text: &str) {
    app.state_mut().remote_input.as_mut().unwrap().field.text = text.into();
}

fn panel_open(app: &mut App, tid: TerminalId) {
    app.open_remote_input(tid);
    assert!(app.state().remote_input.is_some(), "panel did not open");
}

#[test]
fn the_panel_opens_only_for_a_shared_remote_terminal() {
    let (mut app, rid, _inbox) = setup();
    // A local terminal never opens it.
    // Any id the remote hub does not know is a local terminal.
    app.open_remote_input(TerminalId::new());
    assert!(app.state().remote_input.is_none());
    // A remote terminal that does not share its screen (--no-screen) neither.
    app.state_mut().remote.get_mut(rid).unwrap().shares_screen = false;
    app.open_remote_input(rid);
    assert!(app.state().remote_input.is_none());
    // A shared one does, and the field takes the focus.
    app.state_mut().remote.get_mut(rid).unwrap().shares_screen = true;
    app.open_remote_input(rid);
    let panel = app.state().remote_input.as_ref().expect("opened");
    assert_eq!(panel.tid, rid);
    assert!(panel.field.focused);
    assert_eq!(app.state().focused_widget, WidgetId::RemoteInputField);
    app.close_remote_input();
    assert!(app.state().remote_input.is_none());
    assert_eq!(app.state().focused_widget, WidgetId::MainTerminal);
}

#[test]
fn an_old_or_stale_peer_blocks_sending_and_records_no_send() {
    let (mut app, rid, _inbox) = setup();
    panel_open(&mut app, rid);
    assert_eq!(app.remote_input_blocked(), None);

    app.state_mut()
        .remote
        .peer_mut(&peer())
        .unwrap()
        .app_version = "0.5.16".into();
    assert_eq!(app.remote_input_blocked(), Some(ReplyBlocked::OldPeer));
    type_text(&mut app, "hi");
    app.send_remote_input_key(InputKey::Enter);
    app.send_remote_input_text();
    assert!(app.test_remote_input_sends().is_empty());
    assert_eq!(app.state().remote_input.as_ref().unwrap().field.text, "hi");

    app.state_mut()
        .remote
        .peer_mut(&peer())
        .unwrap()
        .app_version = "0.5.17".into();
    app.state_mut()
        .remote
        .set_peer_link(&peer(), LinkState::Stale);
    assert_eq!(app.remote_input_blocked(), Some(ReplyBlocked::Stale));
    app.send_remote_input_key(InputKey::Enter);
    app.send_remote_input_text();
    assert!(app.test_remote_input_sends().is_empty());
}

#[test]
fn results_are_matched_by_seq() {
    let (mut app, rid, inbox) = setup();
    panel_open(&mut app, rid);
    app.send_remote_input_key(InputKey::Up);
    app.send_remote_input_key(InputKey::Down);
    let sends = app.test_remote_input_sends();
    assert_eq!(sends.len(), 2);
    assert_eq!(sends[0].0, peer());
    assert_eq!(sends[0].2, REMOTE_ID);
    assert_eq!(sends[0].3, InputAction::Key(InputKey::Up));
    assert_eq!((sends[0].1, sends[1].1), (1, 2));

    push(
        &inbox,
        InboxEvent::InputResult {
            peer: peer(),
            seq: 2,
            outcome: InputOutcome::Delivered,
        },
    );
    app.sync_remote_terminals(Instant::now());
    let panel = app.state().remote_input.as_ref().unwrap();
    assert_eq!(panel.last_result, Some(ReplyStatus::Delivered));
    let left: Vec<u64> = panel.in_flight.iter().map(|(s, _)| *s).collect();
    assert_eq!(left, vec![1]);

    push(
        &inbox,
        InboxEvent::InputResult {
            peer: peer(),
            seq: 1,
            outcome: InputOutcome::Refused,
        },
    );
    app.sync_remote_terminals(Instant::now());
    let panel = app.state().remote_input.as_ref().unwrap();
    assert_eq!(
        panel.last_result,
        Some(ReplyStatus::Failed(ReplyFailure::Refused))
    );
    assert!(panel.in_flight.is_empty());
}

#[test]
fn a_reply_with_no_answer_becomes_unknown_after_five_seconds() {
    let (mut app, rid, _inbox) = setup();
    panel_open(&mut app, rid);
    app.send_remote_input_key(InputKey::Up);
    app.send_remote_input_key(InputKey::Down);
    let now = Instant::now();
    app.sync_remote_input_panel(now + REPLY_TIMEOUT - Duration::from_millis(500));
    assert_eq!(
        app.state().remote_input.as_ref().unwrap().in_flight.len(),
        2
    );
    app.sync_remote_input_panel(now + REPLY_TIMEOUT + Duration::from_millis(100));
    let panel = app.state().remote_input.as_ref().unwrap();
    assert_eq!(panel.last_result, Some(ReplyStatus::Unknown));
    assert!(panel.in_flight.is_empty(), "every pending seq times out");
}

#[test]
fn dropped_inputs_are_reported_as_disconnected() {
    let (mut app, rid, inbox) = setup();
    panel_open(&mut app, rid);
    app.send_remote_input_key(InputKey::Up);
    app.send_remote_input_key(InputKey::Down);
    push(
        &inbox,
        InboxEvent::InputDropped {
            peer: peer(),
            seqs: vec![1, 2],
        },
    );
    app.sync_remote_terminals(Instant::now());
    let panel = app.state().remote_input.as_ref().unwrap();
    assert_eq!(
        panel.last_result,
        Some(ReplyStatus::Failed(ReplyFailure::Disconnected))
    );
    assert!(panel.in_flight.is_empty());
}

#[test]
fn the_panel_closes_without_sending_when_its_terminal_goes_away() {
    // Each closing rule from a fresh app with text in the field.
    type Rule = fn(&mut App, TerminalId, &Arc<Mutex<RemoteInbox>>);
    let rules: [(&str, Rule); 5] = [
        ("switch", |app, _, _| {
            app.state_mut().active_terminal = Some(TerminalId::new());
        }),
        ("gone", |_, _, inbox| {
            push(
                inbox,
                InboxEvent::Gone {
                    peer: peer(),
                    terminal: REMOTE_ID,
                },
            );
        }),
        ("forget peer", |_, _, inbox| {
            push(inbox, InboxEvent::PeerGone { peer: peer() });
        }),
        ("not shared", |app, rid, _| {
            app.state_mut().remote.get_mut(rid).unwrap().shares_screen = false;
        }),
        ("modal", |app, _, _| {
            app.push_modal(Modal::new_project());
        }),
    ];
    for (name, rule) in rules {
        let (mut app, rid, inbox) = setup();
        panel_open(&mut app, rid);
        type_text(&mut app, "do not send me");
        rule(&mut app, rid, &inbox);
        app.sync_remote_terminals(Instant::now());
        assert!(app.state().remote_input.is_none(), "{name}: still open");
        assert!(app.test_remote_input_sends().is_empty(), "{name}: sent");
        if name == "modal" {
            // Closing the modal must not hand focus back to the gone field.
            app.close_top_modal_cancel();
            for _ in 0..100 {
                app.drive_modal_animation();
                if app.state().modal_stack.is_empty() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(app.state().modal_stack.is_empty());
            assert_eq!(app.state().focused_widget, WidgetId::MainTerminal);
        }
    }
}

#[test]
fn text_over_the_byte_limit_is_refused_and_kept() {
    let (mut app, rid, _inbox) = setup();
    panel_open(&mut app, rid);
    // 1400 chars = 4200 bytes: under a char limit, over the wire limit.
    let long = "あ".repeat(1400);
    type_text(&mut app, &long);
    app.send_remote_input_text();
    let panel = app.state().remote_input.as_ref().unwrap();
    assert_eq!(panel.field.text, long);
    assert_eq!(
        panel.last_result,
        Some(ReplyStatus::Failed(ReplyFailure::Refused))
    );
    assert!(app.test_remote_input_sends().is_empty());
    // Exactly at the limit still goes (1365 x 3 bytes = 4095).
    type_text(&mut app, &"あ".repeat(1365));
    app.send_remote_input_text();
    assert_eq!(app.test_remote_input_sends().len(), 1);
}

#[test]
fn a_send_after_a_terminal_switch_and_before_phase_a_goes_nowhere() {
    let (mut app, rid, _inbox) = setup();
    panel_open(&mut app, rid);
    type_text(&mut app, "late");
    app.state_mut().active_terminal = Some(TerminalId::new());
    app.send_remote_input_key(InputKey::Enter);
    app.send_remote_input_text();
    assert!(app.test_remote_input_sends().is_empty());
}

#[test]
fn the_panel_does_not_open_under_a_modal_or_for_an_inactive_terminal() {
    let (mut app, rid, _inbox) = setup();
    app.push_modal(Modal::new_project());
    app.open_remote_input(rid);
    assert!(app.state().remote_input.is_none());
    app.pop_modal();
    app.state_mut().active_terminal = Some(TerminalId::new());
    app.open_remote_input(rid);
    assert!(app.state().remote_input.is_none());
}

#[test]
fn a_text_send_clears_the_field_only_when_handed_to_the_connection() {
    let (mut app, rid, _inbox) = setup();
    panel_open(&mut app, rid);
    type_text(&mut app, "yes");
    app.send_remote_input_text();
    let panel = app.state().remote_input.as_ref().unwrap();
    assert!(panel.field.text.is_empty());
    assert_eq!(panel.in_flight.len(), 1);
    assert_eq!(
        app.test_remote_input_sends()[0].3,
        InputAction::Text("yes".into())
    );

    // An empty field sends nothing.
    app.send_remote_input_text();
    assert_eq!(app.test_remote_input_sends().len(), 1);

    // The connection refuses the hand-over: the text stays, the failure shows.
    app.test_record_remote_input_sends(false);
    type_text(&mut app, "no");
    app.send_remote_input_text();
    let panel = app.state().remote_input.as_ref().unwrap();
    assert_eq!(panel.field.text, "no");
    assert_eq!(
        panel.last_result,
        Some(ReplyStatus::Failed(ReplyFailure::NoConnection))
    );
    assert_eq!(panel.in_flight.len(), 1, "a refused send is not pending");
}

#[test]
fn the_header_drops_read_only_for_a_peer_that_takes_replies() {
    let (app, rid, _inbox) = setup();
    let remote = app.state().remote.get(rid).unwrap();
    let now = Instant::now();
    let yes = crate::messaging::remote_status_label(remote, true, now).text;
    let no = crate::messaging::remote_status_label(remote, false, now).text;
    assert!(!yes.contains("読み取り専用"), "{yes}");
    assert!(
        yes.contains("penkichi-2860 · claude (mac) · 最終更新"),
        "{yes}"
    );
    assert!(no.contains("読み取り専用"), "{no}");
}
