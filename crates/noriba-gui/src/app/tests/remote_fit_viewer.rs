//! #479: when the viewing PC tells the host PC which size it can show.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use noriba_messaging::mirror::{FitTarget, InputKey, TerminalState, WaitKinds, WireStatus};

use super::remote_fit::{LAPTOP, lay_out, ms};
use super::remote_fit_owner::{QuietHost, drawn_centre};
use crate::app::{App, DeadlineKind, InputRouter};
use crate::messaging::mirror_watch::{InboxEvent, PeerKey, RemoteInbox};
use crate::state::ids::TerminalId;
use crate::state::project::ProjectPasscode;
use crate::window::MouseButton;

const REMOTE_ID: [u8; 16] = [9; 16];
const OTHER_ID: [u8; 16] = [8; 16];

type Sent = (PeerKey, Option<FitTarget>, bool);

fn peer() -> PeerKey {
    PeerKey { instance: [7; 16] }
}

struct View {
    app: App,
    local: TerminalId,
    /// The remote terminal `REMOTE_ID`.
    rid: TerminalId,
    inbox: Arc<Mutex<RemoteInbox>>,
    t0: Instant,
}

/// A focused app laid out at `LAPTOP`, its local terminal active, with one shared remote terminal of a 1.2.0 peer.
fn setup() -> View {
    let mut app = App::new_test_app().unwrap();
    let pid = app.state().active_project.expect("seeded project");
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .passcode = ProjectPasscode::set_in_store("pw-shared-secret");
    app.sync_messaging_hosts();
    let (local, _fake) = app.test_seed_fake_session();
    let rid = app.test_seed_remote_terminal(pid, 80, 24, b"$ ");
    app.state_mut()
        .remote
        .peer_mut(&peer())
        .unwrap()
        .app_version = "1.2.0".into();
    let inbox = app.test_remote_inbox(pid);
    app.test_record_remote_fit();
    app.set_window_active_for_test(true);
    app.set_active_terminal(local);
    lay_out(&mut app, LAPTOP);
    View {
        app,
        local,
        rid,
        inbox,
        t0: Instant::now(),
    }
}

fn target(terminal: [u8; 16], size: (u16, u16)) -> Option<FitTarget> {
    Some(FitTarget {
        terminal,
        cols: size.0,
        lines: size.1,
    })
}

fn operated(terminal: [u8; 16]) -> Sent {
    (peer(), target(terminal, LAPTOP), true)
}

fn quiet(terminal: [u8; 16]) -> Sent {
    (peer(), target(terminal, LAPTOP), false)
}

fn released() -> Sent {
    (peer(), None, false)
}

impl View {
    fn sync(&mut self, after: u64) {
        self.app.sync_viewer_fit(self.t0 + ms(after));
    }

    /// A person makes `tid` the active terminal.
    fn select(&mut self, tid: TerminalId) {
        self.app.set_active_terminal(tid);
        self.app.note_user_selected();
    }

    /// The remote terminal is selected and its fit has gone out.
    fn showing() -> Self {
        let mut v = setup();
        v.select(v.rid);
        v.sync(0);
        v.sync(300);
        assert_eq!(v.sent(), vec![operated(REMOTE_ID)]);
        v
    }

    fn sent(&self) -> Vec<Sent> {
        self.app.test_remote_fit_sent()
    }

    /// What was sent after the first `n`.
    fn since(&self, n: usize) -> Vec<Sent> {
        self.sent().split_off(n)
    }

    /// The peer lists `terminals`, each with whether it shares its screen.
    fn list(&mut self, terminals: &[([u8; 16], bool)]) {
        let all = terminals
            .iter()
            .map(|&(id, shares_screen)| TerminalState {
                id,
                name: "claude (mac)".into(),
                role: String::new(),
                cols: 80,
                lines: 24,
                status: WireStatus::Idle,
                waiting: None,
                shares_screen,
            })
            .collect();
        self.inbox
            .lock()
            .unwrap()
            .events
            .push(InboxEvent::Terminals {
                peer: peer(),
                all,
                kinds: WaitKinds::new(),
            });
        self.app.sync_remote_terminals(Instant::now());
    }

    /// A second remote terminal, `OTHER_ID`.
    fn other(&mut self) -> TerminalId {
        self.list(&[(REMOTE_ID, true), (OTHER_ID, true)]);
        let remote = &self.app.state().remote;
        remote
            .terminals_of_peer(&peer())
            .into_iter()
            .find(|&t| remote.get(t).is_some_and(|t| t.remote_id == OTHER_ID))
            .expect("the second remote terminal")
    }
}

