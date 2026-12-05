//! #87 end to end in one process (spec §0 criteria 1-3, 5, §4): host `A` is a
//! bare `MessagingHost` driven by hand like `sync_mirror_publish` drives it,
//! with a `FakePty` session for its joined terminal; `B` is a test `App` whose
//! peer table is handed `A`'s record (mDNS off). `B` runs whole Phase A
//! passes through `render`, so the watcher, `sync_remote_terminals`, the
//! notification planner and the widget tree are the production ones.

use noriba_gui::state::project::ProjectPasscode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_gallery::widgets::WaitKind;
use noriba_gui::app::App;
use noriba_gui::app::snapshot_of;
use noriba_gui::attention::Attention;
use noriba_gui::messaging::header::remote_status_label;
use noriba_gui::messaging::{MessagingHost, gethostname};
use noriba_gui::os_notify::OsNotifyCommand;
use noriba_gui::session::{Session, session_with_fake};
use noriba_gui::state::ids::{ProjectId, TerminalId};
use noriba_gui::widget_tree::WidgetNode;
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::discovery::{DiscoveredPeer, DiscoveryService};
use noriba_messaging::mirror::{TerminalState, TerminalUuid, Wait, WireStatus, WireWaitKind};
use noriba_messaging::peers::PeerEvent;
use noriba_pty::{FakePty, WakeFn};
use noriba_terminal::Row;

const PASSCODE: &str = "e2e passcode";
/// Success criterion 1: a joined terminal shows up within 5 s.
const APPEAR_WITHIN: Duration = Duration::from_secs(5);

/// The machine whose terminal is joined and shared.
struct Publisher {
    host: MessagingHost,
    tid: TerminalId,
    id: TerminalUuid,
    session: Session,
    fake: Arc<Mutex<FakePty>>,
}

impl Publisher {
    fn new(project: &str) -> Self {
        let wake: WakeFn = Arc::new(|| {});
        let mut host = MessagingHost::new_with_discovery(
            project,
            PASSCODE,
            wake,
            DiscoveryService::disabled(),
        )
        .expect("publisher host");
        let tid = TerminalId::new();
        host.join(tid, "mac", None, true, false, true)
            .expect("join");
        let (session, fake) = session_with_fake(80, 24);
        let id = tid.into_uuid().into_bytes();
        let p = Self {
            host,
            tid,
            id,
            session,
            fake,
        };
        p.publish_state(None);
        p
    }

    fn state(&self, waiting: Option<Wait>) -> TerminalState {
        TerminalState {
            id: self.id,
            name: "claude".into(),
            role: "mac".into(),
            cols: 80,
            lines: 24,
            status: WireStatus::Idle,
            waiting,
            shares_screen: true,
        }
    }

    fn publish_state(&self, waiting: Option<Wait>) {
        self.publish_wait(waiting, None);
    }

    /// A state push whose wait carries the agent's `kind` (a `TerminalsV2` frame).
    fn publish_wait(&self, waiting: Option<Wait>, kind: Option<WireWaitKind>) {
        let kinds = kind.map(|k| (self.id, k)).into_iter().collect();
        self.host
            .publish_terminals(vec![self.state(waiting)], kinds);
    }

    /// The shell writes `bytes`; the screen goes out as `sync_mirror_publish` sends it.
    fn output(&mut self, bytes: &[u8]) {
        self.fake.lock().unwrap().push_incoming(bytes);
        self.session.pump();
        self.host
            .publish_screen(Arc::new(snapshot_of(&self.session, self.id)));
    }

    /// `msg leave`, in the order `App::mirror_terminal_left` uses.
    fn leave(&mut self) {
        self.host.publish_gone(self.id);
        self.host.leave(self.tid).expect("leave");
        self.host.publish_terminals(vec![], Vec::new());
    }

