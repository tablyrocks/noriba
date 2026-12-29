//! v0.5.17 Task 6: the remote reply panel's state on the viewing side - when it
//! opens and closes, how sends are tracked by seq and how results, drops and
//! the 5 s timeout land in `last_result`.

use crate::state::project::ProjectPasscode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_messaging::mirror::{InputAction, InputKey, InputOutcome};

use noriba_gallery::primitives::{BodyMdCaretMetrics, Rect};
use noriba_gallery::widgets::{HeaderAction, MainTerminalContainer};

use crate::app::remote::REMOTE_FORGET_AFTER;
use crate::app::{App, CursorShape, InputHost, InputRouter, KeyRouted, WheelOutcome};
use crate::messaging::mirror_watch::{InboxEvent, PeerKey, RemoteInbox};
use crate::shortcut::ShortcutScheme;
use crate::state::ids::TerminalId;
use crate::state::modal::Modal;
use crate::state::remote::LinkState;
use crate::state::remote_input::{REPLY_TIMEOUT, ReplyBlocked, ReplyFailure, ReplyStatus};
use crate::widget_id::WidgetId;
use crate::widget_tree::WidgetNode;
use crate::widget_tree::node::RemoteInputPanelView;
use crate::window::{MOD_ALT, MOD_CMD, MOD_CTRL, MOD_SHIFT, MouseButton};

const REMOTE_ID: [u8; 16] = [9; 16];

pub(super) fn peer() -> PeerKey {
    PeerKey { instance: [7; 16] }
}

