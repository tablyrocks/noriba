//! #479: what the host PC does with the fits of its viewing PCs: who sizes a terminal, when, and how often.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_gallery::widgets::{LabelPart, StatusLabel, StatusTone};
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::mirror::{FitTarget, InputAction, InputKey, MirrorFrame};
use noriba_pty::{FakePty, ProcessExitStatus};
use noriba_viewer::protocol::IpcRequest;

use crate::app::remote_fit::{MIN_FIT, Operator};
use crate::app::{App, DeadlineKind};
use crate::messaging::mirror_fits::FIT_GRACE;
use crate::messaging::mirror_test_client::TestMirrorClient;
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::project::ProjectPasscode;
use crate::widget_id::NewTerminalShell;
use crate::widget_tree::{WidgetNode, WidgetTree};

const PASS: &str = "fit-test-passcode";
pub(super) const HOST_SIZE: (u16, u16) = (400, 100);
pub(super) const LAPTOP: (u16, u16) = (160, 45);
pub(super) const A: u8 = 7;
const B: u8 = 8;

pub(super) type Fake = Arc<Mutex<FakePty>>;

pub(super) fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// A joined, sharing fake terminal, laid out at `HOST_SIZE` through the layout pass.
pub(super) struct Fx {
    pub(super) app: App,
    pub(super) pid: ProjectId,
    pub(super) tid: TerminalId,
    pub(super) fake: Fake,
    /// A minute ago: the resizes the tests time from it never hold back one made at the real clock.
    pub(super) t0: Instant,
}

fn set_passcode(app: &mut App, pid: ProjectId) {
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .passcode = ProjectPasscode::set_in_store(PASS);
}

fn join(app: &mut App, tid: TerminalId) {
    let resp = app.handle_ipc_request(IpcRequest::MsgJoin {
        terminal: tid.into_uuid().to_string(),
        role: "dev".into(),
        desc: None,
        auto_enter: true,
        raw: false,
        share_screen: true,
    });
    assert!(resp.ok, "{resp:?}");
}

/// Runs the layout pass with a main area that holds exactly `size` cells.
pub(super) fn lay_out(app: &mut App, size: (u16, u16)) {
    let tree = tree_of(app, size);
    app.resize_all_project_sessions_to_layout(&tree);
}

/// A widget tree whose main area holds exactly `size` cells.
fn tree_of(app: &mut App, size: (u16, u16)) -> WidgetTree {
    app.test_layout_frame();
    let mut tree = app.last_tree.take().expect("a tree");
    let (cw, ch) = app.painter.cell_size();
    for node in &mut tree.nodes {
        if let WidgetNode::MainTerminalContainer { rect, .. } = node {
            let area =
                noriba_gallery::widgets::MainTerminalContainer::new(*rect, "").grid_area_rect();
            rect.width += (f32::from(size.0) + 0.5) * cw - area.width;
            rect.height += (f32::from(size.1) + 0.5) * ch - area.height;
        }
    }
    tree
}

pub(super) fn fx_of(mut app: App) -> Fx {
    let pid = app.state().active_project.expect("seeded project");
    set_passcode(&mut app, pid);
    let (tid, fake) = app.test_seed_fake_session();
    join(&mut app, tid);
    lay_out(&mut app, HOST_SIZE);
    let now = Instant::now();
    let t0 = now.checked_sub(Duration::from_secs(60)).unwrap_or(now);
    let fx = Fx {
        app,
        pid,
        tid,
        fake,
        t0,
    };
    assert_eq!(fx.size(), HOST_SIZE);
    fx
}

pub(super) fn fx() -> Fx {
    fx_of(App::new_test_app().unwrap())
}

/// A viewing PC of the project `pid`, once the host has registered it.
fn connect(app: &App, pid: ProjectId, peer: u8, name: &str) -> TestMirrorClient {
    let host = app.messaging_hosts().get(&pid).expect("host");
    let before = host.viewers();
    let key = MasterKey::derive(host.project_name(), PASS);
    let client =
        TestMirrorClient::connect_as_host(host.listener_port(), &key, [peer; 16], "1.2.0", name);
    let end = Instant::now() + Duration::from_secs(5);
    while host.viewers() <= before {
        assert!(Instant::now() < end, "the viewer never registered");
        std::thread::yield_now();
    }
    client
}