    /// Apply an incoming input from a viewer: scroll the session or inject into PTY,
    /// publish the new screen snapshot if scrolled, and reply with Delivered.
    fn apply_input(&mut self, input: &noriba_gui::messaging::remote_input::IncomingInput) {
        use noriba_gui::messaging::remote_input::key_event_for;
        use noriba_input::encode;
        use noriba_messaging::mirror::{InputAction, InputKey, InputOutcome};

        let outcome = match &input.action {
            InputAction::Key(key @ (InputKey::ScrollUp | InputKey::ScrollDown)) => {
                let rows = self.session.rows() as i32;
                let delta = if *key == InputKey::ScrollUp {
                    rows
                } else {
                    -rows
                };
                self.session.scroll_by(delta);
                self.host
                    .publish_screen(Arc::new(snapshot_of(&self.session, self.id)));
                InputOutcome::Delivered
            }
            InputAction::Key(key) => {
                let ev = key_event_for(*key);
                let app_mode = self.session.terminal().cursor_key_app_mode();
                let bytes = encode(&ev, app_mode);
                let _ = self.session.send(&bytes);
                InputOutcome::Delivered
            }
            InputAction::Text(_) => InputOutcome::Delivered,
        };
        self.host
            .reply_remote_input(input.subscriber, input.seq, outcome);
    }
}

/// The watching machine: a test app whose seeded project has the passcode,
/// with `A`'s mDNS record handed to its host's peer table.
fn viewer(a: &Publisher) -> (App, ProjectId) {
    let mut app = App::new_test_app().expect("test app");
    let pid = app.state().active_project.expect("seeded project");
    let project = app
        .state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .expect("project");
    project.passcode = ProjectPasscode::set_in_store(PASSCODE);
    let name = project.name.clone();
    assert_eq!(name, a.host.project_name(), "A and B share the project");
    frame(&mut app);
    let host = app
        .messaging_hosts()
        .get(&pid)
        .expect("B builds a host for a project with a passcode");
    host.peers().apply(PeerEvent::Resolved(DiscoveredPeer {
        instance_name: "a-claude".into(),
        project_hash: MasterKey::derive(&name, PASSCODE).project_hash(),
        terminal_id: uuid::Uuid::from_bytes(a.id).to_string(),
        role: "mac".into(),
        // Same host: loopback is tried first.
        host: gethostname(),
        desc: None,
        port: a.host.listener_port(),
        addresses: vec![std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)],
    }));
    (app, pid)
}

/// One `B` frame: Phase A (hosts, remote sync, notifications) and the GPU pass.
fn frame(app: &mut App) {
    app.render().expect("render");
}

