//! v0.5.17 Task 5: what the publisher does with a reply typed on a viewing
//! machine (check, inject, acknowledge the wait, answer).

use crate::state::project::ProjectPasscode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::mirror::{InputAction, InputKey, InputOutcome, MirrorFrame};
use noriba_pty::FakePty;
use noriba_viewer::protocol::IpcRequest;

use crate::app::App;
use crate::app::deliveries::Enqueued;
use crate::app::delivery_queue::{Delivery, DeliverySource, MAX_QUEUED_DELIVERIES};
use crate::messaging::mirror_test_client::TestMirrorClient;
use crate::messaging::remote_input::IncomingInput;
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::project::TerminalStatus;

const PASS: &str = "input-pass";
/// Past the Enter of every text these tests deliver (`enter_delay` of under 350 characters).
const ENTER_WAIT: Duration = Duration::from_secs(1);

type Fake = Arc<Mutex<FakePty>>;

struct Fx {
    app: App,
    pid: ProjectId,
    tid: TerminalId,
    fake: Fake,
}

fn join(app: &mut App, tid: TerminalId, auto_enter: bool, share_screen: bool) {
    let resp = app.handle_ipc_request(IpcRequest::MsgJoin {
        terminal: tid.into_uuid().to_string(),
        role: "dev".into(),
        desc: None,
        auto_enter,
        raw: false,
        share_screen,
    });
    assert!(resp.ok, "{resp:?}");
}

fn fx_with(auto_enter: bool, share_screen: bool) -> Fx {
    let mut app = App::new_test_app().unwrap();
    let pid = app.state().active_project.expect("seeded project");
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .passcode = ProjectPasscode::set_in_store(PASS);
    let (tid, fake) = app.test_seed_fake_session();
    join(&mut app, tid, auto_enter, share_screen);
    Fx {
        app,
        pid,
        tid,
        fake,
    }
}

fn fx() -> Fx {
    fx_with(true, true)
}

fn uuid(tid: TerminalId) -> [u8; 16] {
    tid.into_uuid().into_bytes()
}

fn incoming(seq: u64, terminal: [u8; 16], action: InputAction) -> IncomingInput {
    IncomingInput {
        subscriber: 1,
        host: "viewer".into(),
        instance: [9; 16],
        seq,
        terminal,
        action,
        epoch: 0,
    }
}

impl Fx {
    fn host(&self) -> &crate::messaging::MessagingHost {
        self.app.messaging_hosts().get(&self.pid).expect("host")
    }

    fn push(&self, seq: u64, terminal: [u8; 16], action: InputAction) {
        self.host()
            .test_push_remote_input(incoming(seq, terminal, action));
    }

    /// Push one input for `self.tid`, run Phase A's sync, return the bytes
    /// the PTY got because of it.
    fn send(&mut self, action: InputAction) -> Vec<u8> {
        let before = self.written().len();
        self.push(1, uuid(self.tid), action);
        self.app.sync_remote_input();
        self.written()[before..].to_vec()
    }

    /// Like `send`, then step the delivery queue to `ENTER_WAIT` later: the
    /// Enter of a reply is its own write after the paste (#288).
    fn send_and_enter(&mut self, action: InputAction) -> Vec<u8> {
        let before = self.written().len();
        self.push(1, uuid(self.tid), action);
        self.app.sync_remote_input();
        self.app.sync_deliveries(Instant::now() + ENTER_WAIT);
        self.written()[before..].to_vec()
    }

    fn written(&self) -> Vec<u8> {
        self.fake.lock().unwrap().outgoing().to_vec()
    }

    fn feed(&mut self, bytes: &[u8]) {
        self.fake.lock().unwrap().push_incoming(bytes);
        self.app.test_pump_all_sessions();
    }
}

#[test]
fn key_up_follows_the_terminals_cursor_key_mode() {
    let mut f = fx();
    assert_eq!(f.send(InputAction::Key(InputKey::Up)), b"\x1b[A");
    f.feed(b"\x1b[?1h");
    assert_eq!(f.send(InputAction::Key(InputKey::Up)), b"\x1bOA");
}

