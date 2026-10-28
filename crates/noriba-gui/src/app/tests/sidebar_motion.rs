//! #140 (spec §4): the sidebar motion runs on its own `SidebarMotion`
//! deadline, only while something moves, and its frames are full.

use std::time::{Duration, Instant};

use noriba_config::settings::SettingsState;

use crate::app::frame_deadlines::AMBIENT_SNAP_SLACK;
use crate::app::{App, DeadlineKind};
use crate::state::window_state::PowerSource;

const COMMAND: &[u8] = b"\x1b]133;C\x1b\\";
const WORKING: &[u8] = b"\x1b]7501;state=working\x07";
const DONE: &[u8] = b"\x1b]133;D;0\x1b\\";

/// A shell command starts (OSC 133 C), then the agent says it works (OSC 7501), as
/// in real use: one sync step applies all 7501 events before the 133 ones.
fn start_agent(app: &mut App, fake: &std::sync::Arc<std::sync::Mutex<noriba_pty::FakePty>>) {
    fake.lock().unwrap().push_incoming(COMMAND);
    app.test_pump_all_sessions();
    app.sync_shell_integration_events();
    fake.lock().unwrap().push_incoming(WORKING);
    app.test_pump_all_sessions();
    app.sync_shell_integration_events();
}

/// An app whose active terminal is running a command as an agent (#144: OSC 7501 working).
fn running_app() -> (App, std::sync::Arc<std::sync::Mutex<noriba_pty::FakePty>>) {
    let mut app = App::new_test_app().unwrap();
    let (_, fake) = app.test_seed_fake_session();
    start_agent(&mut app, &fake);
    (app, fake)
}

/// Renders one frame and returns the window the frame's `now` lies in.
fn frame(app: &mut App) -> (Instant, Instant) {
    let before = Instant::now();
    app.render().unwrap();
    (before, Instant::now())
}

fn within(at: Option<Instant>, window: (Instant, Instant), interval_ms: u64) -> bool {
    let interval = Duration::from_millis(interval_ms);
    at.is_some_and(|at| at >= window.0 + interval && at <= window.1 + interval)
}

#[test]
fn a_running_terminal_arms_the_motion_deadline_one_interval_ahead() {
    let (mut app, _fake) = running_app();
    assert_eq!(app.test_motion_deadline(), None, "nothing rendered yet");
    let window = frame(&mut app);
    assert!(
        within(app.test_motion_deadline(), window, 100),
        "{:?}",
        app.test_motion_deadline()
    );
}

#[test]
fn motion_deadline_is_disarmed_when_nothing_moves() {
    let (mut app, fake) = running_app();
    frame(&mut app);
    assert!(app.test_motion_deadline().is_some());
    fake.lock().unwrap().push_incoming(DONE);
    app.test_pump_all_sessions();
    app.sync_shell_integration_events();
    frame(&mut app);
    assert_eq!(app.test_motion_deadline(), None);
}

#[test]
fn motion_deadline_is_rearmed_by_the_first_frame_after_a_hidden_stretch() {
    let (mut app, _fake) = running_app();
    frame(&mut app);
    assert!(app.test_motion_deadline().is_some());
    app.test_state_mut().window_state.minimized = true;
    frame(&mut app);
    // The wake-up fired while hidden and the frame was skipped: the deadline
    // is left in the past (a not-yet-due one would simply be kept).
    let past = Instant::now() - Duration::from_secs(1);
    app.frame_deadlines
        .arm(DeadlineKind::SidebarMotion, past, Instant::now());
    assert_eq!(app.test_motion_deadline(), Some(past));
    app.test_state_mut().window_state.minimized = false;
    let window = frame(&mut app);
    // #148: snapped to the shared grid, so within [now + interval - slack, now + 2 * interval - slack).
    let interval = Duration::from_millis(100);
    assert!(
        app.test_motion_deadline()
            .is_some_and(|at| at + AMBIENT_SNAP_SLACK >= window.0 + interval
                && at + AMBIENT_SNAP_SLACK < window.1 + interval * 2),
        "{:?}",
        app.test_motion_deadline()
    );
}

