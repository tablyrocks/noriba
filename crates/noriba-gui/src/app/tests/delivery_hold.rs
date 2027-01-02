//! #438: in a terminal that speaks OSC 7501, deliveries wait while a person has
//! unfinished input there. No test sleeps for the hold: the times are passed to
//! `sync_deliveries`. The input itself is stamped with the real clock.

use crate::state::project::ProjectPasscode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_input::{KeyCode, KeyEvent, Modifiers};
use noriba_messaging::mirror::{InputAction, InputKey, InputOutcome};
use noriba_pty::FakePty;
use noriba_viewer::protocol::IpcRequest;

use crate::app::deliveries::Enqueued;
use crate::app::delivery_queue::{Delivery, DeliverySource};
use crate::app::{App, DeadlineKind};
use crate::messaging::remote_input::IncomingInput;
use crate::session::HOLD_TIMEOUT;
use crate::state::ids::{ProjectId, TerminalId};
use crate::window::MouseButton as GuiMouseButton;

/// Past the Enter of every text these tests deliver.
pub(super) const ENTER_WAIT: Duration = Duration::from_secs(1);

type Fake = Arc<Mutex<FakePty>>;

pub(super) struct G {
    pub(super) app: App,
    pub(super) pid: ProjectId,
    pub(super) tid: TerminalId,
    pub(super) fake: Fake,
}

impl G {
    /// An active terminal joined with auto-enter that has not spoken OSC 7501.
    pub(super) fn plain() -> Self {
        let mut app = App::new_test_app().unwrap();
        let pid = app.state().active_project.expect("seeded project");
        app.state_mut()
            .projects
            .iter_mut()
            .find(|p| p.id == pid)
            .unwrap()
            .passcode = ProjectPasscode::set_in_store("hold-test-passcode");
        let (tid, fake) = app.test_seed_fake_session();
        let mut g = Self {
            app,
            pid,
            tid,
            fake,
        };
        g.join(true);
        g
    }

    /// The same terminal after its program reported `idle`.
    pub(super) fn new() -> Self {
        let mut g = Self::plain();
        g.osc("idle");
        g
    }

    pub(super) fn join(&mut self, auto_enter: bool) {
        let resp = self.app.handle_ipc_request(IpcRequest::MsgJoin {
            terminal: self.tid.into_uuid().to_string(),
            role: "dev".into(),
            desc: None,
            auto_enter,
            raw: true,
            share_screen: true,
        });
        assert!(resp.ok, "{resp:?}");
    }

    pub(super) fn feed(&mut self, bytes: &[u8]) {
        self.fake.lock().unwrap().push_incoming(bytes);
        self.app.test_pump_all_sessions();
        self.app.sync_shell_integration_events();
    }

    pub(super) fn osc(&mut self, state: &str) {
        self.feed(format!("\x1b]7501;state={state}\x07").as_bytes());
    }

    pub(super) fn key(&mut self, ev: KeyEvent) {
        assert!(self.app.send_key_to(self.tid, ev).sent);
    }

    pub(super) fn type_a(&mut self) {
        self.key(KeyEvent::char('a'));
    }

    pub(super) fn enter(&mut self) {
        self.key(KeyEvent::special(KeyCode::Enter));
    }

    pub(super) fn written(&self) -> String {
        String::from_utf8(self.fake.lock().unwrap().outgoing().to_vec()).unwrap()
    }

    pub(super) fn deliver_as(&mut self, text: &str, source: DeliverySource, enter: bool) {
        let d = Delivery {
            text: text.into(),
            enter,
            allow_newlines: true,
            source,
        };
        self.app.enqueue_delivery(self.tid, d);
    }

    fn deliver_sized(&mut self, len: usize) -> Enqueued {
        let d = Delivery {
            text: "x".repeat(len),
            enter: true,
            allow_newlines: true,
            source: DeliverySource::Message,
        };
        self.app.enqueue_delivery(self.tid, d)
    }