/// A test app with a messaging host, one shared remote terminal (active) of a
/// 0.5.17 peer, and the sends recorded (accepted) instead of reaching a host.
pub(super) fn setup() -> (App, TerminalId, Arc<Mutex<RemoteInbox>>) {
    let mut app = App::new_test_app().unwrap();
    let pid = app.state().active_project.expect("seeded project");
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .passcode = ProjectPasscode::set_in_store("pw-shared-secret");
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

pub(super) fn panel_open(app: &mut App, tid: TerminalId) {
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
    let left: Vec<u64> = panel.in_flight.iter().map(|(s, ..)| *s).collect();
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
        // A lost peer is forgotten once its 150 s are up (the second sync below).
        ("forget peer", |_, _, inbox| {
            push(inbox, InboxEvent::PeerLost { peer: peer() });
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
        let now = Instant::now();
        app.sync_remote_terminals(now);
        app.sync_remote_terminals(now + REMOTE_FORGET_AFTER + Duration::from_secs(1));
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
    let yes = crate::messaging::remote_status_label(remote, true, now).text();
    let no = crate::messaging::remote_status_label(remote, false, now).text();
    assert!(!yes.contains("read-only"), "{yes}");
    assert!(
        yes.contains("penkichi-2860 · claude (mac) · updated"),
        "{yes}"
    );
    assert!(no.contains("read-only"), "{no}");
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
pub(super) fn click(app: &mut App, (x, y): (f32, f32)) {
    let s = app.present_scale();
    let (px, py) = ((x * s) as i32, (y * s) as i32);
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    r.on_mouse_down(app, &mut QuietHost, MouseButton::Left, px, py, 0);
    r.on_mouse_up(app, &mut QuietHost, MouseButton::Left, px, py);
}

/// The centre (DIP) of the hit rect of `id` on the last frame.
pub(super) fn hit_centre(app: &App, id: &WidgetId) -> (f32, f32) {
    let (l, t, r, b) = app
        .test_widget_rect_px(id)
        .unwrap_or_else(|| panic!("{id:?} not drawn"));
    let s = app.present_scale();
    ((l + r) as f32 / 2.0 / s, (t + b) as f32 / 2.0 / s)
}

/// The panel node of the last frame.
pub(super) fn panel_view(app: &App) -> RemoteInputPanelView {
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
    // The seeded 0.5.17 peer takes no edit keys, which the line says (#452).
    let hint = view.status.map(|s| s.text());
    assert_eq!(hint.as_deref(), Some("BS / Del / Home / End need v1.1.0+"));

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
        view.status.map(|s| s.text()).as_deref(),
        Some("Can't send: the remote noriba is too old (needs v0.5.17+)")
    );
}

// --- Task 8: keys, characters and paste in the reply field ---

const VK_BACK: u32 = 0x08;
const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const VK_END: u32 = 0x23;
const VK_HOME: u32 = 0x24;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_DELETE: u32 = 0x2E;
const VK_A: u32 = 0x41;
const VK_C: u32 = 0x43;
const VK_V: u32 = 0x56;
const VK_X: u32 = 0x58;

pub(super) fn field(app: &App) -> &noriba_gallery::primitives::TextField {
    &app.state().remote_input.as_ref().expect("panel open").field
}

/// A keydown through the router, as the platform sends it.
pub(super) fn key(app: &mut App, r: &mut InputRouter, vk: u32, mods: u32) -> KeyRouted {
    r.route_key(app, &mut QuietHost, vk, mods, false, 1)
}

/// Characters as Windows `WM_CHAR` units.
fn chars(app: &mut App, r: &mut InputRouter, text: &str) {
    for unit in text.encode_utf16() {
        r.on_char(app, unit, 1);
    }
}

#[test]
fn typed_characters_go_to_the_field_not_anywhere_else() {
    let (mut app, rid, _inbox) = setup();
    let (_local, fake) = app.test_seed_fake_session_inactive();
    panel_open(&mut app, rid);
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);

    chars(&mut app, &mut r, "ab");
    r.on_scalar(&mut app, 'c');
    // An Alt / Option character is text here: the field is not a shell.
    r.on_meta_scalar(&mut app, 'd');
    r.on_sys_char(&mut app, u16::from(b'e'), 1);
    assert_eq!(field(&app).text, "abcde");

    // The editing keys edit the field.
    assert_eq!(key(&mut app, &mut r, VK_LEFT, 0), KeyRouted::Consumed);
    key(&mut app, &mut r, VK_BACK, 0);
    assert_eq!(field(&app).text, "abce");
    key(&mut app, &mut r, VK_HOME, 0);
    key(&mut app, &mut r, VK_DELETE, 0);
    assert_eq!(field(&app).text, "bce");
    key(&mut app, &mut r, VK_RIGHT, MOD_SHIFT);
    assert_eq!(field(&app).selection, Some(0..1));
    key(&mut app, &mut r, VK_END, 0);
    assert_eq!(field(&app).cursor_pos, 3);

    // A control character (the WM_CHAR of an unhandled Ctrl+B) inserts nothing.
    r.on_char(&mut app, 0x02, 1);
    assert_eq!(field(&app).text, "bce");

    // macOS Option+Left moves the caret instead of sending `ESC b`.
    let mut mac = InputRouter::with_scheme(ShortcutScheme::Mac);
    mac.route_word_motion(&mut app, &mut QuietHost, VK_LEFT, MOD_ALT);
    assert_eq!(field(&app).cursor_pos, 2);

    assert!(app.test_remote_input_sends().is_empty());
    assert!(
        fake.lock().unwrap().outgoing().is_empty(),
        "nothing reached a PTY"
    );
}

#[test]
fn enter_sends_the_field_and_escape_closes_the_panel() {
    let (mut app, rid, _inbox) = setup();
    panel_open(&mut app, rid);
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    chars(&mut app, &mut r, "hi");
    assert_eq!(key(&mut app, &mut r, VK_RETURN, 0), KeyRouted::Consumed);
    // The Enter key's own WM_CHAR (CR) adds nothing and sends nothing.
    r.on_char(&mut app, 0x0D, 1);
    let sent: Vec<InputAction> = app
        .test_remote_input_sends()
        .into_iter()
        .map(|s| s.3)
        .collect();
    assert_eq!(sent, vec![InputAction::Text("hi".into())]);
    assert!(field(&app).text.is_empty());

    chars(&mut app, &mut r, "unsent");
    assert_eq!(key(&mut app, &mut r, VK_ESCAPE, 0), KeyRouted::Consumed);
    assert!(app.state().remote_input.is_none());
    assert_eq!(app.state().focused_widget, WidgetId::MainTerminal);
    assert_eq!(app.test_remote_input_sends().len(), 1);
}

#[test]
fn arrows_up_and_down_are_swallowed() {
    let (mut app, rid, _inbox) = setup();
    let (_local, fake) = app.test_seed_fake_session_inactive();
    panel_open(&mut app, rid);
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    chars(&mut app, &mut r, "xy");
    key(&mut app, &mut r, VK_LEFT, 0);
    for vk in [VK_UP, VK_DOWN] {
        assert_eq!(key(&mut app, &mut r, vk, 0), KeyRouted::Consumed);
    }
    assert_eq!(field(&app).text, "xy");
    assert_eq!(field(&app).cursor_pos, 1);
    assert!(app.test_remote_input_sends().is_empty());
    assert!(fake.lock().unwrap().outgoing().is_empty());
}

#[test]
fn paste_into_the_field_is_flattened_to_one_line() {
    let (mut app, rid, _inbox) = setup();
    panel_open(&mut app, rid);
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);

    assert!(app.window().write_clipboard_text("a\nb"));
    assert_eq!(
        key(&mut app, &mut r, VK_V, MOD_CTRL | MOD_SHIFT),
        KeyRouted::Consumed
    );
    assert_eq!(field(&app).text, "a b");
    // The chord's WM_CHAR (SYN) is dropped, not left for the field or a shell.
    assert!(r.test_char_expectation_pending());
    r.on_char(&mut app, 0x16, 1);
    assert_eq!(field(&app).text, "a b");

    // Select all, cut, copy and paste use the modal text field's chords.
    key(&mut app, &mut r, VK_A, MOD_CTRL);
    r.on_char(&mut app, 0x01, 1);
    key(&mut app, &mut r, VK_X, MOD_CTRL);
    r.on_char(&mut app, 0x18, 1);
    assert_eq!(field(&app).text, "");
    assert_eq!(app.window().read_clipboard_text().as_deref(), Some("a b"));
    key(&mut app, &mut r, VK_V, MOD_CTRL);
    r.on_char(&mut app, 0x16, 1);
    assert_eq!(field(&app).text, "a b");
    assert!(app.window().write_clipboard_text("other"));
    key(&mut app, &mut r, VK_A, MOD_CTRL);
    key(&mut app, &mut r, VK_C, MOD_CTRL | MOD_SHIFT);
    assert_eq!(app.window().read_clipboard_text().as_deref(), Some("a b"));
    assert_eq!(field(&app).text, "a b");

    // Tabs and CR LF flatten too; the menu's Paste lands in the field.
    assert!(app.window().write_clipboard_text("c\r\nd\te"));
    key(&mut app, &mut r, VK_END, 0);
    assert!(app.handle_clipboard_chord(crate::app::ClipboardChord::Paste));
    assert_eq!(field(&app).text, "a bc  d e");

    // The Mac chord is Cmd+V.
    let mut mac = InputRouter::with_scheme(ShortcutScheme::Mac);
    assert!(app.window().write_clipboard_text("f\ng"));
    key(&mut app, &mut mac, VK_V, MOD_CMD);
    assert_eq!(field(&app).text, "a bc  d ef g");
    assert!(app.test_remote_input_sends().is_empty());
}

#[test]
fn a_terminal_switch_shortcut_still_works_and_closes_the_panel() {
    for (scheme, mods) in [
        (ShortcutScheme::Windows, MOD_CTRL | MOD_SHIFT),
        (ShortcutScheme::Mac, MOD_CMD),
    ] {
        let (mut app, rid, _inbox) = setup();
        let (_pid, other, _fake) = app.test_add_project_with_fake_terminal();
        let mut r = InputRouter::with_scheme(scheme);
        // Ctrl+Shift+Down / Cmd+Down: the next project.
        panel_open(&mut app, rid);
        chars(&mut app, &mut r, "x");
        assert_eq!(key(&mut app, &mut r, VK_DOWN, mods), KeyRouted::Consumed);
        assert_eq!(app.state().active_terminal, Some(other), "{scheme:?}");
        app.sync_remote_terminals(Instant::now());
        assert!(app.state().remote_input.is_none(), "{scheme:?}");
        assert!(app.test_remote_input_sends().is_empty());
    }
}

#[test]
fn with_the_panel_closed_a_remote_terminal_still_takes_nothing() {
    let (mut app, rid, _inbox) = setup();
    let (_local, fake) = app.test_seed_fake_session_inactive();
    panel_open(&mut app, rid);
    app.close_remote_input();
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    assert!(app.window().write_clipboard_text("zz"));

    chars(&mut app, &mut r, "abc");
    r.on_meta_scalar(&mut app, 'd');
    for vk in [VK_RETURN, VK_UP, VK_ESCAPE] {
        key(&mut app, &mut r, vk, 0);
    }
    key(&mut app, &mut r, VK_V, MOD_CTRL | MOD_SHIFT);
    assert!(!app.handle_clipboard_chord(crate::app::ClipboardChord::Paste));

    assert!(app.state().remote_input.is_none());
    assert_eq!(app.state().active_terminal, Some(rid));
    assert!(app.test_remote_input_sends().is_empty());
    assert!(fake.lock().unwrap().outgoing().is_empty());
}

// --- Task 9: IME composition in the reply field ---

fn preedit(app: &App) -> Option<String> {
    field(app).ime.as_ref().map(|ime| ime.text.clone())
}

#[test]
fn a_composition_commit_lands_in_the_field() {
    let (mut app, rid, _inbox) = setup();
    let (_local, fake) = app.test_seed_fake_session_inactive();
    panel_open(&mut app, rid);

    // The widget path both platforms take (Windows WM_IME_COMPOSITION,
    // macOS setMarkedText: / insertText:).
    app.begin_composition();
    app.on_widget_ime_composition("ぷっしゅ".into(), vec![0; 4], 4);
    assert_eq!(preedit(&app).as_deref(), Some("ぷっしゅ"));
    assert_eq!(app.ime_marked_utf16_len(), Some(4));
    assert!(app.composition().is_none(), "no terminal preedit");
    assert!(field(&app).text.is_empty(), "a preedit is not text yet");
    app.on_widget_ime_result("プッシュ".into());
    assert_eq!(field(&app).text, "プッシュ");
    assert_eq!(preedit(&app), None);
    assert_eq!(app.ime_marked_utf16_len(), None);

    // The terminal IME entry points route to the field too.
    app.update_composition("て".into(), vec![0], 1);
    assert_eq!(preedit(&app).as_deref(), Some("て"));
    app.commit_composition("手".into());
    assert_eq!(field(&app).text, "プッシュ手");
    app.update_composition("き".into(), vec![0], 1);
    app.end_composition();
    assert_eq!(preedit(&app), None, "a cancelled composition is dropped");
    app.on_widget_ime_composition("く".into(), vec![0], 1);
    app.on_widget_ime_end();
    assert_eq!(preedit(&app), None);
    assert_eq!(field(&app).text, "プッシュ手");

    assert!(app.test_remote_input_sends().is_empty());
    assert!(fake.lock().unwrap().outgoing().is_empty());
}

#[test]
fn enter_while_composing_commits_without_sending() {
    let (mut app, rid, _inbox) = setup();
    panel_open(&mut app, rid);
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    app.begin_composition();
    app.on_widget_ime_composition("ぷっしゅ".into(), vec![1; 4], 4);

    assert_eq!(key(&mut app, &mut r, VK_RETURN, 0), KeyRouted::Consumed);
    assert_eq!(field(&app).text, "ぷっしゅ", "Enter commits the preedit");
    assert_eq!(preedit(&app), None);
    assert!(
        app.test_remote_input_sends().is_empty(),
        "and sends nothing"
    );

    assert_eq!(key(&mut app, &mut r, VK_RETURN, 0), KeyRouted::Consumed);
    let sent: Vec<InputAction> = app
        .test_remote_input_sends()
        .into_iter()
        .map(|s| s.3)
        .collect();
    assert_eq!(sent, vec![InputAction::Text("ぷっしゅ".into())]);
}

#[test]
fn the_candidate_window_anchors_at_the_field_caret_in_main_window_pixels() {
    let (mut app, rid, _inbox) = setup();
    app.rescale(1.5);
    panel_open(&mut app, rid);
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    chars(&mut app, &mut r, "abc");
    app.render().unwrap();
    app.on_widget_ime_composition("にほん".into(), vec![0; 3], 3);
    assert!(field(&app).rect.width > 0.0, "the layout placed the field");

    let caret = field(&app).cursor_pixel_rect(&BodyMdCaretMetrics(&app.fonts));
    let px = |v: f32| (v * 1.5).round() as i32;
    let (x, y) = (px(caret.x), px(caret.y));
    assert_eq!(
        app.ime_caret_rect_px(),
        (
            x,
            y,
            (px(caret.x + caret.width) - x).max(1),
            (px(caret.y + caret.height) - y).max(1)
        )
    );
    assert_eq!(app.ime_anchor_px(), (x, px(caret.y + caret.height)));
    let rect = app.focused_text_field_rect_px().expect("the field's caret");
    assert_eq!((rect.x.round() as i32, rect.y.round() as i32), (x, y));
    // The terminal's per-character query never answers for the field.
    assert_eq!(app.composition_char_pixel_pos(0), None);
}

// ---- Task 10: frames and caret blink ----

#[cfg(target_os = "windows")]
fn full_invalidations(app: &App) -> u32 {
    app.window().test_invalidation_counts().0
}

#[cfg(not(target_os = "windows"))]
fn full_invalidations(_app: &App) -> u32 {
    0
}

#[test]
fn opening_and_closing_the_panel_refreshes_the_blink_park() {
    let (mut app, rid, _inbox) = setup();
    app.test_set_cursor_blinking(true);
    // A remote terminal draws no blinking cursor of its own: the tick parks.
    assert!(!app.should_blink_tick(), "parked while nothing blinks");
    app.open_remote_input(rid);
    assert!(app.should_blink_tick(), "the field's caret needs the tick");
    app.close_remote_input();
    assert!(
        !app.should_blink_tick(),
        "parked again once the panel closed"
    );
    // The setting still rules: no blinking cursor, no tick.
    app.open_remote_input(rid);
    app.test_set_cursor_blinking(false);
    assert!(!app.should_blink_tick());
}

#[test]
fn typing_in_the_field_asks_for_a_frame() {
    let (mut app, rid, _inbox) = setup();
    panel_open(&mut app, rid);
    app.frame_policy.frame_presented(false, false);
    assert!(!app.frame_policy.must_be_full());
    let before = full_invalidations(&app);

    assert!(app.remote_input_char('a'));
    assert_eq!(app.state().remote_input.as_ref().unwrap().field.text, "a");
    #[cfg(target_os = "windows")]
    assert_eq!(full_invalidations(&app), before + 1, "no echo to wait for");
    #[cfg(not(target_os = "windows"))]
    let _ = before;
    assert!(
        app.frame_policy.must_be_full(),
        "a field change is never a partial frame"
    );
    assert!(app.blink_visible(), "typing shows the caret");
}

#[test]
fn a_blink_tick_with_the_panel_open_repaints_the_whole_frame() {
    let (mut app, rid, _inbox) = setup();
    panel_open(&mut app, rid);
    app.frame_policy.frame_presented(false, false);
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);

    // Opening showed the caret and holds that phase for one interval.
    r.on_blink_tick(&mut app);
    assert!(
        app.blink_visible(),
        "a tick inside the hold changes nothing"
    );
    assert!(!app.frame_policy.must_be_full());

    std::thread::sleep(crate::app::blink::BLINK_INTERVAL + Duration::from_millis(20));
    r.on_blink_tick(&mut app);
    assert!(!app.blink_visible(), "the tick hid the caret");
    assert!(
        app.frame_policy.must_be_full(),
        "the caret is outside the terminal's cursor rect"
    );
}