#[test]
fn a_due_motion_frame_is_full_and_skips_the_spinner_invalidate() {
    let (mut app, _fake) = running_app();
    frame(&mut app);
    let armed = app
        .test_motion_deadline()
        .expect("armed by the first frame");
    app.frame_policy.frame_presented(false, false);
    assert!(!app.test_frame_policy_must_be_full());

    // The deadline is due: the sync marks the next frame full.
    let tree = app.last_tree.take().unwrap();
    app.sync_sidebar_motion_deadline(&tree, armed);
    assert!(
        app.test_frame_policy_must_be_full(),
        "motion is time-driven"
    );
    app.last_tree = Some(tree);

    // A frame while the deadline runs leaves the v0.4.6 spinner tick alone.
    let stale = Instant::now() - Duration::from_secs(5);
    app.last_spinner_tick = stale;
    frame(&mut app);
    assert_eq!(app.test_last_spinner_tick(), stale);
}

#[test]
fn motion_off_arms_no_deadline() {
    let mut settings = SettingsState::default();
    settings.sidebar.motion = false;
    let mut app = App::new_test_app_with_settings(settings).unwrap();
    let (_, fake) = app.test_seed_fake_session();
    start_agent(&mut app, &fake);
    frame(&mut app);
    assert_eq!(app.test_motion_deadline(), None);
}

#[test]
fn deferred_interval_applies_in_the_background_on_battery() {
    let (mut app, _fake) = running_app();
    app.set_window_focus(false);
    app.test_state_mut().window_state.power_source = PowerSource::Battery;
    let window = frame(&mut app);
    assert!(
        within(app.test_motion_deadline(), window, 250),
        "{:?}",
        app.test_motion_deadline()
    );
}

/// A tree holding one tile and no rows, to isolate what the tile arms.
fn tile_only_tree(running: bool, waiting: usize, appeal: bool) -> crate::widget_tree::WidgetTree {
    use crate::state::ids::ProjectId;
    use crate::widget_tree::node::RailTileRow;
    use crate::widget_tree::{WidgetNode, WidgetTree};
    use noriba_gallery::primitives::Rect;
    WidgetTree {
        root_rect: Rect::default(),
        nodes: vec![WidgetNode::Sidebar {
            rect: Rect::default(),
            collapsed: true,
            tiles: vec![RailTileRow {
                pid: ProjectId::new(),
                rect: Rect::default(),
                name: "p".into(),
                active: false,
                waiting,
                running,
                process: false,
                errors: 0,
                done: 0,
                appeal,
            }],
            rail_scroll_y: 0.0,
            current: Vec::new(),
            elsewhere: Vec::new(),
            panel_scroll_y: 0.0,
            current_heading: None,
            elsewhere_heading: None,
        }],
    }
}

#[test]
fn a_running_tile_outranked_by_a_wait_count_does_not_arm_motion() {
    use crate::app::sidebar::tree_has_sidebar_motion;
    assert!(!tree_has_sidebar_motion(&tile_only_tree(true, 1, false)));
    assert!(tree_has_sidebar_motion(&tile_only_tree(true, 0, false)));
}

#[test]
fn a_plain_process_shows_a_gear_and_does_not_arm_motion() {
    use crate::widget_tree::WidgetNode;
    let mut app = App::new_test_app().unwrap();
    let (tid, fake) = app.test_seed_fake_session();
    fake.lock().unwrap().push_incoming(COMMAND);
    app.test_pump_all_sessions();
    app.sync_shell_integration_events();
    frame(&mut app);
    assert_eq!(app.test_motion_deadline(), None, "a process never moves");
    let tree = app.test_build_widget_tree();
    let (row_process, row_running, tile_process, tile_running) = tree
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::Sidebar { current, tiles, .. } => {
                let row = current.iter().find(|r| r.tid == tid)?;
                Some((
                    row.is_process,
                    row.is_running,
                    tiles.iter().any(|t| t.process),
                    tiles.iter().any(|t| t.running),
                ))
            }
            _ => None,
        })
        .expect("a sidebar row for the terminal");
    assert!(row_process && !row_running, "the row is a process");
    assert!(tile_process && !tile_running, "the tile is a process");
}

#[test]
fn an_agent_still_spins_and_arms_motion() {
    use crate::widget_tree::WidgetNode;
    let (mut app, _fake) = running_app();
    frame(&mut app);
    assert!(app.test_motion_deadline().is_some());
    let tree = app.test_build_widget_tree();
    let any = tree.nodes.iter().any(|n| match n {
        WidgetNode::Sidebar { current, tiles, .. } => {
            current.iter().any(|r| r.is_running && !r.is_process)
                && tiles.iter().any(|t| t.running && !t.process)
        }
        _ => false,
    });
    assert!(any, "agent row and tile run, neither is a process");
}