/// Sends an `Input` for a terminal nobody wants and waits for its refusal: the host has read everything before it.
fn barrier(client: &mut TestMirrorClient) {
    client.send(&MirrorFrame::Input {
        seq: 999,
        terminal: [0xee; 16],
        action: InputAction::Key(InputKey::Enter),
    });
    let reply = client.wait_for(Duration::from_secs(5), |f| {
        matches!(f, MirrorFrame::InputResult { seq: 999, .. })
    });
    assert!(reply.is_some(), "no answer to the barrier");
}

/// `Wants` the terminal and sends a `Fit` for it (`None`: "not using it"), read by the host on return.
pub(super) fn fit(
    client: &mut TestMirrorClient,
    tid: TerminalId,
    size: Option<(u16, u16)>,
    operated: bool,
) {
    let terminal = tid.into_uuid().into_bytes();
    client.send(&MirrorFrame::Wants {
        terminals: vec![terminal],
    });
    client.send(&MirrorFrame::Fit {
        target: size.map(|(cols, lines)| FitTarget {
            terminal,
            cols,
            lines,
        }),
        operated,
    });
    barrier(client);
}

pub(super) fn input(client: &mut TestMirrorClient, tid: TerminalId, key: InputKey) {
    client.send(&MirrorFrame::Input {
        seq: 1,
        terminal: tid.into_uuid().into_bytes(),
        action: InputAction::Key(key),
    });
    barrier(client);
}

pub(super) fn size_of(app: &App, tid: TerminalId) -> (u16, u16) {
    let session = &app.sessions[&tid];
    (session.cols(), session.rows())
}

impl Fx {
    pub(super) fn size(&self) -> (u16, u16) {
        size_of(&self.app, self.tid)
    }

    pub(super) fn resizes(&self) -> Vec<(u16, u16, usize)> {
        self.fake.lock().unwrap().resizes().to_vec()
    }

    pub(super) fn viewer(&self, peer: u8) -> TestMirrorClient {
        connect(&self.app, self.pid, peer, "laptop")
    }

    pub(super) fn sync(&mut self, after: Duration) {
        self.app.sync_remote_fit(self.t0 + after);
    }

    /// A viewer whose operated fit of `LAPTOP` is in force.
    pub(super) fn fitted(&mut self) -> TestMirrorClient {
        let mut client = self.viewer(A);
        fit(&mut client, self.tid, Some(LAPTOP), true);
        self.sync(Duration::ZERO);
        assert_eq!(self.size(), LAPTOP);
        client
    }

    /// Sets the owner as the operator only: unlike an entry point (`remote_fit_owner`), it resizes nothing
    /// and keeps the time of the last size change.
    pub(super) fn owner_operates(&mut self) {
        let entry = self.app.remote_fits.terminals.get_mut(&self.tid);
        entry.expect("an operated terminal").operator = Operator::Owner;
    }

    /// Closes the connection of `client` and answers when the host marked its slot lost.
    pub(super) fn lose(&mut self, client: TestMirrorClient) -> Instant {
        drop(client);
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            self.sync(ms(500));
            let lost = self.app.remote_fits.slots.iter().find_map(|s| s.1.lost_at);
            if let Some(at) = lost {
                return at;
            }
            assert!(Instant::now() < end, "the slot was never marked lost");
            std::thread::yield_now();
        }
    }
}

#[test]
fn an_operated_fit_resizes_the_terminal_in_phase_a_while_minimized() {
    let mut f = fx();
    let mut c = f.viewer(A);
    f.app.set_window_minimized(true);
    fit(&mut c, f.tid, Some(LAPTOP), true);
    f.app.render().unwrap();
    assert_eq!(f.size(), LAPTOP);
    assert_eq!(f.resizes().last(), Some(&(160, 45, 0)));
    assert_eq!(f.app.sized_for(f.tid), Some("laptop"));
}

