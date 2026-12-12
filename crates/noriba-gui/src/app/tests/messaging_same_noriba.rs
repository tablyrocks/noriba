//! Same-noriba delivery (spec 5.3, Task 24): a message for a terminal joined to the sender's own project host goes
//! straight into that host's bounded incoming queue, with no TCP and no crypto, and then through the receiver's
//! own checks (`sync_messaging_incoming`). A full 36-character UUID is delivered on the UI thread, the rest by the
//! worker. Another project of the same process is never reached.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_pty::FakePty;
use noriba_viewer::protocol::{IpcRequest, IpcResponse};

use crate::app::App;
use crate::app::messaging::IpcStep;
use crate::messaging::{INCOMING_QUEUE_CAP, IncomingMessage};
use crate::state::ids::TerminalId;
use crate::state::project::ProjectPasscode;
use crate::state::shell_choice::available_picker_shells;

/// Alpha holds `sender` ("dev"), `peer` ("tester") and `third` ("tester"); Beta holds `other` ("tester", joined to
/// another project's host). PTYs are in spawn order: sender, peer, third, other.
struct Two {
    app: App,
    sender: TerminalId,
    peer: TerminalId,
    third: TerminalId,
    other: TerminalId,
}

fn join(app: &mut App, tid: TerminalId, role: &str) {
    let resp = app.handle_ipc_request(IpcRequest::MsgJoin {
        terminal: tid.into_uuid().to_string(),
        role: role.into(),
        desc: None,
        auto_enter: false,
        raw: true,
        share_screen: false,
    });
    assert!(resp.ok, "{resp:?}");
}

fn two() -> Two {
    let mut app = App::new_test_app().unwrap();
    app.enable_fake_spawn_for_test();
    let alpha = app.state().active_project.expect("seeded project");
    let beta = app.state_mut().add_project("Beta".into());
    for (pid, pass) in [(alpha, "first-project-pass"), (beta, "second-project-pass")] {
        app.state_mut()
            .projects
            .iter_mut()
            .find(|p| p.id == pid)
            .unwrap()
            .passcode = ProjectPasscode::set_in_store(pass);
    }
    let shell = available_picker_shells()[0].shell;
    let sender = app.spawn_terminal(shell).expect("sender");
    let peer = app.spawn_terminal(shell).expect("peer");
    let third = app.spawn_terminal(shell).expect("third");
    app.state_mut().set_active_project(beta);
    let other = app.spawn_terminal(shell).expect("other");
    app.state_mut().set_active_project(alpha);
    join(&mut app, sender, "dev");
    join(&mut app, peer, "tester");
    join(&mut app, third, "tester");
    join(&mut app, other, "tester");
    Two {
        app,
        sender,
        peer,
        third,
        other,
    }
}

fn send_req(
    from: TerminalId,
    id: Option<String>,
    role: Option<&str>,
    all: bool,
    wait: Option<u64>,
) -> IpcRequest {
    IpcRequest::MsgSend {
        terminal: from.into_uuid().to_string(),
        target_id: id,
        target_role: role.map(str::to_string),
        message: "hello there".into(),
        no_enter: false,
        all,
        wait_secs: wait,
    }
}

fn uuid_of(t: TerminalId) -> String {
    t.into_uuid().to_string()
}

impl Two {
    fn pty_bytes(&self, index: usize) -> Vec<u8> {
        let pty: Arc<Mutex<FakePty>> = self.app.test_fake_spawns()[index].pty.clone();
        let g = pty.lock().unwrap();
        g.outgoing().to_vec()
    }

    fn received(&self, index: usize) -> bool {
        String::from_utf8_lossy(&self.pty_bytes(index)).contains("hello there")
    }

