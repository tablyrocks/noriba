//! v0.5.17 Task 6: the remote reply panel's state on the viewing side - when it
//! opens and closes, how sends are tracked by seq and how results, drops and
//! the 5 s timeout land in `last_result`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_messaging::mirror::{InputAction, InputKey, InputOutcome};

use noriba_gallery::primitives::Rect;
use noriba_gallery::widgets::{HeaderAction, MainTerminalContainer};

use crate::app::{App, CursorShape, InputHost, InputRouter};
use crate::messaging::mirror_watch::{InboxEvent, PeerKey, RemoteInbox};
use crate::shortcut::ShortcutScheme;
use crate::state::ids::TerminalId;
use crate::state::modal::Modal;
use crate::state::remote::LinkState;
use crate::state::remote_input::{REPLY_TIMEOUT, ReplyBlocked, ReplyFailure, ReplyStatus};
use crate::widget_id::WidgetId;
use crate::widget_tree::WidgetNode;
use crate::widget_tree::node::RemoteInputPanelView;
use crate::window::MouseButton;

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
        Some(ReplyStatus::Failed(ReplyFailure::TooLong))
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

// --- Task 7: the header's reply button, the floating panel and its clicks ---

struct QuietHost;

impl InputHost for QuietHost {
    fn set_cursor(&mut self, _shape: CursorShape) {}
    fn double_click_interval(&self) -> Duration {
        Duration::from_millis(500)
    }
    fn double_click_slop(&self) -> (i32, i32) {
        (4, 4)
    }
    fn live_modifiers(&self) -> u32 {
        0
    }
    fn arm_sync_watchdog(&mut self) {}
    fn cancel_sync_watchdog(&mut self) {}
}

/// The main terminal card's rect of the last frame.
fn main_rect(app: &App) -> Rect {
    app.last_tree
        .as_ref()
        .and_then(|t| {
            t.nodes.iter().find_map(|n| match n {
                WidgetNode::MainTerminalContainer { rect, .. } => Some(*rect),
                _ => None,
            })
        })
        .expect("a main terminal container")
}

fn centre(r: Rect) -> (f32, f32) {
    (r.x + r.width / 2.0, r.y + r.height / 2.0)
}

/// Where the header's reply button sits on the last frame (DIP).
fn reply_button_centre(app: &App) -> (f32, f32) {
    let c = MainTerminalContainer::new(main_rect(app), "").with_header_action(HeaderAction::Reply);
    centre(c.reply_button().rect)
}

/// A left click at `(x, y)` DIP through the router, as the platform sends it.
fn click(app: &mut App, (x, y): (f32, f32)) {
    let s = app.present_scale();
    let (px, py) = ((x * s) as i32, (y * s) as i32);
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    r.on_mouse_down(app, &mut QuietHost, MouseButton::Left, px, py, 0);
    r.on_mouse_up(app, &mut QuietHost, MouseButton::Left, px, py);
}

/// The centre (DIP) of the hit rect of `id` on the last frame.
fn hit_centre(app: &App, id: &WidgetId) -> (f32, f32) {
    let (l, t, r, b) = app
        .test_widget_rect_px(id)
        .unwrap_or_else(|| panic!("{id:?} not drawn"));
    let s = app.present_scale();
    ((l + r) as f32 / 2.0 / s, (t + b) as f32 / 2.0 / s)
}

/// The panel node of the last frame.
fn panel_view(app: &App) -> RemoteInputPanelView {
    app.last_tree
        .as_ref()
        .and_then(|t| {
            t.nodes.iter().find_map(|n| match n {
                WidgetNode::RemoteInputPanel { view } => Some((**view).clone()),
                _ => None,
            })
        })
        .expect("a panel node")
}

#[test]
fn the_reply_button_shows_only_for_a_shared_remote_terminal() {
    let (mut app, rid, _inbox) = setup();
    app.render().unwrap();
    let at = reply_button_centre(&app);
    assert_eq!(
        app.hit_test_at(at.0, at.1),
        Some(WidgetId::RemoteInputButton(rid))
    );

    // --no-screen: no button at all.
    app.state_mut().remote.get_mut(rid).unwrap().shares_screen = false;
    app.render().unwrap();
    assert_eq!(app.hit_test_at(at.0, at.1), None);

    // A local terminal keeps its close button there.
    let mut app = App::new_test_app().unwrap();
    let _ = app.test_seed_fake_session();
    app.render().unwrap();
    let close = MainTerminalContainer::new(main_rect(&app), "")
        .close_button()
        .rect;
    let (x, y) = centre(close);
    assert_eq!(app.hit_test_at(x, y), Some(WidgetId::MainTerminalClose));
}