#[test]
fn the_layout_pass_keeps_the_fitted_size() {
    let mut f = fx();
    let _c = f.fitted();
    let before = f.resizes().len();
    lay_out(&mut f.app, HOST_SIZE);
    lay_out(&mut f.app, HOST_SIZE);
    assert_eq!(f.size(), LAPTOP);
    assert_eq!(f.resizes().len(), before);
}

#[test]
fn a_host_window_resize_caps_the_fit_and_is_what_comes_back() {
    let mut f = fx();
    let mut c = f.fitted();
    lay_out(&mut f.app, (120, 30));
    assert_eq!(f.size(), (120, 30));
    // The layout is no larger than the wish any more: nothing is made smaller for the viewer.
    assert_eq!(f.app.sized_for(f.tid), None);
    fit(&mut c, f.tid, None, false);
    f.sync(ms(1000));
    assert_eq!(f.size(), (120, 30));
}

#[test]
fn a_fit_that_is_not_operated_never_takes_over_from_the_owner() {
    let mut f = fx();
    let mut c = f.viewer(A);
    fit(&mut c, f.tid, Some(LAPTOP), false);
    let before = f.resizes().len();
    f.sync(Duration::ZERO);
    assert_eq!(f.size(), HOST_SIZE);
    assert_eq!(f.resizes().len(), before);
}

#[test]
fn a_reconnect_within_ten_seconds_causes_no_resize() {
    let mut f = fx();
    let c = f.fitted();
    let before = f.resizes().len();
    let lost = f.lose(c);
    let mut again = f.viewer(A);
    fit(&mut again, f.tid, Some(LAPTOP), false);
    f.app.sync_remote_fit(lost + Duration::from_secs(5));
    f.app.sync_remote_fit(lost + FIT_GRACE + ms(1000));
    assert_eq!(f.size(), LAPTOP);
    assert_eq!(f.resizes().len(), before);
}

#[test]
fn ten_seconds_after_the_connection_is_lost_the_size_comes_back() {
    let mut f = fx();
    let c = f.fitted();
    let lost = f.lose(c);
    f.app.sync_remote_fit(lost + FIT_GRACE - ms(100));
    assert_eq!(f.size(), LAPTOP);
    assert_eq!(
        f.app.frame_deadlines.deadline_of(DeadlineKind::RemoteFit),
        Some(lost + FIT_GRACE)
    );
    f.app.sync_remote_fit(lost + FIT_GRACE);
    assert_eq!(f.size(), HOST_SIZE);
    assert_eq!(
        f.app.frame_deadlines.deadline_of(DeadlineKind::RemoteFit),
        None
    );
}

#[test]
fn a_reconnect_after_the_owner_operated_does_not_take_the_size() {
    let mut f = fx();
    let c = f.fitted();
    f.lose(c);
    f.owner_operates();
    f.sync(ms(1000));
    assert_eq!(f.size(), HOST_SIZE);
    let mut again = f.viewer(A);
    fit(&mut again, f.tid, Some(LAPTOP), false);
    f.sync(ms(2000));
    assert_eq!(f.size(), HOST_SIZE);
}

#[test]
fn a_second_viewer_that_operates_takes_the_size() {
    let mut f = fx();
    let mut a = f.fitted();
    let mut b = f.viewer(B);
    fit(&mut b, f.tid, Some((120, 40)), true);
    f.sync(ms(1000));
    assert_eq!(f.size(), (120, 40));
    fit(&mut a, f.tid, Some(LAPTOP), false);
    f.sync(ms(2000));
    assert_eq!(f.size(), (120, 40));
}

#[test]
fn input_from_a_viewer_takes_the_size_back() {
    let mut f = fx();
    let mut c = f.fitted();
    f.owner_operates();
    f.sync(ms(1000));
    assert_eq!(f.size(), HOST_SIZE);
    input(&mut c, f.tid, InputKey::Enter);
    f.app.sync_remote_input();
    assert_eq!(f.size(), LAPTOP);
    // Resized before the key was written.
    assert_eq!(f.resizes().last(), Some(&(160, 45, 0)));
    assert_eq!(f.fake.lock().unwrap().outgoing(), b"\r");
}