#[test]
fn text_is_pasted_with_enter_after_the_bracket() {
    let mut f = fx();
    f.feed(b"\x1b[?2004h");
    assert_eq!(
        f.send_and_enter(InputAction::Text("プッシュしてください".into())),
        "\x1b[200~プッシュしてください\x1b[201~\r".as_bytes()
    );
    let mut g = fx();
    assert_eq!(
        g.send_and_enter(InputAction::Text("プッシュしてください".into())),
        "プッシュしてください\r".as_bytes()
    );
}

#[test]
fn text_line_breaks_become_spaces_on_the_publisher() {
    let mut f = fx();
    assert_eq!(f.send_and_enter(InputAction::Text("a\nb".into())), b"a b\r");
}

#[test]
fn a_manual_join_still_gets_enter() {
    let mut f = fx_with(false, true);
    assert_eq!(f.send_and_enter(InputAction::Text("ok".into())), b"ok\r");
}

#[test]
fn text_that_is_empty_after_cleaning_is_refused_and_sends_nothing() {
    let mut f = fx();
    let input = incoming(1, uuid(f.tid), InputAction::Text("\x1b".into()));
    assert_eq!(
        f.app.apply_remote_input(f.pid, &input),
        InputOutcome::Refused
    );
    assert!(f.written().is_empty());
}

#[test]
fn inputs_for_terminals_that_may_not_take_them_are_refused() {
    let mut f = fx();
    let (unjoined, unjoined_fake) = f.app.test_seed_fake_session_inactive();
    let (hidden, hidden_fake) = f.app.test_seed_fake_session_inactive();
    join(&mut f.app, hidden, true, false);
    // A terminal joined to another project's host.
    let (other_pid, other_tid, other_fake) = f.app.test_add_project_with_fake_terminal();
    f.app
        .state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == other_pid)
        .unwrap()
        .passcode = ProjectPasscode::set_in_store("second-passcode-1");
    join(&mut f.app, other_tid, true, true);
    // A joined terminal whose shell has exited.
    let (dead, dead_fake) = f.app.test_seed_fake_session_inactive();
    join(&mut f.app, dead, true, true);
    f.app.state_mut().find_terminal_mut(dead).unwrap().status = TerminalStatus::Dead {
        exit_code: Some(0),
        signal: None,
    };

    let cases = [
        (uuid(unjoined), InputOutcome::NotJoined),
        ([9; 16], InputOutcome::NotJoined),
        (uuid(hidden), InputOutcome::NotJoined),
        // The active project's host does not know the other project's terminal.
        (uuid(other_tid), InputOutcome::NotJoined),
        (uuid(dead), InputOutcome::NotRunning),
    ];
    for (id, expected) in cases {
        for key in [
            InputKey::Enter,
            InputKey::Backspace,
            InputKey::Delete,
            InputKey::Home,
            InputKey::End,
        ] {
            let input = incoming(1, id, InputAction::Key(key));
            assert_eq!(f.app.apply_remote_input(f.pid, &input), expected);
        }
        let text = incoming(2, id, InputAction::Text("hi".into()));
        assert_eq!(f.app.apply_remote_input(f.pid, &text), expected);
    }
    for fake in [unjoined_fake, hidden_fake, other_fake, dead_fake] {
        assert!(fake.lock().unwrap().outgoing().is_empty());
    }
    assert!(f.written().is_empty());
}

#[test]
fn a_delivered_reply_clears_a_claude_code_wait() {
    let mut f = fx();
    f.app.set_window_active_for_test(true);
    f.feed(b"\x1b]0;\xe2\x9c\xb3 Claude Code\x07");
    f.app.test_run_notification_syncs();
    assert!(f.app.state().attention.contains_key(&f.tid), "waiting");
    f.send(InputAction::Key(InputKey::Enter));
    assert!(
        !f.app.state().attention.contains_key(&f.tid),
        "the reply answered the wait"
    );
}