    pub(super) fn deliver(&mut self, text: &str) {
        self.deliver_as(text, DeliverySource::Message, true);
    }

    pub(super) fn held(&self) -> usize {
        self.app.held_deliveries(self.tid, Instant::now())
    }

    pub(super) fn step(&mut self) {
        self.app.sync_deliveries(Instant::now());
    }
}

#[test]
fn typing_holds_a_message_until_a_confirmed_submit() {
    let mut g = G::new();
    g.type_a();
    g.deliver("hello");
    assert_eq!(g.written(), "a");
    assert_eq!(g.held(), 1);
    g.enter();
    g.step();
    assert_eq!(g.written(), "a\r", "an Enter alone confirms nothing");
    g.osc("working");
    g.step();
    assert_eq!(g.written(), "a\rhello");
    assert_eq!(g.held(), 0);
    g.app.sync_deliveries(Instant::now() + ENTER_WAIT);
    assert_eq!(g.written(), "a\rhello\r");
}

#[test]
fn a_working_event_alone_leads_to_the_paste() {
    let mut g = G::new();
    g.type_a();
    g.deliver("hello");
    g.enter();
    assert_eq!(g.written(), "a\r");
    g.fake
        .lock()
        .unwrap()
        .push_incoming(b"\x1b]7501;state=working\x07");
    // One frame, as the PTY wake asks for: the event is applied before the queues step.
    g.app.render().unwrap();
    assert_eq!(g.written(), "a\rhello");
}

#[test]
fn a_terminal_without_osc7501_is_not_held() {
    let mut g = G::plain();
    g.type_a();
    g.deliver("hello");
    assert_eq!(g.written(), "ahello");
    assert_eq!(g.held(), 0);
}

#[test]
fn the_hold_ends_after_three_minutes() {
    let mut g = G::new();
    let before = Instant::now();
    g.type_a();
    let after = Instant::now();
    g.deliver("hello");
    let at = g
        .app
        .frame_deadlines
        .deadline_of(DeadlineKind::Delivery)
        .expect("armed");
    assert!(at >= before + HOLD_TIMEOUT && at <= after + HOLD_TIMEOUT);
    g.app.sync_deliveries(at - Duration::from_millis(1));
    assert_eq!(g.written(), "a");
    g.app.sync_deliveries(at);
    assert_eq!(g.written(), "ahello");
}

#[test]
fn ctrl_c_does_not_end_the_hold() {
    let mut g = G::new();
    g.type_a();
    g.key(KeyEvent::char('c').with_modifiers(Modifiers {
        ctrl: true,
        ..Modifiers::default()
    }));
    g.deliver("hello");
    assert_eq!(g.written(), "a\x03");
    assert_eq!(g.held(), 1);
}

#[test]
fn enter_on_an_empty_prompt_does_not_hold() {
    let mut g = G::new();
    g.enter();
    g.deliver("hello");
    assert_eq!(g.written(), "\rhello");
}

#[test]
fn the_command_that_started_the_agent_does_not_hold() {
    let mut g = G::plain();
    for c in "claude".chars() {
        g.key(KeyEvent::char(c));
    }
    g.enter();
    g.osc("idle");
    g.deliver("hello");
    assert_eq!(g.written(), "claude\rhello");
    assert_eq!(g.held(), 0);
}

/// A key of the viewer `subscriber`.
fn key_from(g: &mut G, subscriber: u64, key: InputKey) {
    let outcome = remote_from(g, subscriber, InputAction::Key(key));
    assert_eq!(outcome, InputOutcome::Delivered);
}

/// A text reply of the viewer `subscriber`.
fn reply_from(g: &mut G, subscriber: u64, text: &str) {
    let outcome = remote_from(g, subscriber, InputAction::Text(text.into()));
    assert_eq!(outcome, InputOutcome::Delivered);
}