    /// Phase A's injection, a few turns.
    fn pump(&mut self) {
        for _ in 0..5 {
            self.app.sync_messaging_incoming();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn alpha_host(&self) -> &crate::messaging::MessagingHost {
        let pid = self.app.state().find_project_of(self.sender).unwrap();
        &self.app.messaging_hosts()[&pid]
    }

    /// Dispatch a request accepted at `at`; a network job is submitted to its project's worker and its answer
    /// awaited, a UI-thread answer is returned as it is.
    fn run(&mut self, req: IpcRequest, at: Instant) -> (bool, IpcResponse) {
        match self.app.dispatch_ipc_request(req, at) {
            IpcStep::Reply(r) => (true, r),
            IpcStep::Network(pid, job) => {
                let (tx, rx) = std::sync::mpsc::channel();
                self.app.messaging_hosts()[&pid].submit(
                    job,
                    Box::new(move |r| {
                        let _ = tx.send(r);
                    }),
                );
                (false, rx.recv_timeout(Duration::from_secs(10)).unwrap())
            }
            IpcStep::Parked(_) => panic!("a send is never parked"),
        }
    }
}

fn local_msg(to: &TerminalId, role: Option<&str>) -> IncomingMessage {
    IncomingMessage {
        target_id: Some(uuid_of(*to)),
        target_role: role.map(str::to_string),
        content: "hello there".into(),
        no_enter: false,
        sender_host: "H".into(),
        sender_term: None,
        sender_role: None,
        epoch: 0,
    }
}

#[test]
fn a_full_uuid_of_a_same_noriba_terminal_is_delivered_on_the_ui_thread_without_tcp() {
    let mut f = two();
    let (on_ui, resp) = f.run(
        send_req(f.sender, Some(uuid_of(f.peer)), None, false, None),
        Instant::now(),
    );
    assert!(
        on_ui,
        "a full UUID is answered by dispatch_ipc_request, not the worker"
    );
    assert!(resp.ok, "{resp:?}");
    assert_eq!(
        resp.data.as_deref(),
        Some("Message delivered to 1 terminal(s)")
    );
    f.pump();
    assert!(f.received(1), "the peer got the message");
    assert!(!f.received(0) && !f.received(2) && !f.received(3));
}

#[test]
fn a_full_uuid_wins_over_a_directory_row_with_the_same_uuid() {
    let mut f = two();
    // Another PC's row holds the same UUID (a workspace.toml copied between PCs): it must not make the id ambiguous
    // nor take the message away from the terminal next to the sender.
    let dir = f.alpha_host().directory().clone();
    let addr: std::net::SocketAddrV4 = "127.0.0.1:9".parse().unwrap();
    let session = dir.claim([7; 16], addr, "OTHERPC").unwrap();
    assert!(dir.set_terminals(
        [7; 16],
        session,
        vec![(*f.peer.into_uuid().as_bytes(), "tester".into())]
    ));
    let (on_ui, resp) = f.run(
        send_req(f.sender, Some(uuid_of(f.peer)), None, false, None),
        Instant::now(),
    );
    assert!(on_ui && resp.ok, "{resp:?}");
    f.pump();
    assert!(f.received(1));
}

#[test]
fn a_blocked_worker_does_not_delay_a_full_uuid_send() {
    let mut f = two();
    // A broadcast that waits out its discovery window keeps the project's worker busy.
    let IpcStep::Network(pid, job) = f.app.dispatch_ipc_request(
        send_req(f.sender, None, None, true, Some(3)),
        Instant::now(),
    ) else {
        panic!("--all goes to the worker");
    };
    f.app.messaging_hosts()[&pid].submit(job, Box::new(|_| {}));
    let started = Instant::now();
    let (on_ui, resp) = f.run(
        send_req(f.sender, Some(uuid_of(f.third)), None, false, None),
        Instant::now(),
    );
    assert!(on_ui && resp.ok, "{resp:?}");
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "took {:?}",
        started.elapsed()
    );
}

#[test]
fn a_full_incoming_queue_is_not_sent_and_counted() {
    let mut f = two();
    for _ in 0..INCOMING_QUEUE_CAP {
        assert!(f.alpha_host().enqueue_local(local_msg(&f.peer, None)));
    }
    let (on_ui, resp) = f.run(
        send_req(f.sender, Some(uuid_of(f.peer)), None, false, None),
        Instant::now(),
    );
    assert!(on_ui);
    assert!(!resp.ok, "a full queue is NotSent, not delivered: {resp:?}");
    assert_eq!(f.alpha_host().incoming_dropped(), 1);
}

#[test]
fn an_expired_job_delivers_nothing() {
    let mut f = two();
    let old = Instant::now() - Duration::from_secs(60);
    // The UI-thread path checks the acceptance time first.
    let (on_ui, resp) = f.run(
        send_req(f.sender, Some(uuid_of(f.peer)), None, false, None),
        old,
    );
    assert!(on_ui && !resp.ok, "{resp:?}");
    // The worker path: a role send (same-noriba first) and a broadcast.
    let (_, resp) = f.run(send_req(f.sender, None, Some("tester"), false, None), old);
    assert!(!resp.ok, "{resp:?}");
    let (_, resp) = f.run(send_req(f.sender, None, None, true, None), old);
    assert!(!resp.ok, "{resp:?}");
    f.pump();
    assert!(!(0..4).any(|i| f.received(i)), "nothing was delivered");
}

#[test]
fn a_role_send_reaches_the_first_same_noriba_terminal_of_that_role_only() {
    let mut f = two();
    let started = Instant::now();
    let (on_ui, resp) = f.run(
        send_req(f.sender, None, Some("tester"), false, Some(3)),
        Instant::now(),
    );
    assert!(!on_ui && resp.ok, "{resp:?}");
    assert!(
        started.elapsed() < Duration::from_millis(1500),
        "a role send with a same-noriba match waited {:?}",
        started.elapsed()
    );
    f.pump();
    let hits = [1, 2].iter().filter(|i| f.received(**i)).count();
    assert_eq!(
        hits, 1,
        "a role send stops at the first terminal that takes it"
    );
    assert!(
        !f.received(3),
        "project Beta's terminal of that role is not reachable"
    );
}

#[test]
fn project_betas_terminals_are_never_reached_or_listed_from_project_alpha() {
    let mut f = two();
    let (_, resp) = f.run(send_req(f.sender, None, None, true, None), Instant::now());
    assert!(resp.ok, "{resp:?}");
    assert_eq!(
        resp.data.as_deref(),
        Some("Message delivered to 3 terminal(s)")
    );
    f.pump();
    assert!(f.received(0) && f.received(1) && f.received(2));
    assert!(!f.received(3), "Beta's terminal got an Alpha broadcast");
    // Beta's UUID as a full id from Alpha: nothing matches, nothing is delivered.
    let (_, resp) = f.run(
        send_req(f.sender, Some(uuid_of(f.other)), None, false, Some(1)),
        Instant::now(),
    );
    assert!(!resp.ok, "{resp:?}");
    // `msg list` shows Alpha's three and not Beta's.
    let (_, resp) = f.run(
        IpcRequest::MsgList {
            terminal: uuid_of(f.sender),
            role_filter: None,
        },
        Instant::now(),
    );
    let text = resp.data.unwrap_or_default();
    assert!(
        text.contains(&uuid_of(f.peer)) && !text.contains(&uuid_of(f.other)),
        "{text}"
    );
    f.pump();
    assert!(!f.received(3));
}

#[test]
fn a_prefix_of_a_same_noriba_terminal_ends_the_discovery_wait_at_once() {
    let mut f = two();
    let started = Instant::now();
    let (on_ui, resp) = f.run(
        send_req(
            f.sender,
            Some(uuid_of(f.peer)[..8].to_string()),
            None,
            false,
            Some(3),
        ),
        Instant::now(),
    );
    assert!(!on_ui, "a prefix goes to the worker");
    assert!(resp.ok, "{resp:?}");
    assert!(
        started.elapsed() < Duration::from_millis(1500),
        "waited {:?}",
        started.elapsed()
    );
    f.pump();
    assert!(f.received(1));
}

/// `.agents/rules/invariants.md` "Message Routing & Injection" (line 201): the receiver matches only an exact id
/// of its own joined terminals and, when the payload names a role, the role it joined with. A message that came
/// through the same-noriba queue gets exactly the checks a network message gets.
#[test]
fn received_message_needs_exact_target_id_and_role() {
    let mut f = two();
    let id = uuid_of(f.peer);
    let host = f.alpha_host();
    // A prefix, an unknown id and no id at all: dropped.
    for target in [Some(id[..8].to_string()), Some(uuid_of(f.other)), None] {
        let mut m = local_msg(&f.peer, None);
        m.target_id = target;
        assert!(host.enqueue_local(m));
    }
    // The exact id with another role than the one the terminal joined with: dropped.
    assert!(host.enqueue_local(local_msg(&f.peer, Some("dev"))));
    f.pump();
    assert!(!(0..4).any(|i| f.received(i)), "a check was bypassed");
    // The exact id, case-insensitively, and the role it really has: delivered.
    let mut m = local_msg(&f.peer, Some("TESTER"));
    m.target_id = Some(id.to_uppercase());
    assert!(f.alpha_host().enqueue_local(m));
    f.pump();
    assert!(f.received(1));
    assert!(!f.received(0) && !f.received(2) && !f.received(3));
}

#[test]
fn delivered_text_is_sanitised_like_a_network_message() {
    let mut f = two();
    let mut req = send_req(f.sender, Some(uuid_of(f.peer)), None, false, None);
    if let IpcRequest::MsgSend { message, .. } = &mut req {
        *message = "hello there\u{1b}[2J\u{202e}x".into();
    }
    let (_, resp) = f.run(req, Instant::now());
    assert!(resp.ok, "{resp:?}");
    f.pump();
    let bytes = f.pty_bytes(1);
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("hello there"), "{text:?}");
    // No ESC reaches the PTY (a raw join without bracketed paste adds none) and no hidden format character.
    assert!(!bytes.contains(&0x1b), "{text:?}");
    assert!(!text.contains('\u{202e}'), "{text:?}");
}