#[test]
fn edit_keys_reach_the_pty_as_keys() {
    let mut f = fx();
    assert_eq!(f.send(InputAction::Key(InputKey::Backspace)), vec![0x7f]);
    assert_eq!(f.send(InputAction::Key(InputKey::Delete)), b"\x1b[3~");
    assert_eq!(f.send(InputAction::Key(InputKey::Home)), b"\x1b[H");
    assert_eq!(f.send(InputAction::Key(InputKey::End)), b"\x1b[F");
}

#[test]
fn an_edit_key_acknowledges_the_wait_like_the_other_app_keys() {
    for key in [
        InputKey::Backspace,
        InputKey::Delete,
        InputKey::Home,
        InputKey::End,
    ] {
        let mut f = fx();
        f.app.set_window_active_for_test(true);
        f.feed(b"\x1b]0;\xe2\x9c\xb3 Claude Code\x07");
        f.app.test_run_notification_syncs();
        assert!(
            f.app.state().attention.contains_key(&f.tid),
            "{key:?}: waiting"
        );
        f.send(InputAction::Key(key));
        assert!(
            !f.app.state().attention.contains_key(&f.tid),
            "{key:?} answered the wait"
        );
    }
}

#[test]
fn a_reply_to_a_background_terminal_leaves_the_active_ones_blink_alone() {
    let mut f = fx();
    let (bg, _bg_fake) = f.app.test_seed_fake_session_inactive();
    join(&mut f.app, bg, true, true);
    f.app.toggle_blink();
    assert!(!f.app.blink_visible());
    assert!(f.app.frame_deadlines.earliest().is_none());

    f.push(1, uuid(bg), InputAction::Key(InputKey::Enter));
    f.app.sync_remote_input();
    assert!(!f.app.blink_visible(), "no blink restart");
    assert!(
        f.app.frame_deadlines.earliest().is_none(),
        "no EchoFallback for a background terminal"
    );

    // The same reply to the active terminal does both.
    f.push(2, uuid(f.tid), InputAction::Key(InputKey::Enter));
    f.app.sync_remote_input();
    assert!(f.app.blink_visible());
    assert!(f.app.frame_deadlines.earliest().is_some());
}

fn connect(app: &App) -> TestMirrorClient {
    let host = app.messaging_hosts().values().next().expect("a host");
    let key = MasterKey::derive(host.project_name(), PASS);
    TestMirrorClient::connect_with_version(host.listener_port(), &key, [7; 16], "0.5.17")
}