#[test]
fn a_viewers_own_key_does_not_hold_that_viewers_reply() {
    let mut g = G::new();
    key_from(&mut g, 1, InputKey::Escape);
    reply_from(&mut g, 1, "reply");
    assert_eq!(g.written(), "\x1breply");
    assert_eq!(g.held(), 0);
    g.app.sync_deliveries(Instant::now() + ENTER_WAIT);
    assert_eq!(g.written(), "\x1breply\r");
}

#[test]
fn a_message_held_behind_a_viewers_key_goes_first() {
    let mut g = G::new();
    key_from(&mut g, 1, InputKey::Escape);
    g.deliver("hello");
    assert_eq!(g.held(), 1);
    reply_from(&mut g, 1, "reply");
    assert_eq!(g.written(), "\x1bhello");
    // The reply follows the message's confirmed submit, as any second delivery.
    g.app.sync_deliveries(Instant::now() + ENTER_WAIT);
    g.osc("working");
    g.app.sync_deliveries(Instant::now() + ENTER_WAIT);
    g.app.sync_deliveries(Instant::now() + ENTER_WAIT * 2);
    assert_eq!(g.written(), "\x1bhello\rreply\r");
}

#[test]
fn another_viewers_key_still_holds_a_reply() {
    let mut g = G::new();
    key_from(&mut g, 1, InputKey::Escape);
    reply_from(&mut g, 2, "reply");
    assert_eq!(g.written(), "\x1b");
    assert_eq!(g.held(), 1);
}

#[test]
fn local_input_still_holds_a_viewers_reply() {
    let mut g = G::new();
    g.type_a();
    key_from(&mut g, 1, InputKey::Escape);
    reply_from(&mut g, 1, "reply");
    assert_eq!(g.written(), "a\x1b");
    assert_eq!(g.held(), 1);
}

#[test]
fn a_viewers_reply_is_held_during_a_composition() {
    let mut g = G::new();
    key_from(&mut g, 1, InputKey::Escape);
    g.app.begin_composition();
    reply_from(&mut g, 1, "reply");
    assert_eq!(g.written(), "\x1b");
    assert_eq!(g.held(), 1);
}

#[test]
fn a_viewers_key_still_holds_a_message() {
    let mut g = G::new();
    key_from(&mut g, 1, InputKey::Escape);
    g.deliver("hello");
    assert_eq!(g.written(), "\x1b");
    assert_eq!(g.held(), 1);
    g.app.sync_deliveries(Instant::now() + HOLD_TIMEOUT);
    assert_eq!(g.written(), "\x1bhello");
}

#[test]
fn a_parked_queue_is_not_released_by_a_viewers_reply() {
    let mut g = parked();
    key_from(&mut g, 1, InputKey::Escape);
    reply_from(&mut g, 1, "reply");
    g.app.sync_deliveries(Instant::now() + FAR);
    assert_eq!(g.written(), "a\x1b");
    assert_eq!(g.held(), 2);
}

#[test]
fn a_message_without_enter_holds_the_next_one() {
    let mut g = G::new();
    g.join(false);
    g.deliver_as("one", DeliverySource::Message, false);
    g.deliver_as("two", DeliverySource::Message, false);
    assert_eq!(g.written(), "one");
    assert_eq!(g.held(), 1);
}

#[test]
fn a_delivery_with_enter_does_not_hold_the_next_one_after_its_submit() {
    let mut g = G::new();
    g.deliver("one");
    g.app.sync_deliveries(Instant::now() + ENTER_WAIT);
    assert_eq!(g.written(), "one\r");
    g.osc("working");
    g.deliver("two");
    assert_eq!(g.written(), "one\rtwo");
}