fn blink_awake() -> Option<bool> {
    App::last_blink_tick_awake()
}

/// Remote active, panel opened and closed (the tick parks), then back to a
/// local terminal: the next frame must wake the tick again.
fn park_on_remote(app: &mut App, rid: TerminalId) {
    app.test_set_cursor_blinking(true);
    app.set_active_terminal(rid);
    panel_open(app, rid);
    app.close_remote_input();
    assert_eq!(blink_awake(), Some(false), "parked on the remote terminal");
}

#[test]
fn the_blink_tick_wakes_after_a_click_back_to_a_local_terminal() {
    let (mut app, rid, _inbox) = setup();
    let (local, _fake) = app.test_seed_fake_session_inactive();
    app.test_set_cursor_blinking(true);
    app.render().unwrap();
    park_on_remote(&mut app, rid);
    app.render().unwrap();
    assert_eq!(blink_awake(), Some(false));
    let at = hit_centre(&app, &WidgetId::TerminalListItem(local));
    click(&mut app, at);
    assert_eq!(app.state().active_terminal, Some(local));
    app.render().unwrap();
    assert!(app.should_blink_tick());
    assert_eq!(blink_awake(), Some(true), "the tick is awake again");
}

#[test]
fn the_blink_tick_wakes_after_a_cycle_back_to_a_local_terminal() {
    let (mut app, rid, _inbox) = setup();
    let (other, local, _fake) = app.test_add_project_with_fake_terminal();
    park_on_remote(&mut app, rid);
    app.cycle_step(other);
    assert_eq!(
        app.state().active_terminal,
        Some(local),
        "cycle left the remote"
    );
    app.render().unwrap();
    assert!(app.should_blink_tick());
    assert_eq!(blink_awake(), Some(true), "the tick is awake again");
}