#[test]
fn a_scroll_right_after_a_fit_is_not_cancelled() {
    let mut f = fx();
    let lines: String = (0..300).map(|n| format!("line {n}\r\n")).collect();
    f.fake.lock().unwrap().push_incoming(lines.as_bytes());
    f.app.test_pump_all_sessions();
    let mut c = f.viewer(A);
    fit(&mut c, f.tid, Some(LAPTOP), true);
    input(&mut c, f.tid, InputKey::ScrollUp);
    f.sync(Duration::ZERO);
    f.app.sync_remote_input();
    assert_eq!(f.size(), LAPTOP);
    assert!(f.app.sessions[&f.tid].is_scrolled());
}

#[test]
fn twenty_fits_in_200_ms_resize_once_and_the_newest_wins_at_the_deadline() {
    let mut f = fx();
    let mut c = f.viewer(A);
    let before = f.resizes().len();
    for n in 0..20u16 {
        fit(&mut c, f.tid, Some((100 + n, 45)), true);
        f.sync(ms(u64::from(n) * 9));
    }
    assert_eq!(f.size(), (100, 45));
    assert_eq!(f.resizes().len(), before + 1);
    assert_eq!(
        f.app.frame_deadlines.deadline_of(DeadlineKind::RemoteFit),
        Some(f.t0 + ms(200))
    );
    f.sync(ms(200));
    assert_eq!(f.size(), (119, 45));
    assert_eq!(f.resizes().len(), before + 2);
}

#[test]
fn a_due_remote_fit_deadline_runs_on_a_hidden_window() {
    let mut f = fx();
    let mut c = f.fitted();
    f.app.set_window_minimized(true);
    fit(&mut c, f.tid, Some((120, 40)), true);
    f.sync(ms(10));
    assert_eq!(f.size(), LAPTOP);
    assert!(!f.app.wake_hidden_for_phase_a_deadlines(f.t0 + ms(199)));
    assert!(f.app.wake_hidden_for_phase_a_deadlines(f.t0 + ms(200)));
    assert_eq!(
        f.app.frame_deadlines.deadline_of(DeadlineKind::RemoteFit),
        None
    );
    f.app.render().unwrap();
    assert_eq!(f.size(), (120, 40));
}

#[test]
fn a_fit_from_an_ended_epoch_is_not_applied() {
    let mut f = fx();
    let mut c = f.viewer(A);
    fit(&mut c, f.tid, Some(LAPTOP), true);
    f.app.messaging_nets[&f.pid].guard.advance_epoch();
    f.sync(Duration::ZERO);
    assert_eq!(f.size(), HOST_SIZE);
}

#[test]
fn leaving_messaging_restores_the_size_at_once() {
    // Inside the 200 ms interval both times: giving the size back never waits.
    let mut f = fx();
    let _c = f.fitted();
    let resp = f.app.handle_ipc_request(IpcRequest::MsgLeave {
        terminal: f.tid.into_uuid().to_string(),
    });
    assert!(resp.ok, "{resp:?}");
    f.sync(ms(1));
    assert_eq!(f.size(), HOST_SIZE);

    let mut g = fx();
    let _c = g.fitted();
    g.app.end_messaging_epoch(g.pid, false);
    g.sync(ms(1));
    assert_eq!(g.size(), HOST_SIZE);
}

#[test]
fn a_terminal_of_a_project_never_shown_is_fitted_within_the_window_layout() {
    let mut f = fx();
    let (pid, tid, _fake) = f.app.test_add_project_with_fake_terminal();
    set_passcode(&mut f.app, pid);
    join(&mut f.app, tid);
    assert_eq!(size_of(&f.app, tid), (80, 24));
    let mut c = connect(&f.app, pid, A, "laptop");
    fit(&mut c, tid, Some(LAPTOP), true);
    f.sync(Duration::ZERO);
    assert_eq!(size_of(&f.app, tid), LAPTOP);
    // The window shrinks while another project is shown: the fit is capped all the same.
    lay_out(&mut f.app, (120, 30));
    assert_eq!(size_of(&f.app, tid), (120, 30));
}

