//! #288: a terminal opened with a command holds its deliveries until it is
//! ready for input (bracketed paste on and quiet for `READY_QUIET`), or until
//! `GATE_TIMEOUT`. Times are passed in explicitly, except in the two tests
//! that drive the real render / paste pump (they sleep 5 ms and read the
//! clock).

use crate::state::project::ProjectPasscode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_pty::FakePty;
use noriba_viewer::protocol::IpcRequest;

use crate::app::delivery_queue::{Delivery, DeliverySource, GATE_TIMEOUT, READY_QUIET};
use crate::app::{App, DeadlineKind};
use crate::state::ids::TerminalId;
use crate::state::project::TerminalStatus;
use crate::state::shell_choice::available_picker_shells;

const BRACKETED_PASTE_ON: &[u8] = b"\x1b[?2004h";

struct G {
    app: App,
    caller: TerminalId,
}

const PASSCODE: &str = "gate-test-passcode";
/// Past the Enter of every text these tests deliver (`enter_delay` of under 350 characters).
const ENTER_WAIT: Duration = Duration::from_secs(1);

impl G {
    fn new() -> Self {
        let mut app = App::new_test_app().unwrap();
        app.enable_fake_spawn_for_test();
        let pid = app.state().active_project.expect("seeded project");
        app.state_mut()
            .projects
            .iter_mut()
            .find(|p| p.id == pid)
            .unwrap()
            .passcode = ProjectPasscode::set_in_store(PASSCODE);
        let shell = available_picker_shells()[0].shell;
        let caller = app.spawn_terminal(shell).expect("caller");
        Self { app, caller }
    }

    /// `terminal open` from the caller, with or without a command; the new
    /// terminal joins messaging as `dev` (deliveries need a join, #288).
    fn open(&mut self, command: &[&str]) -> TerminalId {
        self.open_with(command, true)
    }

    fn open_with(&mut self, command: &[&str], share_screen: bool) -> TerminalId {
        let resp = self.app.handle_ipc_request(IpcRequest::TerminalOpen {
            terminal: self.caller.into_uuid().to_string(),
            shell: None,
            cwd: None,
            command: command.iter().map(|s| s.to_string()).collect(),
            close_on_exit: false,
            role: Some("dev".into()),
            desc: None,
            auto_enter: true,
            raw: true,
            share_screen,
            background: true,
        });
        assert!(resp.ok, "{resp:?}");
        resp.data.unwrap().parse().unwrap()
    }