fn field_text(app: &App) -> String {
    app.state()
        .remote_input
        .as_ref()
        .unwrap()
        .field
        .text
        .clone()
}

/// Sends `text`, returns its seq (the field is empty afterwards).
fn send_text(app: &mut App, text: &str) -> u64 {
    type_text(app, text);
    app.send_remote_input_text();
    assert!(field_text(app).is_empty());
    app.test_remote_input_sends().last().unwrap().1
}

#[test]
fn a_failed_reply_puts_its_text_back_and_a_delivered_one_does_not() {
    let outcomes = [
        (InputOutcome::NotJoined, true),
        (InputOutcome::NotRunning, true),
        (InputOutcome::Refused, true),
        (InputOutcome::Delivered, false),
    ];
    for (outcome, restored) in outcomes {
        let (mut app, rid, inbox) = setup();
        panel_open(&mut app, rid);
        let seq = send_text(&mut app, "keep me");
        push(
            &inbox,
            InboxEvent::InputResult {
                peer: peer(),
                seq,
                outcome,
            },
        );
        app.sync_remote_terminals(Instant::now());
        let expected = if restored { "keep me" } else { "" };
        assert_eq!(field_text(&app), expected, "{outcome:?}");
        let field = &app.state().remote_input.as_ref().unwrap().field;
        assert_eq!(field.cursor_pos, expected.len(), "{outcome:?}");
    }
}