#[test]
fn a_new_terminal_starts_at_the_layout_size_while_the_active_one_is_fitted() {
    let mut app = App::new_test_app().unwrap();
    app.enable_fake_spawn_for_test();
    let mut f = fx_of(app);
    let _c = f.fitted();
    let shell = if cfg!(windows) {
        NewTerminalShell::Ps7
    } else {
        NewTerminalShell::LoginShell
    };
    let button = f.app.spawn_terminal(shell).unwrap();
    assert_eq!(size_of(&f.app, button), HOST_SIZE);

    f.app.set_active_terminal(f.tid);
    let before: Vec<TerminalId> = f.app.sessions.keys().copied().collect();
    let resp = f.app.handle_ipc_request(IpcRequest::TerminalOpen {
        terminal: f.tid.into_uuid().to_string(),
        shell: None,
        cwd: None,
        command: Vec::new(),
        close_on_exit: false,
        role: None,
        desc: None,
        auto_enter: true,
        raw: false,
        share_screen: true,
        background: false,
    });
    assert!(resp.ok, "{resp:?}");
    let opened = f.app.sessions.keys().find(|t| !before.contains(t));
    assert_eq!(size_of(&f.app, *opened.expect("a new session")), HOST_SIZE);
}

#[test]
fn closing_or_exiting_a_fitted_terminal_forgets_it() {
    let mut f = fx();
    let _c = f.fitted();
    f.app.close_terminal(f.tid);
    assert!(f.app.remote_fits.terminals.is_empty());
    f.sync(ms(1000));
    lay_out(&mut f.app, HOST_SIZE);
    assert!(f.app.remote_fits.terminals.is_empty());
    assert_eq!(f.app.sized_for(f.tid), None);

    let mut g = fx();
    let _c = g.fitted();
    g.app.simulate_session_exit_status(
        g.tid,
        ProcessExitStatus {
            code: Some(1),
            success: false,
            signal: None,
        },
    );
    assert!(g.app.terminal_is_dead(g.tid));
    // The frame that reaped it: the size comes back, then nothing is kept. Inside the
    // 200 ms interval: an exit never waits.
    g.sync(ms(1));
    assert_eq!(g.app.sized_for(g.tid), None);
    assert!(g.app.remote_fits.terminals.is_empty());
    assert_eq!(g.size(), HOST_SIZE);
}

#[test]
fn a_remote_fit_asks_for_its_own_time_behind_a_stale_deadline_on_a_hidden_window() {
    let mut f = fx();
    let c = f.fitted();
    let lost = f.lose(c);
    f.app.state_mut().window_state.minimized = true;
    let now = Instant::now();
    let past = now.checked_sub(Duration::from_secs(1)).expect("clock");
    f.app
        .frame_deadlines
        .arm(DeadlineKind::PreviewRefresh, past, now);

    f.app.sync_remote_fit(now);

    let at = lost + FIT_GRACE;
    assert_eq!(
        f.app.frame_deadlines.deadline_of(DeadlineKind::RemoteFit),
        Some(at)
    );
    assert_eq!(f.app.window().test_pending_frame_at(), Some(at));
}

#[test]
fn a_window_never_laid_out_gives_the_terminals_own_size_back() {
    let mut f = fx();
    // As in a window that started minimized.
    f.app.remote_fits.layout = None;
    let mut c = f.fitted();
    fit(&mut c, f.tid, None, false);
    f.sync(ms(1000));
    assert_eq!(f.size(), HOST_SIZE);
}

#[test]
fn a_layout_pass_with_no_active_project_still_records_the_layout() {
    let mut f = fx();
    let tree = tree_of(&mut f.app, (120, 30));
    f.app.state_mut().active_project = None;
    f.app.resize_all_project_sessions_to_layout(&tree);
    assert_eq!(f.app.remote_fits.layout, Some((120, 30)));
}