#[test]
fn a_selected_remote_terminal_is_sent_after_300_ms_as_operated() {
    let mut v = setup();
    v.select(v.rid);
    v.sync(0);
    v.sync(299);
    assert_eq!(v.sent(), Vec::new());
    v.sync(300);
    assert_eq!(v.sent(), vec![operated(REMOTE_ID)]);
    v.sync(2000);
    assert_eq!(v.sent().len(), 1);
}

#[test]
fn a_waiting_fit_arms_its_own_deadline_and_a_sent_one_clears_it() {
    let mut v = setup();
    v.select(v.rid);
    v.sync(0);
    let armed = |v: &View| v.app.frame_deadlines.deadline_of(DeadlineKind::RemoteFit);
    assert_eq!(armed(&v), Some(v.t0 + ms(300)));
    // The host side of the same Phase A keeps it.
    v.app.sync_remote_fit(v.t0 + ms(100));
    assert_eq!(armed(&v), Some(v.t0 + ms(300)));
    v.sync(300);
    assert_eq!(armed(&v), None);
}

#[test]
fn terminals_passed_over_quickly_are_never_sent() {
    let mut v = setup();
    let other = v.other();
    v.select(v.rid);
    v.sync(0);
    v.select(other);
    v.sync(100);
    v.select(v.local);
    v.sync(200);
    v.sync(2000);
    assert_eq!(v.sent(), Vec::new());
}

#[test]
fn a_to_b_and_back_within_300_ms_sends_a_again() {
    let mut v = View::showing();
    let other = v.other();
    v.select(other);
    v.sync(400);
    assert_eq!(v.since(1), vec![released()]);
    v.select(v.rid);
    v.sync(500);
    v.sync(800);
    assert_eq!(v.since(1), vec![released(), operated(REMOTE_ID)]);
}

#[test]
fn a_press_on_the_remote_body_sends_at_once() {
    let mut v = setup();
    v.app.set_active_terminal(v.rid);
    v.app.render().unwrap();
    v.app.test_layout_frame();
    let before = v.sent().len();
    let (x, y) = drawn_centre(&v.app);
    InputRouter::new().on_mouse_down(&mut v.app, &mut QuietHost, MouseButton::Left, x, y, 0);
    let layout = v.app.remote_fits.layout.expect("a layout pass ran");
    assert_eq!(
        v.since(before),
        vec![(peer(), target(REMOTE_ID, layout), true)]
    );
}

#[test]
fn a_scroll_or_reply_sends_the_waiting_fit_first() {
    let mut v = setup();
    v.app.test_record_remote_input_sends(true);
    v.app.set_active_terminal(v.rid);
    v.sync(0);
    assert!(v.app.send_remote_active_key(InputKey::ScrollUp));
    assert_eq!(v.sent(), vec![operated(REMOTE_ID)]);

    lay_out(&mut v.app, (120, 40));
    v.sync(1000);
    v.app.test_open_remote_input(v.rid);
    v.app.test_send_remote_input_key(InputKey::Enter);
    assert_eq!(
        v.since(1),
        vec![(peer(), target(REMOTE_ID, (120, 40)), true)]
    );
    assert_eq!(v.app.test_remote_input_sends().len(), 2);
}

#[test]
fn a_scroll_with_nothing_waiting_sends_no_fit() {
    let mut v = View::showing();
    v.app.test_record_remote_input_sends(true);
    assert!(v.app.send_remote_active_key(InputKey::ScrollUp));
    assert_eq!(v.since(1), Vec::new());
}

#[test]
fn a_layout_change_is_sent_after_300_ms_as_not_operated() {
    let mut v = View::showing();
    lay_out(&mut v.app, (130, 40));
    v.sync(1000);
    lay_out(&mut v.app, (120, 40));
    v.sync(1200);
    v.sync(1499);
    assert_eq!(v.since(1), Vec::new());
    v.sync(1500);
    assert_eq!(
        v.since(1),
        vec![(peer(), target(REMOTE_ID, (120, 40)), false)]
    );
}

#[test]
fn an_automatic_switch_to_a_remote_terminal_is_not_operated() {
    let mut v = setup();
    v.app.set_active_terminal(v.rid);
    v.sync(0);
    v.sync(300);
    assert_eq!(v.sent(), vec![quiet(REMOTE_ID)]);
}