#[test]
fn a_dropped_reply_puts_its_text_back() {
    let (mut app, rid, inbox) = setup();
    panel_open(&mut app, rid);
    let seq = send_text(&mut app, "lost link");
    push(
        &inbox,
        InboxEvent::InputDropped {
            peer: peer(),
            seqs: vec![seq],
        },
    );
    app.sync_remote_terminals(Instant::now());
    assert_eq!(field_text(&app), "lost link");
}

#[test]
fn a_reply_that_times_out_puts_its_text_back() {
    let (mut app, rid, _inbox) = setup();
    panel_open(&mut app, rid);
    send_text(&mut app, "no answer");
    app.sync_remote_input_panel(Instant::now() + REPLY_TIMEOUT + Duration::from_millis(100));
    assert_eq!(field_text(&app), "no answer");
    assert_eq!(
        app.state().remote_input.as_ref().unwrap().last_result,
        Some(ReplyStatus::Unknown)
    );
}

#[test]
fn a_failed_reply_never_overwrites_what_was_typed_since() {
    let (mut app, rid, inbox) = setup();
    panel_open(&mut app, rid);
    let seq = send_text(&mut app, "old");
    type_text(&mut app, "new");
    push(
        &inbox,
        InboxEvent::InputResult {
            peer: peer(),
            seq,
            outcome: InputOutcome::Refused,
        },
    );
    app.sync_remote_terminals(Instant::now());
    assert_eq!(field_text(&app), "new");
}