#[test]
fn a_resize_in_phase_a_is_drawn_in_full() {
    let mut f = fx();
    let mut c = f.viewer(A);
    fit(&mut c, f.tid, Some(LAPTOP), true);
    f.app.frame_policy = Default::default();
    f.sync(Duration::ZERO);
    assert_eq!(f.size(), LAPTOP);
    assert!(f.app.frame_policy.must_be_full());
}

/// The main terminal header's status label after the post-pass of the fit.
fn header_label(app: &mut App, tid: TerminalId) -> Option<StatusLabel> {
    let mut tree = tree_of(app, HOST_SIZE);
    for node in &mut tree.nodes {
        if let WidgetNode::MainTerminalContainer {
            active_terminal,
            status_label,
            ..
        } = node
        {
            *active_terminal = Some(tid);
            *status_label = Some(StatusLabel::plain("Running", StatusTone::Success));
        }
    }
    app.mark_remote_fit(&mut tree);
    label_of(tree)
}

fn label_of(tree: WidgetTree) -> Option<StatusLabel> {
    tree.nodes.into_iter().find_map(|node| match node {
        WidgetNode::MainTerminalContainer { status_label, .. } => status_label,
        _ => None,
    })
}

fn last_part(label: &StatusLabel) -> &LabelPart {
    label.parts.last().expect("a part")
}

#[test]
fn a_fitted_terminal_names_its_pc_in_the_header() {
    let mut f = fx();
    let _c = f.fitted();
    let label = header_label(&mut f.app, f.tid).expect("a label");
    assert_eq!(
        last_part(&label),
        &LabelPart::Text(" · Sized for laptop".into())
    );
    assert_eq!(label.text(), "Running · Sized for laptop");
    assert_eq!(label.tone, StatusTone::Success);

    // With no other label it stands alone.
    let mut tree = tree_of(&mut f.app, HOST_SIZE);
    for node in &mut tree.nodes {
        if let WidgetNode::MainTerminalContainer {
            active_terminal,
            status_label,
            ..
        } = node
        {
            *active_terminal = Some(f.tid);
            *status_label = None;
        }
    }
    f.app.mark_remote_fit(&mut tree);
    assert_eq!(
        label_of(tree),
        Some(StatusLabel::plain("Sized for laptop", StatusTone::Running))
    );

    assert!(f.app.take_back_size(f.tid));
    let label = header_label(&mut f.app, f.tid).expect("a label");
    assert_eq!(label.text(), "Running");

    // A wish no smaller than the layout changes nothing, so nothing is named.
    let mut g = fx();
    let mut c = g.viewer(A);
    fit(&mut c, g.tid, Some(HOST_SIZE), true);
    g.sync(Duration::ZERO);
    let label = header_label(&mut g.app, g.tid).expect("a label");
    assert_eq!(label.text(), "Running");
}

#[test]
fn a_built_tree_carries_the_sized_for_label() {
    let mut f = fx();
    let _c = f.fitted();
    let label = label_of(f.app.test_build_widget_tree()).expect("a label");
    assert_eq!(
        last_part(&label),
        &LabelPart::Text(" · Sized for laptop".into())
    );
}

#[test]
fn the_label_follows_the_layout_of_the_same_frame() {
    let mut f = fx();
    let mut c = f.viewer(A);
    fit(&mut c, f.tid, Some(MIN_FIT), true);
    f.sync(Duration::ZERO);
    // A layout that equals the wish: the terminal is not made smaller.
    lay_out(&mut f.app, MIN_FIT);
    assert_eq!(f.app.sized_for(f.tid), None);

    // The frame lays the window out larger, while the session keeps its size.
    f.app.render().unwrap();
    assert!(
        f.app.remote_fits.layout > Some(MIN_FIT),
        "the window is larger"
    );
    assert_eq!(f.size(), MIN_FIT);
    let label = label_of(f.app.last_tree.take().expect("a tree")).expect("a label");
    assert_eq!(
        last_part(&label).clone(),
        LabelPart::Text(" · Sized for laptop".into()),
        "{label:?}"
    );
}