#[test]
fn a_mouse_report_does_not_hold() {
    let mut g = G::new();
    g.feed(b"\x1b[?1000h\x1b[?1006h");
    g.app.handle_mouse_click(GuiMouseButton::Left, 10, 10, 0);
    let report = g.written();
    assert!(!report.is_empty(), "the click reached the program");
    g.deliver("hello");
    assert_eq!(g.written(), format!("{report}hello"));
}

#[test]
fn leaving_messaging_drops_a_message_held_for_input() {
    let mut g = G::new();
    g.type_a();
    g.deliver("hello");
    assert_eq!(g.held(), 1);
    let resp = g.app.handle_ipc_request(IpcRequest::MsgLeave {
        terminal: g.tid.into_uuid().to_string(),
    });
    assert!(resp.ok, "{resp:?}");
    g.step();
    assert_eq!(g.held(), 0);
    g.app.sync_deliveries(Instant::now() + HOLD_TIMEOUT * 2);
    assert_eq!(g.written(), "a");
}

/// Far past every timeout of the queue.
const FAR: Duration = Duration::from_secs(3600);

/// One message held behind a typed `a`, then the program ends with `state=clear`.
fn parked() -> G {
    let mut g = G::new();
    g.type_a();
    g.deliver("hello");
    g.osc("clear");
    g.step();
    g
}

#[test]
fn a_held_message_stays_held_when_the_program_exits_with_clear() {
    let mut g = parked();
    assert_eq!(g.written(), "a");
    g.app.sync_deliveries(Instant::now() + HOLD_TIMEOUT);
    g.app.sync_deliveries(Instant::now() + FAR);
    assert_eq!(g.written(), "a");
    assert_eq!(g.held(), 1);
}

#[test]
fn a_held_message_stays_held_when_the_program_exits_through_osc_133_only() {
    let mut g = G::new();
    g.type_a();
    g.deliver("hello");
    g.feed(b"\x1b]133;D\x07\x1b]133;A\x07");
    g.step();
    g.app.sync_deliveries(Instant::now() + FAR);
    assert_eq!(g.written(), "a");
    assert_eq!(g.held(), 1);
}

#[test]
fn a_message_held_for_an_agent_never_reaches_the_shell_after_exit() {
    let mut g = G::new();
    g.feed(b"\x1b[?2004h");
    for c in "/exit".chars() {
        g.key(KeyEvent::char(c));
    }
    g.deliver("please run\ngit push");
    g.enter();
    g.feed(b"\x1b[?2004l\x1b]7501;state=clear\x07\x1b]133;D\x07\x1b]133;A\x07");
    g.step();
    g.app.sync_deliveries(Instant::now() + FAR);
    assert_eq!(g.written(), "/exit\r");
}

#[test]
fn deliver_writes_a_parked_message() {
    let mut g = parked();
    assert!(g.app.deliver_held_now(g.tid));
    assert_eq!(g.written(), "ahello");
    g.app.sync_deliveries(Instant::now() + ENTER_WAIT);
    assert_eq!(g.written(), "ahello\r");
    assert_eq!(g.held(), 0);
}

#[test]
fn a_parked_message_is_written_when_osc7501_starts_again() {
    let mut g = parked();
    g.osc("idle");
    g.step();
    assert_eq!(g.written(), "ahello");
}

#[test]
fn a_message_that_arrives_while_parked_waits_behind_it() {
    let mut g = parked();
    g.deliver("world");
    assert_eq!(g.written(), "a");
    assert_eq!(g.held(), 2);
    assert!(g.app.deliver_held_now(g.tid));
    g.app.sync_deliveries(Instant::now() + ENTER_WAIT);
    g.app.sync_deliveries(Instant::now() + ENTER_WAIT * 2);
    assert_eq!(g.written(), "ahello\rworld\r");
}

#[test]
fn eight_parked_deliveries_are_not_released() {
    let mut g = parked();
    for i in 0..7 {
        g.deliver(&format!("m{i}"));
    }
    assert_eq!(g.written(), "a");
    assert_eq!(g.held(), 8);
}