fn wait_for_viewer(app: &App) {
    let host = app.messaging_hosts().values().next().unwrap();
    let end = Instant::now() + Duration::from_secs(3);
    while host.viewers() == 0 {
        assert!(Instant::now() < end, "the subscriber never registered");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn is_result(f: &MirrorFrame) -> bool {
    matches!(f, MirrorFrame::InputResult { .. })
}

#[test]
fn every_input_gets_exactly_one_result() {
    let mut f = fx();
    let mut c = connect(&f.app);
    wait_for_viewer(&f.app);
    let t = uuid(f.tid);
    // The reader only takes input for a terminal the viewer asked a screen for.
    c.send(&MirrorFrame::Wants { terminals: vec![t] });
    let end = Instant::now() + Duration::from_secs(30);
    while f.host().mirror_wants().is_empty() {
        assert!(Instant::now() < end, "the Wants never arrived");
        std::thread::sleep(Duration::from_millis(10));
    }
    for (seq, terminal, action) in [
        (10, t, InputAction::Key(InputKey::Enter)),
        (11, [9; 16], InputAction::Key(InputKey::Enter)),
        (12, t, InputAction::Text("\x1b".into())),
    ] {
        c.send(&MirrorFrame::Input {
            seq,
            terminal,
            action,
        });
    }
    let mut got = Vec::new();
    let end = Instant::now() + Duration::from_secs(30);
    while got.len() < 3 {
        assert!(Instant::now() < end, "only {got:?} came back");
        f.app.sync_remote_input();
        if let Some(MirrorFrame::InputResult { seq, outcome }) =
            c.wait_for(Duration::from_millis(50), is_result)
        {
            got.push((seq, outcome));
        }
    }
    // The reader answers a stranger's id at once, so the order may differ.
    got.sort_by_key(|(seq, _)| *seq);
    assert_eq!(
        got,
        vec![
            (10, InputOutcome::Delivered),
            (11, InputOutcome::NotJoined),
            (12, InputOutcome::Refused),
        ]
    );
    f.app.sync_remote_input();
    assert!(
        c.wait_for(Duration::from_millis(300), is_result).is_none(),
        "no fourth result"
    );
}

#[test]
fn page_up_and_down_send_escape_sequences_to_pty() {
    let mut f = fx();
    assert_eq!(f.send(InputAction::Key(InputKey::PageUp)), b"\x1b[5~");
    assert_eq!(f.send(InputAction::Key(InputKey::PageDown)), b"\x1b[6~");
}

#[test]
fn scroll_up_and_down_scroll_session_without_sending_to_pty() {
    let mut f = fx();
    for i in 0..50 {
        f.feed(format!("line {i}\r\n").as_bytes());
    }
    assert!(!f.app.sessions.get(&f.tid).unwrap().is_scrolled());

    let bytes = f.send(InputAction::Key(InputKey::ScrollUp));
    assert!(bytes.is_empty(), "ScrollUp must not write to PTY");
    assert!(
        f.app.sessions.get(&f.tid).unwrap().is_scrolled(),
        "session must be scrolled"
    );

    let bytes = f.send(InputAction::Key(InputKey::ScrollDown));
    assert!(bytes.is_empty(), "ScrollDown must not write to PTY");
}

#[test]
fn scroll_and_page_keys_do_not_clear_wait_mark() {
    let mut f = fx();
    f.app.set_window_active_for_test(true);
    f.feed(b"\x1b]0;\xe2\x9c\xb3 Claude Code\x07");
    f.app.test_run_notification_syncs();
    assert!(f.app.state().attention.contains_key(&f.tid), "waiting");

    for key in [
        InputKey::PageUp,
        InputKey::PageDown,
        InputKey::ScrollUp,
        InputKey::ScrollDown,
    ] {
        f.send(InputAction::Key(key));
        assert!(
            f.app.state().attention.contains_key(&f.tid),
            "{key:?} should not clear wait mark"
        );
    }

    f.send(InputAction::Key(InputKey::Enter));
    assert!(
        !f.app.state().attention.contains_key(&f.tid),
        "enter cleared the wait"
    );
}

#[test]
fn a_reply_text_is_pasted_first_and_entered_later() {
    let mut f = fx();
    let input = incoming(1, uuid(f.tid), InputAction::Text("go".into()));
    assert_eq!(
        f.app.apply_remote_input(f.pid, &input),
        InputOutcome::Delivered
    );
    assert_eq!(f.written(), b"go".to_vec());
    f.app.sync_deliveries(Instant::now() + ENTER_WAIT);
    assert_eq!(f.written(), b"go\r".to_vec());
}

#[test]
fn a_reply_to_a_full_queue_is_refused() {
    let mut f = fx();
    // A gated queue holds everything pushed to it, so nothing drains.
    f.app.gate_terminal(f.tid, Instant::now());
    for _ in 0..MAX_QUEUED_DELIVERIES {
        let d = Delivery {
            text: "x".into(),
            enter: false,
            allow_newlines: false,
            source: DeliverySource::Message,
        };
        assert_eq!(f.app.enqueue_delivery(f.tid, d), Enqueued::Queued);
    }
    let input = incoming(1, uuid(f.tid), InputAction::Text("one more".into()));
    assert_eq!(
        f.app.apply_remote_input(f.pid, &input),
        InputOutcome::Refused
    );
    assert!(f.written().is_empty());
}

#[test]
fn a_reply_to_a_dead_terminal_is_not_running() {
    let mut f = fx();
    f.app.state_mut().find_terminal_mut(f.tid).unwrap().status = TerminalStatus::Dead {
        exit_code: Some(0),
        signal: None,
    };
    let input = incoming(1, uuid(f.tid), InputAction::Text("go".into()));
    assert_eq!(
        f.app.apply_remote_input(f.pid, &input),
        InputOutcome::NotRunning
    );
    assert!(f.written().is_empty());
}