#[test]
fn focus_coming_back_is_operated_and_losing_it_sends_no_none() {
    let mut v = View::showing();
    v.app.set_window_focus(false);
    v.sync(1000);
    v.sync(2000);
    assert_eq!(v.since(1), Vec::new());
    v.app.set_window_focus(true);
    v.sync(3000);
    v.sync(3299);
    assert_eq!(v.since(1), Vec::new());
    v.sync(3300);
    assert_eq!(v.since(1), vec![operated(REMOTE_ID)]);
}

#[test]
fn losing_the_focus_makes_a_waiting_fit_not_operated() {
    let mut v = setup();
    v.select(v.rid);
    v.sync(0);
    v.app.set_window_focus(false);
    v.sync(100);
    v.sync(300);
    assert_eq!(v.sent(), vec![quiet(REMOTE_ID)]);
}

#[test]
fn losing_the_focus_before_any_look_makes_the_fit_not_operated() {
    let mut v = setup();
    v.select(v.rid);
    v.app.set_window_focus(false);
    v.sync(0);
    v.sync(300);
    assert_eq!(v.sent(), vec![quiet(REMOTE_ID)]);
}

#[test]
fn losing_the_focus_tells_the_host_about_a_fit_it_still_holds() {
    let mut v = setup();
    // No recorder: the fit reaches the watcher, whose peer never connected, so it stays unsent.
    v.app.viewer_fit.stop_recording();
    v.select(v.rid);
    v.sync(0);
    v.sync(300);
    let pid = v.app.state().active_project.expect("seeded project");
    let held = |v: &View| v.app.messaging_hosts()[&pid].test_desired_fit(&peer());
    assert_eq!(held(&v), Some((target(REMOTE_ID, LAPTOP), true)));
    v.app.set_window_focus(false);
    assert_eq!(held(&v), Some((target(REMOTE_ID, LAPTOP), false)));
}

#[test]
fn the_terminal_is_wanted_by_the_time_its_fit_is_handed_over() {
    let mut v = setup();
    v.select(v.rid);
    assert!(!v.app.remote_last_wants.contains_key(&peer()));
    v.sync(0);
    v.sync(300);
    assert_eq!(v.sent(), vec![operated(REMOTE_ID)]);
    assert!(v.app.remote_last_wants[&peer()].1.contains(&REMOTE_ID));
}

#[test]
fn another_terminal_or_minimizing_sends_none_at_once() {
    let mut v = View::showing();
    v.select(v.local);
    v.sync(400);
    assert_eq!(v.since(1), vec![released()]);
    v.select(v.rid);
    v.sync(500);
    v.sync(800);
    v.app.set_window_minimized(true);
    assert_eq!(
        v.since(2),
        vec![operated(REMOTE_ID), released()],
        "without a frame"
    );
    v.sync(2000);
    assert_eq!(v.sent().len(), 4);
}

#[test]
fn restoring_without_focus_is_not_operated() {
    let mut v = View::showing();
    v.app.set_window_focus(false);
    v.app.set_window_minimized(true);
    v.app.set_window_minimized(false);
    v.sync(1000);
    v.sync(1300);
    assert_eq!(v.since(1), vec![released(), quiet(REMOTE_ID)]);
}

#[test]
fn occlusion_sends_nothing() {
    let mut v = View::showing();
    v.app.set_window_occluded(true);
    v.sync(1000);
    v.app.set_window_occluded(false);
    v.sync(2000);
    v.sync(3000);
    assert_eq!(v.since(1), Vec::new());
}

#[test]
fn a_preview_card_alone_sends_nothing() {
    let mut v = setup();
    assert!(
        v.app.remote_wants()[&peer()].contains(&REMOTE_ID),
        "the card asks for its screen"
    );
    v.sync(0);
    v.sync(1000);
    assert_eq!(v.sent(), Vec::new());
}

#[test]
fn a_no_screen_terminal_sends_nothing_until_it_shares() {
    let mut v = setup();
    v.list(&[(REMOTE_ID, false)]);
    v.select(v.rid);
    v.sync(0);
    v.sync(1000);
    assert_eq!(v.sent(), Vec::new());
    v.list(&[(REMOTE_ID, true)]);
    v.sync(2000);
    v.sync(2300);
    assert_eq!(v.sent(), vec![operated(REMOTE_ID)]);
}