#[test]
fn a_refused_push_does_not_release_a_parked_queue() {
    let mut g = G::new();
    g.type_a();
    assert_eq!(g.deliver_sized(60 * 1024), Enqueued::Queued);
    g.osc("clear");
    g.step();
    assert_eq!(g.deliver_sized(200 * 1024), Enqueued::Full);
    assert_eq!(g.written(), "a");
    assert_eq!(g.held(), 1);
}

#[test]
fn leaving_messaging_drops_a_parked_message() {
    let mut g = parked();
    let resp = g.app.handle_ipc_request(IpcRequest::MsgLeave {
        terminal: g.tid.into_uuid().to_string(),
    });
    assert!(resp.ok, "{resp:?}");
    g.step();
    assert_eq!(g.held(), 0);
    g.app.sync_deliveries(Instant::now() + FAR);
    assert_eq!(g.written(), "a");
}

#[test]
fn a_pending_enter_is_written_while_parked() {
    let mut g = G::new();
    g.deliver("one");
    g.deliver("two");
    g.osc("clear");
    g.step();
    assert_eq!(g.held(), 1);
    g.app.sync_deliveries(Instant::now() + ENTER_WAIT);
    g.app.sync_deliveries(Instant::now() + FAR);
    assert_eq!(g.written(), "one\r");
    assert_eq!(g.held(), 1);
}

#[test]
fn a_terminal_without_osc7501_is_still_not_held() {
    let mut g = G::plain();
    g.type_a();
    g.deliver("one");
    g.deliver("two");
    g.app.sync_deliveries(Instant::now() + ENTER_WAIT);
    g.app.sync_deliveries(Instant::now() + ENTER_WAIT * 2);
    assert_eq!(g.written(), "aone\rtwo\r");
    assert_eq!(g.held(), 0);
}

#[test]
fn a_composition_holds_the_active_terminal() {
    let mut g = G::new();
    g.app.begin_composition();
    g.deliver("hello");
    assert_eq!(g.written(), "");
    assert_eq!(g.held(), 1);
    g.app.end_composition();
    g.step();
    assert_eq!(g.written(), "hello");
}

#[test]
fn a_composition_in_another_terminal_does_not_hold() {
    let mut g = G::new();
    let (other, _other_fake) = g.app.test_seed_fake_session();
    assert_eq!(g.app.state().active_terminal, Some(other));
    g.app.begin_composition();
    assert!(g.app.composition().is_some());
    g.deliver("hello");
    assert_eq!(g.written(), "hello");
}

#[test]
fn a_composition_without_osc7501_does_not_hold() {
    let mut g = G::plain();
    g.app.begin_composition();
    g.deliver("hello");
    assert_eq!(g.written(), "hello");
}

#[test]
fn a_committed_composition_is_input() {
    let mut g = G::new();
    g.app.begin_composition();
    g.app.commit_composition("あ".into());
    g.deliver("hello");
    assert_eq!(g.written(), "あ");
    assert_eq!(g.held(), 1);
}

#[test]
fn a_persons_paste_is_input() {
    let mut g = G::new();
    g.app.send_as_paste("draft");
    g.deliver("hello");
    assert_eq!(g.written(), "draft");
    assert_eq!(g.held(), 1);
}

#[test]
fn deliver_held_now_writes_the_held_message() {
    let mut g = G::new();
    g.type_a();
    g.deliver("hello");
    assert!(g.app.deliver_held_now(g.tid));
    assert_eq!(g.written(), "ahello");
    assert!(!g.app.deliver_held_now(g.tid));
}

#[test]
fn held_deliveries_counts_two() {
    let mut g = G::new();
    g.type_a();
    g.deliver("one");
    g.deliver("two");
    assert_eq!(g.held(), 2);
}