/// Run `B`'s frames until `f` holds, for at most `within`.
fn frames_until(app: &mut App, what: &str, within: Duration, f: impl Fn(&App) -> bool) {
    let end = Instant::now() + within;
    loop {
        frame(app);
        if f(app) {
            return;
        }
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn remote_ids(app: &App, pid: ProjectId) -> Vec<TerminalId> {
    app.state().remote.of_project(pid).map(|t| t.id).collect()
}

fn text(row: &Row) -> String {
    row.cells
        .iter()
        .map(|c| c.ch)
        .collect::<String>()
        .trim_end()
        .to_string()
}

fn remote_lines(app: &App, rid: TerminalId) -> Vec<String> {
    app.state()
        .remote
        .get(rid)
        .map(|t| t.rows.iter().map(text).collect())
        .unwrap_or_default()
}

fn posts(app: &App) -> Vec<(String, String)> {
    app.window()
        .test_os_notify_commands()
        .into_iter()
        .filter_map(|c| match c {
            OsNotifyCommand::Post { title, body, .. } => Some((title, body)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_joined_terminal_on_another_host_appears_is_shown_and_follows_output() {
    let mut a = Publisher::new("General");
    let (mut b, pid) = viewer(&a);
    // #139: the carousel shows with two or more rows, so B keeps a local terminal.
    b.test_seed_fake_session_inactive();

    // Criterion 1: a row and a card, with nothing done on B.
    frames_until(&mut b, "the remote row", APPEAR_WITHIN, |b| {
        remote_ids(b, pid).len() == 1
    });
    let rid = remote_ids(&b, pid)[0];
    let tree = b.test_build_widget_tree();
    let row = tree
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::Sidebar {
                current, elsewhere, ..
            } => current.iter().chain(elsewhere).find(|r| r.tid == rid),
            _ => None,
        })
        .expect("a sidebar row for the remote terminal");
    assert_eq!(row.name, "claude");
    assert!(
        tree.nodes.iter().any(|n| matches!(
            n,
            WidgetNode::PreviewCarousel { cards, .. } if cards.iter().any(|c| c.tid == rid)
        )),
        "a carousel card for the remote terminal"
    );

    // Criterion 2: selecting it asks A for its screen, which B shows.
    b.set_active_terminal(rid);
    frames_until(
        &mut b,
        "A to be asked for the screen",
        APPEAR_WITHIN,
        |_| a.host.mirror_wants().contains(&a.id),
    );
    a.output(b"hello");
    frames_until(&mut b, "the screen", APPEAR_WITHIN, |b| {
        remote_lines(b, rid).first().is_some_and(|l| l == "hello")
    });
    let first = b.state().remote.get(rid).expect("remote").generation;

    // A adds a line: B follows (a row diff on the same connection).
    a.output(b"\r\nworld");
    frames_until(&mut b, "the new line", Duration::from_secs(1), |b| {
        remote_lines(b, rid).get(1).is_some_and(|l| l == "world")
    });
    let lines = remote_lines(&b, rid);
    assert_eq!(lines[0], "hello", "the unchanged row stays");
    assert_eq!(lines.len(), 24);
    assert!(b.state().remote.get(rid).unwrap().generation > first);
    assert_eq!(b.state().active_terminal, Some(rid));
}

#[test]
fn a_remote_wait_raises_a_local_notification_and_leave_removes_the_row() {
    let mut a = Publisher::new("General");
    let (mut b, pid) = viewer(&a);
    b.set_window_active_for_test(false);
    frames_until(&mut b, "the remote row", APPEAR_WITHIN, |b| {
        remote_ids(b, pid).len() == 1
    });
    let rid = remote_ids(&b, pid)[0];
    let _ = posts(&b); // drain anything from boot

    // Criterion 3: A's terminal waits; B badges it and posts one notification.
    let wait = Wait {
        epoch: 1,
        age_ms: 0,
        text: Some("Allow edit of main.rs?".into()),
    };
    a.publish_state(Some(wait.clone()));
    let mut seen = Vec::new();
    let end = Instant::now() + APPEAR_WITHIN;
    while seen.is_empty() {
        assert!(Instant::now() < end, "timed out waiting for the post");
        frame(&mut b);
        seen.extend(posts(&b));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        b.state()
            .attention
            .get(&rid)
            .is_some_and(|at| at.is_waiting())
    );
    // The same wait again (a later state push, an older age) posts nothing more.
    for age in [500, 1_000, 1_500] {
        a.publish_state(Some(Wait {
            age_ms: age,
            ..wait.clone()
        }));
        for _ in 0..5 {
            frame(&mut b);
            std::thread::sleep(Duration::from_millis(10));
        }
        seen.extend(posts(&b));
    }
    assert_eq!(seen.len(), 1, "{seen:?}");
    let (title, body) = &seen[0];
    // The label names A's host (from its Hello) and the terminal.
    let label = format!("{} · claude", gethostname());
    assert!(title.contains(&label), "title was {title:?}");
    assert!(body.contains("Allow edit of main.rs?"), "body was {body:?}");

    // `msg leave` on A removes the row from B.
    a.leave();
    frames_until(&mut b, "the row to go", APPEAR_WITHIN, |b| {
        remote_ids(b, pid).is_empty()
    });
    assert!(b.state().remote.get(rid).is_none());
    assert!(!b.state().attention.contains_key(&rid));
}

/// #129: a wait the publisher marks Done shows its badge and header on the
/// viewer and raises a second notification carrying the agent's text.
#[test]
fn a_remote_done_shows_the_badge_and_a_notification_with_the_agents_text() {
    let a = Publisher::new("General");
    let (mut b, pid) = viewer(&a);
    b.set_window_active_for_test(false);
    frames_until(&mut b, "the remote row", APPEAR_WITHIN, |b| {
        remote_ids(b, pid).len() == 1
    });
    let rid = remote_ids(&b, pid)[0];
    let _ = posts(&b); // drain anything from boot

    let wait = Wait {
        epoch: 1,
        age_ms: 0,
        text: Some("Allow Bash?".into()),
    };
    a.publish_wait(Some(wait.clone()), Some(WireWaitKind::Permission));
    let mut seen = Vec::new();
    let end = Instant::now() + APPEAR_WITHIN;
    while seen.is_empty() {
        assert!(Instant::now() < end, "timed out waiting for the first post");
        frame(&mut b);
        seen.extend(posts(&b));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        seen[0].1.contains("Allow Bash?"),
        "body was {:?}",
        seen[0].1
    );
    assert_eq!(
        b.state().attention.get(&rid).and_then(Attention::wait_kind),
        Some(WaitKind::Permission)
    );

    // Same epoch, the kind turns Done with the agent's new text: a second cue.
    a.publish_wait(
        Some(Wait {
            text: Some("Edited main.rs".into()),
            ..wait.clone()
        }),
        Some(WireWaitKind::Done),
    );
    let end = Instant::now() + APPEAR_WITHIN;
    while seen.len() < 2 {
        assert!(
            Instant::now() < end,
            "timed out waiting for the second post"
        );
        frame(&mut b);
        seen.extend(posts(&b));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        seen[1].1.contains("Edited main.rs"),
        "body was {:?}",
        seen[1].1
    );
    assert_eq!(
        b.state().attention.get(&rid).and_then(Attention::wait_kind),
        Some(WaitKind::Done)
    );
    let rt = b.state().remote.get(rid).unwrap();
    assert!(
        remote_status_label(rt, true, Instant::now())
            .text()
            .starts_with("Turn complete")
    );
    // Keep pumping for a quiet window so a stray third post would be caught.
    let settle = Instant::now() + Duration::from_millis(500);
    while Instant::now() < settle {
        frame(&mut b);
        seen.extend(posts(&b));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(seen.len(), 2, "{seen:?}");
}

/// Spec D11 / criterion 5: a clean quit of A (its host dropped) removes the
/// row on B at once, not after the 150 s Stale expiry.
#[test]
fn a_clean_quit_of_the_publisher_removes_the_row_within_seconds() {
    let a = Publisher::new("General");
    let (mut b, pid) = viewer(&a);
    frames_until(&mut b, "the remote row", APPEAR_WITHIN, |b| {
        remote_ids(b, pid).len() == 1
    });
    let rid = remote_ids(&b, pid)[0];
    b.set_active_terminal(rid);
    frame(&mut b);

    drop(a);
    frames_until(&mut b, "the row to go", Duration::from_secs(5), |b| {
        remote_ids(b, pid).is_empty()
    });
    assert!(b.state().remote.get(rid).is_none());
    assert_ne!(b.state().active_terminal, Some(rid));
}

/// Spec §2.4: `last_frame` counts heartbeats, so an idle but live terminal's
/// header does not age while its publisher only sends heartbeats.
#[test]
fn a_heartbeat_only_publisher_keeps_the_header_age_near_zero() {
    use noriba_gui::messaging::remote_status_label;

    let a = Publisher::new("General");
    let (mut b, pid) = viewer(&a);
    frames_until(&mut b, "the remote row", APPEAR_WITHIN, |b| {
        remote_ids(b, pid).len() == 1
    });
    let rid = remote_ids(&b, pid)[0];
    let listed_at = Instant::now();
    let peer = b.state().remote.get(rid).expect("remote").peer.clone();

    // Nothing but heartbeats (every 5 s of silence) comes from A from here on.
    frames_until(
        &mut b,
        "a heartbeat after the list",
        Duration::from_secs(10),
        |b| {
            b.messaging_hosts()[&pid]
                .peer_last_heard(&peer)
                .is_some_and(|at| at > listed_at + Duration::from_secs(3))
        },
    );
    frame(&mut b);
    let label = remote_status_label(
        b.state().remote.get(rid).expect("remote"),
        true,
        Instant::now(),
    );
    assert!(
        label.text().contains("updated 0s ago") || label.text().contains("updated 1s ago"),
        "a heartbeat counts as an update: {}",
        label.text()
    );
    drop(a);
}

/// Pumps B's frames until `n` replies typed in B's panel have arrived at A's
/// host, and returns what was taken from A's queue (it neither writes a PTY
/// nor answers).
fn take_inputs_until(
    a: &Publisher,
    b: &mut App,
    n: usize,
) -> Vec<noriba_gui::messaging::remote_input::IncomingInput> {
    let mut got = Vec::new();
    let end = Instant::now() + APPEAR_WITHIN;
    while got.len() < n {
        frame(b);
        got.extend(a.host.take_remote_inputs());
        assert!(
            Instant::now() < end,
            "timed out: {} of {n} inputs",
            got.len()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    got
}

#[test]
fn a_reply_from_the_panel_reaches_the_publisher_and_comes_back_delivered() {
    use noriba_gui::state::remote_input::ReplyStatus;
    use noriba_messaging::mirror::{InputAction, InputKey, InputOutcome};

    let mut a = Publisher::new("General");
    let (mut b, pid) = viewer(&a);
    frames_until(&mut b, "the remote row", APPEAR_WITHIN, |b| {
        remote_ids(b, pid).len() == 1
    });
    let rid = remote_ids(&b, pid)[0];
    b.set_active_terminal(rid);
    frames_until(
        &mut b,
        "A to be asked for the screen",
        APPEAR_WITHIN,
        |_| a.host.mirror_wants().contains(&a.id),
    );
    a.output(b"hello");
    frames_until(&mut b, "the screen", APPEAR_WITHIN, |b| {
        remote_lines(b, rid).first().is_some_and(|l| l == "hello")
    });
    // The hello carries the peer's version; the panel opens once it is known.
    b.test_open_remote_input(rid);
    assert!(b.state().remote_input.is_some(), "the panel opens");

    let reply = "プッシュしてください";
    b.test_send_remote_input_key(InputKey::Down);
    b.test_send_remote_input_key(InputKey::Down);
    b.test_send_remote_input_key(InputKey::Enter);
    b.test_type_into_remote_input(reply);
    b.test_send_remote_input_text();
    assert!(
        b.state()
            .remote_input
            .as_ref()
            .unwrap()
            .field
            .text
            .is_empty(),
        "the field is emptied once the connection took the text"
    );

    let inputs = take_inputs_until(&a, &mut b, 4);
    let actions: Vec<InputAction> = inputs.iter().map(|i| i.action.clone()).collect();
    assert_eq!(
        actions,
        vec![
            InputAction::Key(InputKey::Down),
            InputAction::Key(InputKey::Down),
            InputAction::Key(InputKey::Enter),
            InputAction::Text(reply.into()),
        ],
        "in the order they were sent"
    );
    assert!(inputs.iter().all(|i| i.terminal == a.id));

    // A's apply, by hand: the terminal is joined and sharing; answer each.
    for input in &inputs {
        a.host
            .reply_remote_input(input.subscriber, input.seq, InputOutcome::Delivered);
    }
    frames_until(&mut b, "the delivered result", APPEAR_WITHIN, |b| {
        let p = b.state().remote_input.as_ref().unwrap();
        p.in_flight.is_empty() && p.last_result == Some(ReplyStatus::Delivered)
    });
}

#[test]
fn a_viewer_never_sends_input_to_a_publisher_that_says_0_5_16() {
    use noriba_gui::state::remote_input::{ReplyBlocked, ReplyStatus};
    use noriba_messaging::mirror::InputKey;

    let mut a = Publisher::new("General");
    a.host.test_set_mirror_app_version("0.5.16");
    let (mut b, pid) = viewer(&a);
    frames_until(&mut b, "the remote row", APPEAR_WITHIN, |b| {
        remote_ids(b, pid).len() == 1
    });
    let rid = remote_ids(&b, pid)[0];
    b.set_active_terminal(rid);
    frames_until(
        &mut b,
        "A to be asked for the screen",
        APPEAR_WITHIN,
        |_| a.host.mirror_wants().contains(&a.id),
    );
    a.output(b"hello");
    frames_until(&mut b, "the screen", APPEAR_WITHIN, |b| {
        remote_lines(b, rid).first().is_some_and(|l| l == "hello")
    });

    b.test_open_remote_input(rid);
    let panel = b.state().remote_input.as_ref().expect("the panel opens");
    assert_eq!(
        noriba_gui::state::remote_input::reply_blocked(&b.state().remote, panel),
        Some(ReplyBlocked::OldPeer)
    );
    b.test_send_remote_input_key(InputKey::Enter);
    b.test_type_into_remote_input("hi");
    b.test_send_remote_input_text();
    let panel = b.state().remote_input.as_ref().expect("panel stays open");
    assert!(panel.in_flight.is_empty() && panel.last_result != Some(ReplyStatus::Delivered));

    // Give a wrong send time to travel, then check A saw nothing.
    for _ in 0..30 {
        frame(&mut b);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        a.host.take_remote_inputs().is_empty(),
        "A receives no Input"
    );

    // Screen sharing carries on.
    a.output(b"\r\nstill");
    frames_until(&mut b, "the next line", APPEAR_WITHIN, |b| {
        remote_lines(b, rid).get(1).is_some_and(|l| l == "still")
    });
}

/// #174: Remote terminal scrollback.
/// Viewer sends `ScrollUp` -> Publisher scrolls session into history and publishes
/// past rows with hidden cursor -> Viewer displays scrolled screen.
/// Viewer sends `ScrollDown` -> Publisher scrolls back to live -> Viewer shows live screen.
/// Viewer sends `PageUp` -> Publisher injects escape sequence `\x1b[5~` into PTY.
#[test]
fn remote_scrollback_e2e_scrolling_and_page_up() {
    use noriba_messaging::mirror::{InputAction, InputKey};

    let mut a = Publisher::new("General");
    a.host.test_set_mirror_app_version("0.5.35");
    let (mut b, pid) = viewer(&a);
    frames_until(&mut b, "the remote row", APPEAR_WITHIN, |b| {
        remote_ids(b, pid).len() == 1
    });
    let rid = remote_ids(&b, pid)[0];
    b.set_active_terminal(rid);
    frames_until(
        &mut b,
        "A to be asked for the screen",
        APPEAR_WITHIN,
        |_| a.host.mirror_wants().contains(&a.id),
    );

    for i in 0..50 {
        a.output(format!("line{i}\r\n").as_bytes());
    }

    frames_until(&mut b, "the screen showing line48", APPEAR_WITHIN, |b| {
        remote_lines(b, rid).iter().any(|l| l.contains("line48"))
    });
    assert!(
        !remote_lines(&b, rid).iter().any(|l| l.contains("line10")),
        "live screen does not show scrolled-away line10"
    );

    b.test_open_remote_input(rid);
    assert!(b.state().remote_input.is_some(), "the panel opens");

    // ScrollUp: publisher scrolls into history and sends visible rows without cursor
    b.test_send_remote_input_key(InputKey::ScrollUp);
    let inputs = take_inputs_until(&a, &mut b, 1);
    assert_eq!(inputs[0].action, InputAction::Key(InputKey::ScrollUp));
    a.apply_input(&inputs[0]);

    frames_until(
        &mut b,
        "the scrolled screen showing line10",
        APPEAR_WITHIN,
        |b| remote_lines(b, rid).iter().any(|l| l.contains("line10")),
    );
    assert!(
        !remote_lines(&b, rid).iter().any(|l| l.contains("line48")),
        "scrolled screen does not show line48"
    );

    // ScrollDown: publisher scrolls back to live and sends live rows
    b.test_send_remote_input_key(InputKey::ScrollDown);
    let inputs = take_inputs_until(&a, &mut b, 1);
    assert_eq!(inputs[0].action, InputAction::Key(InputKey::ScrollDown));
    a.apply_input(&inputs[0]);

    frames_until(
        &mut b,
        "the live screen showing line48 again",
        APPEAR_WITHIN,
        |b| remote_lines(b, rid).iter().any(|l| l.contains("line48")),
    );
    assert!(
        !remote_lines(&b, rid).iter().any(|l| l.contains("line10")),
        "back to live screen: line10 is hidden again"
    );

    // PageUp: publisher injects \x1b[5~ into PTY without scrolling session
    b.test_send_remote_input_key(InputKey::PageUp);
    let inputs = take_inputs_until(&a, &mut b, 1);
    assert_eq!(inputs[0].action, InputAction::Key(InputKey::PageUp));
    a.apply_input(&inputs[0]);

    let outgoing = a.fake.lock().unwrap().outgoing().to_vec();
    assert!(
        outgoing.windows(4).any(|w| w == b"\x1b[5~"),
        "PTY received PageUp escape sequence: {outgoing:?}"
    );
}
