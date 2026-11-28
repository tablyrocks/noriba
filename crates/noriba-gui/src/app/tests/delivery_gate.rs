//! #288: a terminal opened with a command holds its deliveries until it is
//! ready for input (bracketed paste on and quiet for `READY_QUIET`), or until
//! `GATE_TIMEOUT`. Times are passed in explicitly; nothing here sleeps.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_pty::FakePty;
use noriba_viewer::protocol::IpcRequest;

use crate::app::delivery_queue::{
    Delivery, DeliverySource, ENTER_DELAY, GATE_TIMEOUT, READY_QUIET,
};
use crate::app::{App, DeadlineKind};
use crate::state::ids::TerminalId;
use crate::state::shell_choice::available_picker_shells;

const BRACKETED_PASTE_ON: &[u8] = b"\x1b[?2004h";

struct G {
    app: App,
    caller: TerminalId,
}

impl G {
    fn new() -> Self {
        let mut app = App::new_test_app().unwrap();
        app.enable_fake_spawn_for_test();
        let shell = available_picker_shells()[0].shell;
        let caller = app.spawn_terminal(shell).expect("caller");
        Self { app, caller }
    }

    /// `terminal open` from the caller, with or without a command.
    fn open(&mut self, command: &[&str]) -> TerminalId {
        let resp = self.app.handle_ipc_request(IpcRequest::TerminalOpen {
            terminal: self.caller.into_uuid().to_string(),
            shell: None,
            cwd: None,
            command: command.iter().map(|s| s.to_string()).collect(),
            close_on_exit: false,
            role: None,
            desc: None,
            auto_enter: true,
            raw: true,
            share_screen: true,
            background: true,
        });
        assert!(resp.ok, "{resp:?}");
        resp.data.unwrap().parse().unwrap()
    }

    fn pty(&self) -> Arc<Mutex<FakePty>> {
        self.app.test_fake_spawns().last().unwrap().pty.clone()
    }

    fn written(&self) -> Vec<u8> {
        self.pty().lock().unwrap().outgoing().to_vec()
    }

    fn deliver(&mut self, tid: TerminalId, text: &str, source: DeliverySource) {
        let d = Delivery {
            text: text.into(),
            enter: true,
            allow_newlines: true,
            source,
        };
        self.app.enqueue_delivery(tid, d);
    }

    /// The terminal turned bracketed paste on and printed at `at`.
    fn print_at(&mut self, tid: TerminalId, at: Instant) {
        self.pty().lock().unwrap().push_incoming(BRACKETED_PASTE_ON);
        self.app.test_pump_all_sessions();
        self.app.note_delivery_output(tid, at);
    }
}

#[test]
fn a_terminal_opened_without_a_command_is_not_gated() {
    let mut g = G::new();
    let tid = g.open(&[]);
    g.deliver(tid, "hi", DeliverySource::Message);
    assert_eq!(g.written(), b"hi".to_vec());
}

#[test]
fn a_terminal_spawned_from_the_gui_is_not_gated() {
    let mut g = G::new();
    let shell = available_picker_shells()[0].shell;
    let tid = g.app.spawn_terminal(shell).expect("gui terminal");
    g.deliver(tid, "hi", DeliverySource::Message);
    assert_eq!(g.written(), b"hi".to_vec());
}

#[test]
fn a_gated_terminal_arms_the_delivery_deadline() {
    let mut g = G::new();
    let before = Instant::now();
    g.open(&["echo", "hi"]);
    let at = g
        .app
        .frame_deadlines
        .deadline_of(DeadlineKind::Delivery)
        .expect("armed");
    // Bracketed paste is off: the ready time is the gate timeout.
    assert!(at >= before + GATE_TIMEOUT && at <= Instant::now() + GATE_TIMEOUT);
}

#[test]
fn a_held_message_is_written_after_the_ready_time_then_entered() {
    let mut g = G::new();
    let tid = g.open(&["echo", "hi"]);
    g.deliver(tid, "hi", DeliverySource::Message);
    let now = Instant::now();
    g.app.sync_deliveries(now + Duration::from_secs(5));
    assert!(g.written().is_empty(), "not ready: no bracketed paste yet");

    let t_out = now + Duration::from_secs(6);
    g.print_at(tid, t_out);
    g.app
        .sync_deliveries(t_out + READY_QUIET - Duration::from_millis(1));
    assert!(g.written().is_empty(), "999 ms of quiet is not enough");
    g.app.sync_deliveries(t_out + READY_QUIET);
    assert_eq!(g.written(), b"\x1b[200~hi\x1b[201~".to_vec());
    g.app.sync_deliveries(t_out + READY_QUIET + ENTER_DELAY);
    assert_eq!(g.written(), b"\x1b[200~hi\x1b[201~\r".to_vec());
}

#[test]
fn a_held_message_is_written_after_30_s_without_bracketed_paste() {
    let mut g = G::new();
    let tid = g.open(&["echo", "hi"]);
    g.deliver(tid, "hi", DeliverySource::Message);
    let now = Instant::now();
    g.app
        .sync_deliveries(now + GATE_TIMEOUT - Duration::from_secs(2));
    assert!(g.written().is_empty());
    g.app
        .sync_deliveries(now + GATE_TIMEOUT + Duration::from_secs(1));
    assert_eq!(g.written(), b"hi".to_vec());
}

#[test]
fn leaving_messaging_drops_a_held_message() {
    let mut g = G::new();
    let tid = g.open(&["echo", "hi"]);
    g.deliver(tid, "hi", DeliverySource::Message);
    let resp = g.app.handle_ipc_request(IpcRequest::MsgLeave {
        terminal: tid.into_uuid().to_string(),
    });
    assert!(resp.ok, "{resp:?}");
    let t_out = Instant::now() + Duration::from_secs(2);
    g.print_at(tid, t_out);
    g.app.sync_deliveries(t_out + READY_QUIET + ENTER_DELAY);
    assert!(g.written().is_empty());
}

#[test]
fn closing_a_gated_terminal_drops_its_queue() {
    let mut g = G::new();
    let tid = g.open(&["echo", "hi"]);
    assert!(g.app.deliveries.contains_key(&tid));
    g.app.close_terminal(tid);
    assert!(!g.app.deliveries.contains_key(&tid));
}

#[test]
fn output_from_a_gated_terminal_moves_its_ready_time() {
    let mut g = G::new();
    let tid = g.open(&["echo", "hi"]);
    let t_out = Instant::now() + Duration::from_secs(2);
    g.print_at(tid, t_out);
    g.app.sync_deliveries(Instant::now());
    assert_eq!(
        g.app.frame_deadlines.deadline_of(DeadlineKind::Delivery),
        Some(t_out + READY_QUIET)
    );
    // More output pushes it back.
    let later = t_out + Duration::from_millis(500);
    g.app.note_delivery_output(tid, later);
    g.app.sync_deliveries(Instant::now());
    assert_eq!(
        g.app.frame_deadlines.deadline_of(DeadlineKind::Delivery),
        Some(later + READY_QUIET)
    );
}