#[test]
fn a_failed_key_leaves_the_field_alone() {
    let (mut app, rid, inbox) = setup();
    panel_open(&mut app, rid);
    app.send_remote_input_key(InputKey::Up);
    push(
        &inbox,
        InboxEvent::InputResult {
            peer: peer(),
            seq: 1,
            outcome: InputOutcome::Refused,
        },
    );
    app.sync_remote_terminals(Instant::now());
    assert_eq!(field_text(&app), "");
}

#[test]
fn keys_after_a_terminal_switch_and_before_phase_a_stay_out_of_the_field() {
    let (mut app, rid, _inbox) = setup();
    panel_open(&mut app, rid);
    assert!(app.remote_input_has_focus());
    app.state_mut().active_terminal = Some(TerminalId::new());
    assert!(!app.remote_input_has_focus());
    app.test_type_into_remote_input("x");
    assert_eq!(field_text(&app), "");
}

#[test]
fn clicking_scroll_and_page_buttons_sends_those_keys() {
    let (mut app, rid, _inbox) = setup();
    app.state_mut()
        .remote
        .peer_mut(&peer())
        .unwrap()
        .app_version = "0.5.35".into();
    panel_open(&mut app, rid);
    app.render().unwrap();

    for key in [
        InputKey::PageUp,
        InputKey::PageDown,
        InputKey::ScrollUp,
        InputKey::ScrollDown,
    ] {
        let at = hit_centre(&app, &WidgetId::RemoteInputKey(key));
        click(&mut app, at);
    }

    let sent: Vec<InputAction> = app
        .test_remote_input_sends()
        .into_iter()
        .map(|s| s.3)
        .collect();
    assert_eq!(
        sent,
        vec![
            InputAction::Key(InputKey::PageUp),
            InputAction::Key(InputKey::PageDown),
            InputAction::Key(InputKey::ScrollUp),
            InputAction::Key(InputKey::ScrollDown),
        ]
    );
}

