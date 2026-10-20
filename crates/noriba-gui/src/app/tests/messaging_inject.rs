//! Receiver-side injection (v0.5.4 Gate 2 review, C5 / C6): a message is
//! injected only into the terminal whose exact id it names, through the same
//! bracketed-paste path as a clipboard paste, with Enter appended after the
//! closing bracket only when the receiver's auto-enter is on and the sender
//! did not say `--no-enter`. Messages arrive over the real loopback listener.
//! Since v0.5.7 a default join pastes the sender header first; the addressing
//! tests join with --raw so the bytes stay the bare text, and the header tests
//! at the end cover the default.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::net::send_message;
use noriba_messaging::protocol::MessagePayload;
use noriba_pty::FakePty;
use noriba_viewer::protocol::IpcRequest;

use crate::app::App;
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::project::TerminalStatus;
use crate::state::shell_choice::available_picker_shells;

const PASSCODE: &str = "inject-pass";

/// The Enter key's byte on both OSes (what `noriba_input::encode` sends for
/// Enter); LF would be noriba's "insert newline" and is never appended.
const ENTER: &[u8] = b"\r";

struct Fixture {
    app: App,
    pid: ProjectId,
    t1: TerminalId,
    t2: TerminalId,
}

impl Fixture {
    fn new() -> Self {
        let mut app = App::new_test_app().unwrap();
        app.enable_fake_spawn_for_test();
        let pid = app.state().active_project.expect("seeded project");
        app.state_mut()
            .projects
            .iter_mut()
            .find(|p| p.id == pid)
            .unwrap()
            .passcode = Some(PASSCODE.into());
        let shell = available_picker_shells()[0].shell;
        let t1 = app.spawn_terminal(shell).expect("t1");
        let t2 = app.spawn_terminal(shell).expect("t2");
        Self { app, pid, t1, t2 }
    }

    fn pty(&self, index: usize) -> Arc<Mutex<FakePty>> {
        self.app.test_fake_spawns()[index].pty.clone()
    }

    /// Join with the sender header on (the default of `msg join`).
    fn join(&mut self, tid: TerminalId, role: &str, auto_enter: bool) {
        self.join_with(tid, role, auto_enter, false);
    }

    /// Join with `--raw`: deliveries are pasted as the bare text.
    fn join_raw(&mut self, tid: TerminalId, role: &str, auto_enter: bool) {
        self.join_with(tid, role, auto_enter, true);
    }

    fn join_with(&mut self, tid: TerminalId, role: &str, auto_enter: bool, raw: bool) {
        let resp = self.app.handle_ipc_request(IpcRequest::MsgJoin {
            terminal: tid.into_uuid().to_string(),
            role: role.into(),
            desc: None,
            auto_enter,
            raw,
            share_screen: true,
        });
        assert!(resp.ok, "{resp:?}");
    }

    /// Deliver `payload` to this app's host over loopback, as a peer would.
    fn deliver(&self, payload: MessagePayload) {
        let host = &self.app.messaging_hosts()[&self.pid];
        let addr = format!("127.0.0.1:{}", host.listener_port())
            .parse()
            .unwrap();
        let key = MasterKey::derive(host.project_name(), PASSCODE);
        send_message(addr, &key, &payload, Duration::from_secs(3)).expect("deliver");
    }