    fn join(&mut self, tid: TerminalId, share_screen: bool) {
        let resp = self.app.handle_ipc_request(IpcRequest::MsgJoin {
            terminal: tid.into_uuid().to_string(),
            role: "dev".into(),
            desc: None,
            auto_enter: true,
            raw: true,
            share_screen,
        });
        assert!(resp.ok, "{resp:?}");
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
    g.join(tid, true);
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
    g.app.sync_deliveries(t_out + READY_QUIET + ENTER_WAIT);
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
    g.app.sync_deliveries(t_out + READY_QUIET + ENTER_WAIT);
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

fn reply(text: &str) -> Delivery {
    Delivery {
        text: text.into(),
        enter: true,
        allow_newlines: false,
        source: DeliverySource::RemoteReply,
    }
}

fn leave(g: &mut G, tid: TerminalId) {
    let resp = g.app.handle_ipc_request(IpcRequest::MsgLeave {
        terminal: tid.into_uuid().to_string(),
    });
    assert!(resp.ok, "{resp:?}");
}

#[test]
fn a_reply_enter_pending_at_msg_leave_is_still_written() {
    let mut g = G::new();
    let tid = g.open(&[]);
    g.app.enqueue_delivery(tid, reply("go"));
    assert_eq!(g.written(), b"go".to_vec(), "pasted, Enter pending");
    leave(&mut g, tid);
    g.app.sync_deliveries(Instant::now() + ENTER_WAIT);
    assert_eq!(g.written(), b"go\r".to_vec());
}

#[test]
fn a_held_reply_is_dropped_when_the_terminal_leaves_messaging() {
    let mut g = G::new();
    let tid = g.open(&["echo", "hi"]);
    g.app.enqueue_delivery(tid, reply("go"));
    assert!(g.written().is_empty());
    leave(&mut g, tid);
    let t_out = Instant::now() + Duration::from_secs(2);
    g.print_at(tid, t_out);
    g.app.sync_deliveries(t_out + READY_QUIET + ENTER_WAIT);
    assert!(g.written().is_empty());
}

#[test]
fn a_held_reply_is_dropped_when_the_terminal_stops_sharing_its_screen() {
    let mut g = G::new();
    let tid = g.open(&["echo", "hi"]);
    g.app.enqueue_delivery(tid, reply("go"));
    g.join(tid, false);
    let t_out = Instant::now() + Duration::from_secs(2);
    g.print_at(tid, t_out);
    g.app.sync_deliveries(t_out + READY_QUIET + ENTER_WAIT);
    assert!(g.written().is_empty());
}

#[test]
fn a_held_message_survives_a_rejoin_without_screen_sharing() {
    let mut g = G::new();
    let tid = g.open(&["echo", "hi"]);
    g.deliver(tid, "hi", DeliverySource::Message);
    g.join(tid, false);
    let t_out = Instant::now() + Duration::from_secs(2);
    g.print_at(tid, t_out);
    g.app.sync_deliveries(t_out + READY_QUIET);
    assert_eq!(g.written(), b"\x1b[200~hi\x1b[201~".to_vec());
}

/// Re-join `tid` as `dev` with auto-enter off (screen sharing stays on).
fn rejoin_without_auto_enter(g: &mut G, tid: TerminalId) {
    let resp = g.app.handle_ipc_request(IpcRequest::MsgJoin {
        terminal: tid.into_uuid().to_string(),
        role: "dev".into(),
        desc: None,
        auto_enter: false,
        raw: true,
        share_screen: true,
    });
    assert!(resp.ok, "{resp:?}");
}

#[test]
fn a_held_auto_enter_message_is_dropped_when_the_terminal_rejoins_without_auto_enter() {
    let mut g = G::new();
    let tid = g.open(&["echo", "hi"]);
    g.deliver(tid, "hi", DeliverySource::Message);
    rejoin_without_auto_enter(&mut g, tid);
    let t_out = Instant::now() + Duration::from_secs(2);
    g.print_at(tid, t_out);
    g.app.sync_deliveries(t_out + READY_QUIET + ENTER_WAIT);
    assert!(g.written().is_empty());
}

#[test]
fn a_message_enter_pending_at_a_rejoin_without_auto_enter_is_still_written() {
    let mut g = G::new();
    let tid = g.open(&[]);
    g.deliver(tid, "hi", DeliverySource::Message);
    assert_eq!(g.written(), b"hi".to_vec(), "pasted, Enter pending");
    rejoin_without_auto_enter(&mut g, tid);
    g.app.sync_deliveries(Instant::now() + ENTER_WAIT);
    assert_eq!(g.written(), b"hi\r".to_vec());
}

#[test]
fn a_held_message_without_enter_survives_a_rejoin_without_auto_enter() {
    let mut g = G::new();
    let tid = g.open(&["echo", "hi"]);
    g.app.enqueue_delivery(
        tid,
        Delivery {
            text: "hi".into(),
            enter: false,
            allow_newlines: false,
            source: DeliverySource::Message,
        },
    );
    rejoin_without_auto_enter(&mut g, tid);
    let t_out = Instant::now() + Duration::from_secs(2);
    g.print_at(tid, t_out);
    g.app.sync_deliveries(t_out + READY_QUIET + ENTER_WAIT);
    assert_eq!(g.written(), b"\x1b[200~hi\x1b[201~".to_vec());
}

#[test]
fn a_message_queued_behind_a_reply_whose_sharing_was_withdrawn_follows_its_enter() {
    let mut g = G::new();
    let tid = g.open(&[]);
    g.app.enqueue_delivery(tid, reply("go"));
    assert_eq!(g.written(), b"go".to_vec(), "reply pasted, Enter pending");
    g.deliver(tid, "later", DeliverySource::Message);
    g.join(tid, false);
    let now = Instant::now();
    g.app.sync_deliveries(now + ENTER_WAIT);
    g.app.sync_deliveries(now + ENTER_WAIT * 4);
    assert_eq!(
        g.written(),
        b"go\rlater\r".to_vec(),
        "reply, its CR, message, its CR"
    );
}

#[test]
fn a_delivery_after_a_withdrawn_reply_is_submitted_on_its_own() {
    let mut g = G::new();
    let tid = g.open(&[]);
    g.app.enqueue_delivery(tid, reply("go"));
    g.join(tid, false);
    let t = Instant::now();
    g.app.sync_deliveries(t + ENTER_WAIT);
    assert_eq!(g.written(), b"go\r".to_vec(), "the Enter was still written");
    g.deliver(tid, "later", DeliverySource::Message);
    g.app.sync_deliveries(t + ENTER_WAIT * 4);
    assert_eq!(g.written(), b"go\rlater\r".to_vec(), "never golater");
}

/// Drop the project's messaging host the way production does: the passcode is
/// removed and the next host sync tears the host down.
fn drop_host(g: &mut G) {
    let pid = g.app.state().active_project.unwrap();
    g.app
        .state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .passcode = ProjectPasscode::None;
    g.app.sync_messaging_hosts();
    assert!(!g.app.messaging.contains_key(&pid), "host dropped");
}

#[test]
fn a_pending_enter_is_still_written_when_the_messaging_host_is_gone() {
    let mut g = G::new();
    let tid = g.open(&[]);
    g.deliver(tid, "hi", DeliverySource::Message);
    assert_eq!(g.written(), b"hi".to_vec(), "pasted, Enter pending");
    drop_host(&mut g);
    g.app.sync_deliveries(Instant::now() + ENTER_WAIT);
    assert_eq!(
        g.written(),
        b"hi\r".to_vec(),
        "the Enter follows its written paste"
    );
    assert!(!g.app.deliveries.contains_key(&tid));
}

#[test]
fn a_held_reply_is_dropped_when_the_messaging_host_is_gone() {
    let mut g = G::new();
    let tid = g.open(&["echo", "hi"]);
    g.app.enqueue_delivery(tid, reply("go"));
    assert!(g.written().is_empty());
    drop_host(&mut g);
    let t_out = Instant::now() + Duration::from_secs(2);
    g.print_at(tid, t_out);
    g.app.sync_deliveries(t_out + READY_QUIET + ENTER_WAIT);
    assert!(g.written().is_empty());
}

#[test]
fn a_held_message_is_dropped_when_the_messaging_host_is_gone() {
    let mut g = G::new();
    let tid = g.open(&["echo", "hi"]);
    g.deliver(tid, "go", DeliverySource::Message);
    assert!(g.written().is_empty());
    drop_host(&mut g);
    let t_out = Instant::now() + Duration::from_secs(2);
    g.print_at(tid, t_out);
    g.app.sync_deliveries(t_out + READY_QUIET + ENTER_WAIT);
    assert!(g.written().is_empty());
}

#[test]
fn render_notes_a_gated_terminals_output() {
    let mut g = G::new();
    let tid = g.open(&["echo", "hi"]);
    g.pty()
        .lock()
        .unwrap()
        .push_incoming(&[BRACKETED_PASTE_ON, b"starting".as_slice()].concat());
    std::thread::sleep(Duration::from_millis(5));
    let t0 = Instant::now();
    // The real Phase A pump: it feeds the bytes and notes the output time.
    g.app.render().unwrap();
    let at = g
        .app
        .frame_deadlines
        .deadline_of(DeadlineKind::Delivery)
        .expect("armed");
    assert!(
        at >= t0 + READY_QUIET,
        "the ready time must follow the output seen by this frame"
    );
    assert!(g.app.deliveries.contains_key(&tid));
}

#[test]
fn paste_into_notes_a_gated_terminals_unpumped_output() {
    let mut g = G::new();
    let tid = g.open(&["echo", "hi"]);
    g.app.state_mut().active_terminal = Some(tid);
    g.pty()
        .lock()
        .unwrap()
        .push_incoming(&[BRACKETED_PASTE_ON, b"starting".as_slice()].concat());
    std::thread::sleep(Duration::from_millis(5));
    let t0 = Instant::now();
    // A clipboard paste pumps the session first; what that pump printed counts.
    g.app.send_as_paste("x");
    g.app.sync_deliveries(Instant::now());
    let at = g
        .app
        .frame_deadlines
        .deadline_of(DeadlineKind::Delivery)
        .expect("armed");
    assert!(at >= t0 + READY_QUIET);
}

/// The way the app marks a terminal whose session ended (not a close).
fn mark_dead(g: &mut G, tid: TerminalId) {
    g.app
        .state_mut()
        .find_terminal_mut(tid)
        .expect("terminal")
        .status = TerminalStatus::Dead {
        exit_code: Some(0),
        signal: None,
    };
}

#[test]
fn a_pending_enter_is_dropped_when_the_terminal_dies_before_it() {
    let mut g = G::new();
    let tid = g.open(&[]);
    g.deliver(tid, "hi", DeliverySource::Message);
    assert_eq!(g.written(), b"hi".to_vec(), "the paste is written");
    mark_dead(&mut g, tid);
    g.app.sync_deliveries(Instant::now() + ENTER_WAIT);
    assert_eq!(g.written(), b"hi".to_vec(), "no Enter after the death");
    assert!(!g.app.deliveries.contains_key(&tid));
}

#[test]
fn a_held_delivery_is_dropped_when_the_terminal_dies_before_the_gate_opens() {
    let mut g = G::new();
    let tid = g.open(&["echo", "hi"]);
    g.deliver(tid, "hi", DeliverySource::Message);
    assert!(g.written().is_empty());
    mark_dead(&mut g, tid);
    // Stepped before the gate's ready time: only the alive check can drop it.
    g.app.sync_deliveries(Instant::now());
    assert!(
        g.written().is_empty(),
        "nothing is written to a dead terminal"
    );
    assert!(!g.app.deliveries.contains_key(&tid));
    assert_eq!(
        g.app.frame_deadlines.deadline_of(DeadlineKind::Delivery),
        None,
        "no Delivery deadline is left armed"
    );
}

/// #288 (v0.11.0 Gate 2): while the window is hidden a past deadline of another kind stays armed
/// (only Phase B clears it). A waiting delivery must ask for its own time: asking for the earliest
/// one redraws at once on macOS, and Phase A then spins until the gate opens.
#[test]
fn a_waiting_delivery_asks_for_its_own_time_behind_a_stale_deadline_on_a_hidden_window() {
    let mut g = G::new();
    g.open(&["echo", "hi"]);
    g.app.state_mut().window_state.minimized = true;
    let now = Instant::now();
    let past = now.checked_sub(Duration::from_secs(1)).expect("clock");
    g.app
        .frame_deadlines
        .arm(DeadlineKind::PreviewRefresh, past, now);

    g.app.sync_deliveries(now);

    let at = g
        .app
        .frame_deadlines
        .deadline_of(DeadlineKind::Delivery)
        .expect("armed");
    assert!(at > now, "the gate is still closed");
    assert_eq!(g.app.window().test_pending_frame_at(), Some(at));
}