#[test]
fn phase_a_dispatches_a_request_with_the_time_the_ipc_server_accepted_it() {
    let mut f = two();
    let old = Instant::now() - Duration::from_secs(60);
    let (p, rx) = crate::viewer::ipc::PendingRequest::pair_accepted_at(
        send_req(f.sender, Some(uuid_of(f.peer)), None, false, None),
        old,
    );
    f.app.test_phase_a_request(p);
    let resp = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(!resp.ok, "an old request must not be delivered: {resp:?}");
    f.pump();
    assert!(!(0..4).any(|i| f.received(i)), "nothing was delivered");
    // The same request accepted now is delivered through the same hook.
    let (p, rx) = crate::viewer::ipc::PendingRequest::pair(send_req(
        f.sender,
        Some(uuid_of(f.peer)),
        None,
        false,
        None,
    ));
    f.app.test_phase_a_request(p);
    assert!(rx.recv_timeout(Duration::from_secs(5)).unwrap().ok);
}

#[test]
fn a_full_queue_on_the_worker_path_is_not_delivered_and_counted() {
    let mut f = two();
    for _ in 0..INCOMING_QUEUE_CAP {
        assert!(f.alpha_host().enqueue_local(local_msg(&f.peer, None)));
    }
    for req in [
        send_req(f.sender, None, Some("tester"), false, None),
        send_req(
            f.sender,
            Some(uuid_of(f.peer)[..8].to_string()),
            None,
            false,
            None,
        ),
    ] {
        let before = f.alpha_host().incoming_dropped();
        let (on_ui, resp) = f.run(req, Instant::now());
        assert!(!on_ui);
        assert!(!resp.ok, "a full queue is not delivered: {resp:?}");
        let err = resp.error.unwrap_or_default();
        assert!(!err.contains("no matching destination"), "{err}");
        assert!(f.alpha_host().incoming_dropped() > before);
    }
}