#[test]
fn the_eighth_delivery_releases_the_hold() {
    let mut g = G::new();
    g.type_a();
    for i in 0..7 {
        g.deliver(&format!("m{i}"));
    }
    assert_eq!(g.written(), "a");
    assert_eq!(g.held(), 7);
    g.deliver("m7");
    assert_eq!(g.written(), "am0");
}

#[test]
fn the_hold_is_asked_again_after_every_paste() {
    let mut g = G::new();
    g.join(false);
    g.type_a();
    g.deliver_as("one", DeliverySource::Message, false);
    g.deliver_as("two", DeliverySource::Message, false);
    let at = g
        .app
        .frame_deadlines
        .deadline_of(DeadlineKind::Delivery)
        .expect("armed");
    g.app.sync_deliveries(at);
    assert_eq!(g.written(), "aone");
}

#[test]
fn a_large_message_behind_a_small_held_one_is_not_lost() {
    let mut g = G::new();
    g.type_a();
    assert_eq!(g.deliver_sized(60 * 1024), Enqueued::Queued);
    assert_eq!(g.written(), "a");
    assert_eq!(g.deliver_sized(200 * 1024), Enqueued::Queued);
    // The hold is off: the small one is written, the large one follows its Enter.
    assert_eq!(g.written().len(), 1 + 60 * 1024);
    assert_eq!(g.held(), 0);
}

#[test]
fn a_full_queue_with_nothing_held_still_refuses() {
    let mut g = G::new();
    // A gated queue waits for the terminal, not for input.
    g.app.gate_terminal(g.tid, Instant::now());
    assert_eq!(g.deliver_sized(60 * 1024), Enqueued::Queued);
    assert_eq!(g.deliver_sized(200 * 1024), Enqueued::Full);
    assert_eq!(g.written(), "");
}

/// A terminal whose program reported `done`: the waiting mark of an OSC 7501
/// terminal that looking or a reply clears.
fn waiting_terminal() -> G {
    let mut g = G::new();
    g.osc("done");
    g.app.test_run_notification_syncs();
    assert!(g.app.state().attention.contains_key(&g.tid), "waiting");
    g
}

fn remote(g: &mut G, action: InputAction) -> InputOutcome {
    remote_from(g, 1, action)
}

fn remote_from(g: &mut G, subscriber: u64, action: InputAction) -> InputOutcome {
    let input = IncomingInput {
        subscriber,
        host: "viewer".into(),
        instance: [9; 16],
        seq: 1,
        terminal: g.tid.into_uuid().into_bytes(),
        action,
        epoch: 0,
    };
    g.app.apply_remote_input(g.pid, &input)
}

#[test]
fn a_held_reply_does_not_acknowledge_the_wait_until_it_is_written() {
    let mut g = waiting_terminal();
    // The person is composing there, so the reply is held.
    g.app.begin_composition();
    let outcome = remote(&mut g, InputAction::Text("yes".into()));
    assert_eq!(outcome, InputOutcome::Delivered);
    assert_eq!(g.held(), 1);
    assert!(g.app.state().attention.contains_key(&g.tid), "not written");
    g.app.end_composition();
    g.step();
    assert_eq!(g.written(), "yes");
    assert!(!g.app.state().attention.contains_key(&g.tid), "written");
}

#[test]
fn a_reply_written_at_once_acknowledges_the_wait() {
    let mut g = waiting_terminal();
    remote(&mut g, InputAction::Text("yes".into()));
    assert_eq!(g.written(), "yes");
    assert!(!g.app.state().attention.contains_key(&g.tid));
}

#[test]
fn a_remote_page_key_does_not_hold() {
    let mut g = G::new();
    for key in [InputKey::PageUp, InputKey::PageDown] {
        assert_eq!(
            remote(&mut g, InputAction::Key(key)),
            InputOutcome::Delivered
        );
    }
    g.deliver("hello");
    assert_eq!(g.written(), "\x1b[5~\x1b[6~hello");
    assert_eq!(g.held(), 0);
}