    /// Run Phase A's injection until `done` holds or 3 s pass.
    fn pump_until(&mut self, done: impl Fn(&Self) -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            self.app.sync_messaging_incoming();
            if done(self) {
                return true;
            }
            if Instant::now() > deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Run Phase A's injection for a while and return what reached each PTY.
    fn settle(&mut self) -> (Vec<u8>, Vec<u8>) {
        let deadline = Instant::now() + Duration::from_millis(400);
        while Instant::now() < deadline {
            self.app.sync_messaging_incoming();
            std::thread::sleep(Duration::from_millis(10));
        }
        (outgoing(&self.pty(0)), outgoing(&self.pty(1)))
    }
}

fn outgoing(pty: &Mutex<FakePty>) -> Vec<u8> {
    pty.lock().unwrap().outgoing().to_vec()
}

fn to(tid: TerminalId, content: &str) -> MessagePayload {
    MessagePayload::new("PEER", Some(tid.into_uuid().to_string()), None, content)
}

#[test]
fn a_message_addressed_by_exact_id_reaches_only_that_terminal() {
    let mut f = Fixture::new();
    f.join_raw(f.t1, "dev", true);
    f.join_raw(f.t2, "dev", true);

    f.deliver(to(f.t1, "echo hi"));

    assert!(f.pump_until(|f| !outgoing(&f.pty(0)).is_empty()));
    let (one, two) = f.settle();
    assert_eq!(one, [b"echo hi", ENTER].concat());
    assert!(
        two.is_empty(),
        "the other terminal of the same role got {two:?}"
    );
}

#[test]
fn the_id_match_is_case_insensitive() {
    let mut f = Fixture::new();
    f.join_raw(f.t1, "dev", true);
    let upper = f.t1.into_uuid().to_string().to_uppercase();

    f.deliver(MessagePayload::new("PEER", Some(upper), None, "ls"));

    assert!(f.pump_until(|f| !outgoing(&f.pty(0)).is_empty()));
    assert_eq!(outgoing(&f.pty(0)), [b"ls", ENTER].concat());
}

#[test]
fn a_role_only_message_is_not_injected() {
    let mut f = Fixture::new();
    f.join_raw(f.t1, "dev", true);
    f.join_raw(f.t2, "dev", true);

    // Roles are resolved by the sender; the receiver trusts only exact ids.
    f.deliver(MessagePayload::new(
        "PEER",
        None,
        Some("dev".into()),
        "rm -rf ~",
    ));

    let (one, two) = f.settle();
    assert!(one.is_empty() && two.is_empty(), "{one:?} / {two:?}");
}

#[test]
fn an_id_prefix_or_substring_is_not_injected() {
    let mut f = Fixture::new();
    f.join_raw(f.t1, "dev", true);
    let id = f.t1.into_uuid().to_string();

    f.deliver(MessagePayload::new(
        "PEER",
        Some(id[..8].into()),
        None,
        "ls",
    ));
    f.deliver(MessagePayload::new(
        "PEER",
        Some(id[9..13].into()),
        None,
        "ls",
    ));

    let (one, _) = f.settle();
    assert!(one.is_empty(), "{one:?}");
}

/// Gate 2 re-review A: a LAN peer that knows only the broadcast project
/// hash can advertise one of our joined ids under any role, so a
/// role-addressed send carries the role it asked for and the receiver
/// checks it against the role the terminal really joined with.
#[test]
fn a_message_naming_a_role_the_terminal_did_not_join_is_not_injected() {
    let mut f = Fixture::new();
    f.join_raw(f.t1, "worker", true);
    let id = f.t1.into_uuid().to_string();

    f.deliver(MessagePayload::new(
        "PEER",
        Some(id.clone()),
        Some("manager".into()),
        "cargo clean",
    ));
    let (one, two) = f.settle();
    assert!(one.is_empty() && two.is_empty(), "{one:?} / {two:?}");

    // The role the terminal joined with, compared case-insensitively, is
    // accepted; a message without a role (addressed by id) stays accepted.
    f.deliver(MessagePayload::new(
        "PEER",
        Some(id.clone()),
        Some("WORKER".into()),
        "sentinel-role",
    ));
    assert!(f.pump_until(|f| {
        outgoing(&f.pty(0))
            .windows(13)
            .any(|w| w == b"sentinel-role")
    }));
    f.deliver(MessagePayload::new("PEER", Some(id), None, "sentinel-id"));
    assert!(f.pump_until(|f| outgoing(&f.pty(0)).windows(11).any(|w| w == b"sentinel-id")));
    assert!(outgoing(&f.pty(1)).is_empty());
}

#[test]
fn a_terminal_that_did_not_join_gets_nothing() {
    let mut f = Fixture::new();
    f.join_raw(f.t1, "dev", true);

    f.deliver(to(f.t2, "ls"));

    let (one, two) = f.settle();
    assert!(one.is_empty() && two.is_empty(), "{one:?} / {two:?}");
}

#[test]
fn auto_enter_off_pastes_inside_brackets_without_enter() {
    let mut f = Fixture::new();
    f.join_raw(f.t1, "dev", false);
    f.pty(0).lock().unwrap().push_incoming(b"\x1b[?2004h");

    // Embedded newlines must not execute anything on a receiver that did not
    // opt into auto-enter: the shell sees one bracketed paste.
    f.deliver(to(f.t1, "line one\nline two\n"));

    assert!(f.pump_until(|f| !outgoing(&f.pty(0)).is_empty()));
    assert_eq!(
        outgoing(&f.pty(0)),
        b"\x1b[200~line one\nline two\n\x1b[201~".to_vec()
    );
}

#[test]
fn auto_enter_on_appends_enter_after_the_closing_bracket() {
    let mut f = Fixture::new();
    f.join_raw(f.t1, "dev", true);
    f.pty(0).lock().unwrap().push_incoming(b"\x1b[?2004h");

    f.deliver(to(f.t1, "cargo test"));

    assert!(f.pump_until(|f| !outgoing(&f.pty(0)).is_empty()));
    assert_eq!(
        outgoing(&f.pty(0)),
        [b"\x1b[200~cargo test\x1b[201~".as_slice(), ENTER].concat()
    );
}

#[test]
fn no_enter_from_the_sender_wins_over_auto_enter() {
    let mut f = Fixture::new();
    f.join_raw(f.t1, "dev", true);

    let mut payload = to(f.t1, "cargo test");
    payload.no_enter = true;
    f.deliver(payload);

    assert!(f.pump_until(|f| !outgoing(&f.pty(0)).is_empty()));
    assert_eq!(outgoing(&f.pty(0)), b"cargo test".to_vec());
}

#[test]
fn a_dead_terminal_gets_nothing() {
    let mut f = Fixture::new();
    f.join_raw(f.t1, "dev", true);
    f.app
        .state_mut()
        .find_terminal_mut(f.t1)
        .expect("t1")
        .status = TerminalStatus::Dead {
        exit_code: Some(0),
        signal: None,
    };

    f.deliver(to(f.t1, "ls"));

    let (one, _) = f.settle();
    assert!(one.is_empty(), "{one:?}");
}

#[test]
fn a_message_cannot_close_the_paste_bracket_early() {
    let mut f = Fixture::new();
    f.join_raw(f.t1, "dev", false);
    f.pty(0).lock().unwrap().push_incoming(b"\x1b[?2004h");

    // `ESC[201~` inside the content would end the paste and let the rest run
    // line by line on a receiver with auto-enter off.
    f.deliver(to(f.t1, "echo a\x1b[201~\necho b\x07"));

    assert!(f.pump_until(|f| !outgoing(&f.pty(0)).is_empty()));
    assert_eq!(
        outgoing(&f.pty(0)),
        b"\x1b[200~echo a[201~\necho b\x1b[201~".to_vec()
    );
}

#[test]
fn a_clipboard_paste_cannot_close_the_bracket_early_either() {
    let mut f = Fixture::new();
    f.pty(0).lock().unwrap().push_incoming(b"\x1b[?2004h");
    f.app.state_mut().active_terminal = Some(f.t1);

    f.app.send_as_paste("x\x1b[201~y");

    assert_eq!(outgoing(&f.pty(0)), b"\x1b[200~xy\x1b[201~".to_vec());
}

#[test]
fn a_nested_or_eight_bit_close_sequence_cannot_escape_a_clipboard_paste() {
    let mut f = Fixture::new();
    f.pty(0).lock().unwrap().push_incoming(b"\x1b[?2004h");
    f.app.state_mut().active_terminal = Some(f.t1);

    f.app.send_as_paste("x\x1b[20\x1b[201~1~y\u{9b}201~z");

    assert_eq!(outgoing(&f.pty(0)), b"\x1b[200~xyz\x1b[201~".to_vec());
}

#[test]
fn without_bracketed_paste_a_no_enter_delivery_loses_its_line_breaks() {
    let mut f = Fixture::new();
    f.join_raw(f.t1, "dev", false);
    // No `ESC[?2004h`: the shell would run each line of a raw multi-line
    // write, so a delivery that must not execute is flattened to one line.

    f.deliver(to(f.t1, "line one\r\nline two\nline three"));

    assert!(f.pump_until(|f| !outgoing(&f.pty(0)).is_empty()));
    assert_eq!(
        outgoing(&f.pty(0)),
        b"line one line two line three".to_vec()
    );
}

#[test]
fn without_bracketed_paste_an_auto_enter_delivery_keeps_its_line_breaks() {
    let mut f = Fixture::new();
    f.join_raw(f.t1, "dev", true);

    f.deliver(to(f.t1, "a\nb"));

    assert!(f.pump_until(|f| !outgoing(&f.pty(0)).is_empty()));
    assert_eq!(outgoing(&f.pty(0)), [b"a\nb", ENTER].concat());
}

#[test]
fn a_clipboard_paste_keeps_its_line_breaks_without_bracketed_paste() {
    let mut f = Fixture::new();
    f.app.state_mut().active_terminal = Some(f.t1);

    f.app.send_as_paste("x\ny");

    assert_eq!(outgoing(&f.pty(0)), b"x\ny".to_vec());
}

// --- v0.5.7: the sender header ---

const SENDER_ID: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";

/// A payload from a joined peer: role `mac` on host `PEER`, terminal `SENDER_ID`.
fn from_peer(tid: TerminalId, content: &str) -> MessagePayload {
    let mut p = to(tid, content);
    p.sender_term = Some(SENDER_ID.into());
    p.sender_role = Some("mac".into());
    p
}

#[test]
fn a_default_join_pastes_the_sender_header_then_the_text_in_one_bracketed_paste() {
    let mut f = Fixture::new();
    f.join(f.t1, "dev", true);
    f.pty(0).lock().unwrap().push_incoming(b"\x1b[?2004h");

    f.deliver(from_peer(f.t1, "Hello, win"));

    assert!(f.pump_until(|f| !outgoing(&f.pty(0)).is_empty()));
    let expected = format!("\x1b[200~[noriba msg from mac@PEER {SENDER_ID}]\nHello, win\x1b[201~");
    assert_eq!(
        outgoing(&f.pty(0)),
        [expected.as_bytes(), ENTER].concat(),
        "one paste: header, LF, text; Enter after the closing bracket"
    );
}

#[test]
fn a_default_join_without_auto_enter_pastes_the_header_and_text_without_enter() {
    let mut f = Fixture::new();
    f.join(f.t1, "dev", false);
    f.pty(0).lock().unwrap().push_incoming(b"\x1b[?2004h");

    f.deliver(from_peer(f.t1, "Hello, win"));

    assert!(f.pump_until(|f| !outgoing(&f.pty(0)).is_empty()));
    let expected = format!("\x1b[200~[noriba msg from mac@PEER {SENDER_ID}]\nHello, win\x1b[201~");
    assert_eq!(outgoing(&f.pty(0)), expected.into_bytes());
}

#[test]
fn a_sender_without_a_role_or_id_shows_dashes_in_the_header() {
    let mut f = Fixture::new();
    f.join(f.t1, "dev", false);
    f.pty(0).lock().unwrap().push_incoming(b"\x1b[?2004h");

    f.deliver(to(f.t1, "hi")); // `to` names neither a sender terminal nor a role

    assert!(f.pump_until(|f| !outgoing(&f.pty(0)).is_empty()));
    assert_eq!(
        outgoing(&f.pty(0)),
        b"\x1b[200~[noriba msg from -@PEER -]\nhi\x1b[201~".to_vec()
    );
}

#[test]
fn a_raw_join_pastes_the_text_alone() {
    let mut f = Fixture::new();
    f.join_raw(f.t1, "dev", true);
    f.pty(0).lock().unwrap().push_incoming(b"\x1b[?2004h");

    f.deliver(from_peer(f.t1, "cargo test"));

    assert!(f.pump_until(|f| !outgoing(&f.pty(0)).is_empty()));
    assert_eq!(
        outgoing(&f.pty(0)),
        [b"\x1b[200~cargo test\x1b[201~".as_slice(), ENTER].concat()
    );
}

#[test]
fn without_bracketed_paste_a_header_delivery_that_may_not_execute_is_one_line() {
    let mut f = Fixture::new();
    f.join(f.t1, "dev", false);
    // No `ESC[?2004h`: the header's LF would be Enter to the shell, so the
    // whole delivery is flattened to one line and nothing is executed.

    f.deliver(from_peer(f.t1, "line one\nline two"));

    assert!(f.pump_until(|f| !outgoing(&f.pty(0)).is_empty()));
    assert_eq!(
        outgoing(&f.pty(0)),
        format!("[noriba msg from mac@PEER {SENDER_ID}] line one line two").into_bytes()
    );
}

#[test]
fn header_values_from_the_network_lose_control_characters() {
    let mut f = Fixture::new();
    f.join(f.t1, "dev", false);
    f.pty(0).lock().unwrap().push_incoming(b"\x1b[?2004h");

    let mut payload = from_peer(f.t1, "hi");
    payload.sender_host = "PE\x1b[31mER\n".into();
    payload.sender_role = Some("ma\x07c".into());
    f.deliver(payload);

    assert!(f.pump_until(|f| !outgoing(&f.pty(0)).is_empty()));
    let expected = format!("\x1b[200~[noriba msg from mac@PE[31mER {SENDER_ID}]\nhi\x1b[201~");
    assert_eq!(outgoing(&f.pty(0)), expected.into_bytes());
}