#[test]
fn remote_active_keyboard_and_wheel_send_scroll_keys() {
    let (mut app, rid, _inbox) = setup();
    app.state_mut()
        .remote
        .peer_mut(&peer())
        .unwrap()
        .app_version = "0.5.35".into();
    assert_eq!(app.state().active_terminal, Some(rid));
    assert!(app.active_is_remote());
    assert!(app.state().remote_input.is_none());

    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    let mut host = QuietHost;

    // Shift+PgUp -> ScrollUp
    let res = r.route_key(&mut app, &mut host, 0x21, MOD_SHIFT, false, 1);
    assert_eq!(res, KeyRouted::Consumed);

    // Shift+PgDn -> ScrollDown
    let res = r.route_key(&mut app, &mut host, 0x22, MOD_SHIFT, false, 1);
    assert_eq!(res, KeyRouted::Consumed);

    // Standalone PgUp (VK_PRIOR) -> PageUp
    let res = r.route_key(&mut app, &mut host, 0x21, 0, false, 1);
    assert_eq!(res, KeyRouted::Consumed);

    // Standalone PgDn (VK_NEXT) -> PageDown
    let res = r.route_key(&mut app, &mut host, 0x22, 0, false, 1);
    assert_eq!(res, KeyRouted::Consumed);

    // Mouse wheel up -> ScrollUp
    app.render().unwrap();
    let body = app.main_terminal_body_rect().expect("body");
    let s = app.present_scale();
    let bx = ((body.x + body.width / 2.0) * s) as i32;
    let by = ((body.y + body.height / 2.0) * s) as i32;
    let wheel_res = app.handle_wheel(120, bx, by, 0);
    assert_eq!(wheel_res, WheelOutcome::LocalScrolled);

    // Mouse wheel down -> ScrollDown
    let wheel_res = app.handle_wheel(-120, bx, by, 0);
    assert_eq!(wheel_res, WheelOutcome::LocalScrolled);

    let sent: Vec<InputAction> = app
        .test_remote_input_sends()
        .into_iter()
        .map(|s| s.3)
        .collect();
    assert_eq!(
        sent,
        vec![
            InputAction::Key(InputKey::ScrollUp),
            InputAction::Key(InputKey::ScrollDown),
            InputAction::Key(InputKey::PageUp),
            InputAction::Key(InputKey::PageDown),
            InputAction::Key(InputKey::ScrollUp),
            InputAction::Key(InputKey::ScrollDown),
        ]
    );
}