#[test]
fn clicking_the_button_opens_the_panel_and_focuses_the_field() {
    let (mut app, rid, _inbox) = setup();
    app.render().unwrap();
    let at = reply_button_centre(&app);
    click(&mut app, at);
    let panel = app.state().remote_input.as_ref().expect("panel opened");
    assert_eq!(panel.tid, rid);
    assert_eq!(app.state().focused_widget, WidgetId::RemoteInputField);

    // The frame lays the field out where its hit rect is.
    app.render().unwrap();
    let field = app.state().remote_input.as_ref().unwrap().field.rect;
    assert!(field.width > 0.0 && field.height > 0.0, "{field:?}");
    assert_eq!(field, panel_view(&app).layout.field);
    let (x, y) = centre(field);
    assert_eq!(app.hit_test_at(x, y), Some(WidgetId::RemoteInputField));

    // The button again closes it.
    click(&mut app, at);
    assert!(app.state().remote_input.is_none());
}

#[test]
fn clicking_a_key_button_sends_that_key() {
    let (mut app, rid, _inbox) = setup();
    panel_open(&mut app, rid);
    app.render().unwrap();
    let at = hit_centre(&app, &WidgetId::RemoteInputKey(InputKey::Down));
    click(&mut app, at);
    let sent: Vec<InputAction> = app
        .test_remote_input_sends()
        .into_iter()
        .map(|s| s.3)
        .collect();
    assert_eq!(sent, vec![InputAction::Key(InputKey::Down)]);

    // The send button sends the text of the field; the panel stays open.
    type_text(&mut app, "push");
    let at = hit_centre(&app, &WidgetId::RemoteInputSend);
    click(&mut app, at);
    assert_eq!(
        app.test_remote_input_sends().last().map(|s| s.3.clone()),
        Some(InputAction::Text("push".into()))
    );
    assert!(app.state().remote_input.is_some());

    // The close button closes it without sending.
    app.render().unwrap();
    let at = hit_centre(&app, &WidgetId::RemoteInputClose);
    click(&mut app, at);
    assert!(app.state().remote_input.is_none());
    assert_eq!(app.test_remote_input_sends().len(), 2);
}

#[test]
fn the_panel_is_hit_above_the_terminal_body() {
    let (mut app, rid, _inbox) = setup();
    panel_open(&mut app, rid);
    app.render().unwrap();
    let body = app.main_terminal_body_rect().expect("body");
    // Every key button lies over the body and wins against it.
    for key in InputKey::ALL {
        let (x, y) = hit_centre(&app, &WidgetId::RemoteInputKey(key));
        assert!(
            x >= body.x && x <= body.right() && y >= body.y && y <= body.bottom(),
            "{key:?} is not over the body"
        );
        assert_eq!(app.hit_test_at(x, y), Some(WidgetId::RemoteInputKey(key)));
    }
    // The empty space of the panel is the panel too: a click there keeps it
    // open and starts no selection in the terminal underneath.
    let layout = panel_view(&app).layout;
    let blank = (layout.status.right() - 2.0, layout.status.y + 1.0);
    assert_eq!(
        app.hit_test_at(blank.0, blank.1),
        Some(WidgetId::RemoteInputPanel)
    );
    click(&mut app, blank);
    assert!(app.state().remote_input.is_some());
    assert!(app.selected_text().is_none());
}

#[test]
fn a_click_outside_closes_the_panel_and_still_acts() {
    let (mut app, rid, _inbox) = setup();
    let (local, _fake) = app.test_seed_fake_session_inactive();
    panel_open(&mut app, rid);
    app.render().unwrap();
    let at = hit_centre(&app, &WidgetId::TerminalListItem(local));
    click(&mut app, at);
    assert!(app.state().remote_input.is_none(), "the panel closed");
    assert_eq!(app.state().active_terminal, Some(local), "the click acted");

    // A click on the terminal body outside the panel closes it as well.
    app.set_active_terminal(rid);
    panel_open(&mut app, rid);
    app.render().unwrap();
    let body = app.main_terminal_body_rect().expect("body");
    click(&mut app, (body.x + 20.0, body.bottom() - 20.0));
    assert!(app.state().remote_input.is_none());
}

#[test]
fn the_status_line_says_why_nothing_can_be_sent() {
    let (mut app, rid, _inbox) = setup();
    panel_open(&mut app, rid);
    app.render().unwrap();
    let view = panel_view(&app);
    assert!(view.keys_enabled && !view.send_enabled, "empty field");
    assert_eq!(view.status, None);

    app.state_mut()
        .remote
        .peer_mut(&peer())
        .unwrap()
        .app_version = "0.5.16".into();
    type_text(&mut app, "hi");
    app.render().unwrap();
    let view = panel_view(&app);
    assert!(!view.keys_enabled && !view.send_enabled);
    assert_eq!(
        view.status.map(|s| s.text).as_deref(),
        Some("相手の noriba が古いため送れません (v0.5.17 以降が必要)")
    );
}
