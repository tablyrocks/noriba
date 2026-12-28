//! #140 / #158 / #272 (spec §4, §6): the bounce runs on its own `Bounce`
//! deadline (a burst every 33 ms during the hop, one wake-up per cycle at
//! rest) and the working-agent spinner on its own `Spin` deadline (every
//! 66 ms), or both deferred on the ambient `SidebarMotion` grid, only while a
//! moving dot exists, and their frames are full.

use std::time::{Duration, Instant};

use noriba_config::settings::SettingsState;
use noriba_gallery::widgets::{BOUNCE_FRAME, BOUNCE_PERIOD, SPIN_FRAME, WaitKind};

use crate::app::sidebar::{next_bounce_frame, tree_has_bounce, tree_has_spin};
use crate::app::{App, DeadlineKind};
use crate::attention::{Attention, AttentionSource};
use crate::state::window_state::PowerSource;
use crate::widget_tree::{WidgetNode, WidgetTree};

const COMMAND: &[u8] = b"\x1b]133;C\x1b\\";
const WORKING: &[u8] = b"\x1b]7501;state=working\x07";
const IDLE: &[u8] = b"\x1b]7501;state=idle\x07";

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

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

fn set_agent_idle(app: &mut App, fake: &std::sync::Arc<std::sync::Mutex<noriba_pty::FakePty>>) {
    fake.lock().unwrap().push_incoming(COMMAND);
    app.test_pump_all_sessions();
    app.sync_shell_integration_events();
    fake.lock().unwrap().push_incoming(IDLE);
    app.test_pump_all_sessions();
    app.sync_shell_integration_events();
}

/// An app whose active terminal is running a command as an agent (#144: OSC 7501 working).
pub(super) fn running_app() -> App {
    running_app_with(SettingsState::default())
}

fn running_app_with(settings: SettingsState) -> App {
    let mut app = App::new_test_app_with_settings(settings).unwrap();
    let (_, fake) = app.test_seed_fake_session();
    start_agent(&mut app, &fake);
    app
}

/// An app whose active terminal has an agent in standby (#177: OSC 7501 idle).
pub(super) fn idle_agent_app() -> App {
    let mut app = App::new_test_app().unwrap();
    let (_, fake) = app.test_seed_fake_session();
    set_agent_idle(&mut app, &fake);
    app
}

/// An app whose only terminal waits for an answer; noriba is in the background, so the wait appeals.
fn waiting_app_with(settings: SettingsState) -> App {
    let mut app = App::new_test_app_with_settings(settings).unwrap();
    let (tid, _) = app.test_seed_fake_session();
    app.test_state_mut().attention.insert(
        tid,
        Attention::Waiting {
            since: Instant::now() - Duration::from_secs(5),
            source: AttentionSource::Osc7501,
            kind: WaitKind::Question,
        },
    );
    app.set_window_focus(false);
    app.test_set_motion_origin(Instant::now());
    app
}

fn waiting_app() -> App {
    waiting_app_with(SettingsState::default())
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

/// The tree of a one-terminal app with the given appeal set on its row, tile and card.
fn tree_with(app: &mut App, row: bool, tile: bool, card: bool) -> WidgetTree {
    let mut tree = app.test_build_widget_tree();
    for n in &mut tree.nodes {
        match n {
            WidgetNode::Sidebar { current, tiles, .. } => {
                current.iter_mut().for_each(|r| r.appeal = row);
                tiles.iter_mut().for_each(|t| {
                    t.appeal = tile;
                    t.waiting = usize::from(tile);
                });
            }
            WidgetNode::PreviewCarousel { cards, .. } => {
                cards.iter_mut().for_each(|c| c.appeal = card);
            }
            _ => {}
        }
    }
    tree
}

/// Which of the `Bounce` and `SidebarMotion` deadlines are armed.
fn armed(app: &App) -> (bool, bool) {
    (
        app.test_bounce_deadline().is_some(),
        app.test_motion_deadline().is_some(),
    )
}

/// The armed `Spin` deadline, if any.
fn spin_deadline(app: &App) -> Option<Instant> {
    app.frame_deadlines.deadline_of(DeadlineKind::Spin)
}

#[test]
fn hop_schedules_the_next_frame_33ms_later() {
    let o = Instant::now();
    assert_eq!(next_bounce_frame(o + ms(100), o), o + ms(133));
    assert_eq!(next_bounce_frame(o, o), o + BOUNCE_FRAME);
    assert_eq!(next_bounce_frame(o + ms(649), o), o + ms(682));
}

#[test]
fn rest_of_cycle_schedules_the_next_hop_start() {
    let o = Instant::now();
    assert_eq!(next_bounce_frame(o + ms(700), o), o + BOUNCE_PERIOD);
    assert_eq!(next_bounce_frame(o + ms(650), o), o + BOUNCE_PERIOD);
    assert_eq!(next_bounce_frame(o + ms(2399), o), o + BOUNCE_PERIOD);
    assert_eq!(
        next_bounce_frame(o + ms(2500), o),
        o + ms(2533),
        "the second cycle hops again"
    );
    assert_eq!(
        next_bounce_frame(o + ms(3100), o),
        o + ms(4800),
        "the second cycle rests until its end"
    );
    assert_eq!(
        next_bounce_frame(o - ms(5), o),
        o - ms(5) + BOUNCE_FRAME,
        "before the origin counts as the start of the hop"
    );
}

#[test]
fn a_waiting_terminal_in_the_background_arms_bounce_frames() {
    let mut app = waiting_app();
    assert_eq!(armed(&app), (false, false), "nothing rendered yet");
    // The frame must lie inside the hop, however long the setup took.
    app.test_set_motion_origin(Instant::now());
    let window = frame(&mut app);
    assert!(
        within(app.test_bounce_deadline(), window, 33),
        "{:?}",
        app.test_bounce_deadline()
    );
    assert_eq!(armed(&app), (true, false), "off the ambient grid");
}

#[test]
fn a_running_agent_arms_spin_every_66ms_and_no_bounce() {
    let mut app = running_app();
    let window = frame(&mut app);
    assert_eq!(
        app.test_bounce_deadline(),
        None,
        "a working agent never hops"
    );
    assert_eq!(app.test_motion_deadline(), None, "off the ambient grid");
    assert!(
        within(spin_deadline(&app), window, SPIN_FRAME.as_millis() as u64),
        "{:?}",
        spin_deadline(&app)
    );
}

#[test]
fn a_wait_and_a_working_agent_arm_both_bounce_and_spin() {
    let mut app = waiting_app();
    let mut tree = tree_with(&mut app, false, true, false);
    for n in &mut tree.nodes {
        if let WidgetNode::Sidebar { current, .. } = n {
            current.iter_mut().for_each(|r| {
                r.is_running = true;
                r.is_agent_idle = false;
                r.is_process = false;
                r.is_waiting = false;
                r.attention = None;
            });
        }
    }
    assert!(tree_has_bounce(&tree) && tree_has_spin(&tree));
    app.sync_status_motion_deadline(&tree, Instant::now());
    assert!(app.test_bounce_deadline().is_some());
    assert!(spin_deadline(&app).is_some());
    assert_eq!(app.test_motion_deadline(), None);
}

#[test]
fn a_working_header_alone_arms_spin() {
    let mut app = running_app();
    let mut tree = app.test_build_widget_tree();
    tree.nodes.retain(|n| {
        !matches!(
            n,
            WidgetNode::Sidebar { .. } | WidgetNode::PreviewCarousel { .. }
        )
    });
    assert!(
        tree.nodes.iter().any(|n| matches!(
            n,
            WidgetNode::MainTerminalContainer {
                status_label: Some(_),
                ..
            }
        )),
        "the header shows the working label"
    );
    assert!(tree_has_spin(&tree), "the header dot spins");
    assert!(!tree_has_bounce(&tree), "the header dot never bounces");
    app.sync_status_motion_deadline(&tree, Instant::now());
    assert!(spin_deadline(&app).is_some());
    assert_eq!(app.test_bounce_deadline(), None);
}

#[test]
fn tree_has_bounce_ignores_a_working_row() {
    let mut app = running_app();
    let tree = tree_with(&mut app, true, false, false);
    assert!(
        !tree_has_bounce(&tree),
        "an appealing working row does not hop"
    );
    assert!(tree_has_spin(&tree), "it spins");
}

#[test]
fn an_idle_agent_arms_no_motion_deadline() {
    let mut app = idle_agent_app();
    frame(&mut app);
    assert_eq!(armed(&app), (false, false), "idle standby dot stays still");
    let tree = app.test_build_widget_tree();
    assert!(!tree_has_bounce(&tree));
}

#[test]
fn bounce_is_disarmed_when_nothing_appeals() {
    let mut app = waiting_app();
    frame(&mut app);
    assert!(app.test_bounce_deadline().is_some());
    // Disarm by clearing all attention and ensuring nothing runs.
    app.test_state_mut().attention.clear();
    frame(&mut app);
    assert_eq!(armed(&app), (false, false));
    assert_eq!(spin_deadline(&app), None);
}

#[test]
fn no_bounce_frames_when_tree_has_no_appeal() {
    let mut app = waiting_app();
    let mut tree = tree_with(&mut app, false, false, false);
    for n in &mut tree.nodes {
        match n {
            WidgetNode::Sidebar { current, tiles, .. } => {
                current.iter_mut().for_each(|r| r.is_waiting = true);
                tiles.iter_mut().for_each(|t| t.waiting = 1);
            }
            WidgetNode::PreviewCarousel { cards, .. } => {
                cards.iter_mut().for_each(|c| c.is_waiting = true);
            }
            _ => {}
        }
    }
    app.sync_status_motion_deadline(&tree, Instant::now());
    assert_eq!(armed(&app), (false, false), "a wait that does not appeal");
}

#[test]
fn bounce_is_rearmed_by_the_first_frame_after_a_hidden_stretch() {
    let mut app = waiting_app();
    frame(&mut app);
    assert!(app.test_bounce_deadline().is_some());
    app.test_state_mut().window_state.minimized = true;
    frame(&mut app);
    // The wake-up fired while hidden and the frame was skipped: the deadline
    // is left in the past (a not-yet-due one would simply be kept).
    let past = Instant::now() - Duration::from_secs(1);
    app.frame_deadlines
        .arm(DeadlineKind::Bounce, past, Instant::now());
    assert_eq!(app.test_bounce_deadline(), Some(past));
    app.test_state_mut().window_state.minimized = false;
    // Pin the origin so the frame lies inside the hop.
    let origin = Instant::now();
    app.test_set_motion_origin(origin);
    let window = frame(&mut app);
    let at = app.test_bounce_deadline().expect("re-armed");
    assert!(
        at >= next_bounce_frame(window.0, origin) && at <= next_bounce_frame(window.1, origin),
        "{at:?}"
    );
}

#[test]
fn a_due_bounce_frame_is_full() {
    let mut app = waiting_app();
    frame(&mut app);
    let due = app
        .test_bounce_deadline()
        .expect("armed by the first frame");
    app.frame_policy.frame_presented(false, false);
    assert!(!app.test_frame_policy_must_be_full());
    let tree = app.last_tree.take().unwrap();
    app.sync_status_motion_deadline(&tree, due);
    assert!(
        app.test_frame_policy_must_be_full(),
        "the bounce is time-driven"
    );
    app.last_tree = Some(tree);
}

#[test]
fn spin_is_rearmed_by_the_first_frame_after_a_hidden_stretch() {
    let mut app = running_app();
    frame(&mut app);
    assert!(spin_deadline(&app).is_some());
    app.test_state_mut().window_state.minimized = true;
    frame(&mut app);
    let past = Instant::now() - Duration::from_secs(1);
    app.frame_deadlines
        .arm(DeadlineKind::Spin, past, Instant::now());
    assert_eq!(spin_deadline(&app), Some(past));
    app.test_state_mut().window_state.minimized = false;
    let window = frame(&mut app);
    assert!(
        within(spin_deadline(&app), window, SPIN_FRAME.as_millis() as u64),
        "{:?}",
        spin_deadline(&app)
    );
}

#[test]
fn a_due_spin_frame_is_full() {
    let mut app = running_app();
    frame(&mut app);
    let due = spin_deadline(&app).expect("armed by the first frame");
    app.frame_policy.frame_presented(false, false);
    assert!(!app.test_frame_policy_must_be_full());
    let tree = app.last_tree.take().unwrap();
    app.sync_status_motion_deadline(&tree, due);
    assert!(
        app.test_frame_policy_must_be_full(),
        "the spin is time-driven"
    );
    app.last_tree = Some(tree);
}

#[test]
fn a_due_deferred_motion_frame_is_full() {
    let mut app = waiting_app();
    app.test_state_mut().window_state.power_source = PowerSource::Battery;
    frame(&mut app);
    let due = app
        .test_motion_deadline()
        .expect("armed by the first frame");
    app.frame_policy.frame_presented(false, false);
    assert!(!app.test_frame_policy_must_be_full());
    let tree = app.last_tree.take().unwrap();
    app.sync_status_motion_deadline(&tree, due);
    assert!(app.test_frame_policy_must_be_full());
    app.last_tree = Some(tree);
}

#[test]
fn motion_off_arms_nothing() {
    let mut settings = SettingsState::default();
    settings.sidebar.motion = false;
    let mut app = waiting_app_with(settings);
    frame(&mut app);
    assert_eq!(armed(&app), (false, false));
    let mut settings = SettingsState::default();
    settings.sidebar.motion = false;
    let mut running = running_app_with(settings);
    frame(&mut running);
    assert_eq!(spin_deadline(&running), None, "motion off arms no spin");
}

#[test]
fn deferred_background_steps_the_spinner_on_the_250ms_ambient_grid() {
    let mut app = running_app();
    app.set_window_focus(false);
    app.test_state_mut().window_state.power_source = PowerSource::Battery;
    let window = frame(&mut app);
    assert!(
        within(app.test_motion_deadline(), window, 250),
        "{:?}",
        app.test_motion_deadline()
    );
    assert_eq!(spin_deadline(&app), None);
    assert_eq!(app.test_bounce_deadline(), None);
}

#[test]
fn deferred_background_uses_the_250ms_ambient_grid() {
    let mut app = waiting_app();
    app.test_state_mut().window_state.power_source = PowerSource::Battery;
    let window = frame(&mut app);
    assert!(
        within(app.test_motion_deadline(), window, 250),
        "{:?}",
        app.test_motion_deadline()
    );
    assert_eq!(app.test_bounce_deadline(), None, "no hop frames deferred");
}

#[test]
fn leaving_the_deferred_state_swaps_the_deadline_kind() {
    let mut app = waiting_app();
    app.test_state_mut().window_state.power_source = PowerSource::Battery;
    frame(&mut app);
    assert_eq!(armed(&app), (false, true));
    app.test_state_mut().window_state.power_source = PowerSource::Ac;
    frame(&mut app);
    assert_eq!(armed(&app), (true, false));
}

#[test]
fn an_appealing_card_arms_bounce_even_when_the_sidebar_is_collapsed() {
    let mut app = waiting_app();
    // #139: a carousel needs two rows.
    app.test_seed_fake_session_inactive();
    let mut tree = tree_with(&mut app, false, false, true);
    for n in &mut tree.nodes {
        if let WidgetNode::Sidebar { collapsed, .. } = n {
            *collapsed = true;
        }
    }
    assert!(
        tree.nodes
            .iter()
            .any(|n| matches!(n, WidgetNode::PreviewCarousel { cards, .. } if !cards.is_empty())),
        "the seeded project shows a card"
    );
    assert!(tree_has_bounce(&tree));
    app.sync_status_motion_deadline(&tree, Instant::now());
    assert_eq!(armed(&app), (true, false));
}

#[test]
fn a_hidden_carousels_appealing_card_arms_nothing() {
    let mut app = waiting_app();
    app.test_seed_fake_session_inactive();
    let mut tree = tree_with(&mut app, false, false, true);
    assert!(
        tree_has_bounce(&tree),
        "the carousel is shown and its card appeals"
    );
    // #139: a hidden carousel has no node at all.
    tree.nodes
        .retain(|n| !matches!(n, WidgetNode::PreviewCarousel { .. }));
    assert!(!tree_has_bounce(&tree));
    app.sync_status_motion_deadline(&tree, Instant::now());
    assert_eq!(armed(&app), (false, false));
}

#[test]
fn an_appealing_row_or_tile_arms_bounce() {
    let mut app = waiting_app();
    assert!(tree_has_bounce(&tree_with(&mut app, true, false, false)));
    assert!(tree_has_bounce(&tree_with(&mut app, false, true, false)));
    assert!(!tree_has_bounce(&tree_with(&mut app, false, false, false)));
}

/// A tree holding one tile and no rows, to isolate what the tile arms.
fn tile_only_tree(
    running: bool,
    agent_idle: bool,
    waiting: usize,
    appeal: bool,
) -> crate::widget_tree::WidgetTree {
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
                agent_idle,
                process: false,
                errors: 0,
                done: 0,
                appeal,
                needs_attention: false,
            }],
            rail_scroll_y: 0.0,
            current: Vec::new(),
            elsewhere: Vec::new(),
            panel_scroll_y: 0.0,
            current_heading: None,
            current_attention: None,
            elsewhere_heading: None,
            drag: None,
            list: None,
            open_pins: 0,
        }],
    }
}

#[test]
fn a_tile_only_bounces_when_an_animated_indicator_shows() {
    assert!(
        !tree_has_bounce(&tile_only_tree(true, false, 0, false)),
        "running without appeal"
    );
    assert!(
        !tree_has_bounce(&tile_only_tree(true, false, 0, true)),
        "a running tile spins instead of bouncing"
    );
    assert!(tree_has_spin(&tile_only_tree(true, false, 0, true)));
    assert!(
        !tree_has_bounce(&tile_only_tree(false, true, 0, true)),
        "agent_idle does not bounce even with appeal"
    );
    assert!(
        !tree_has_spin(&tile_only_tree(false, true, 0, true)),
        "agent_idle does not spin"
    );
    assert!(tree_has_bounce(&tile_only_tree(false, false, 1, true)));
}

#[test]
fn a_working_tile_alone_arms_spin_and_no_bounce() {
    let tree = tile_only_tree(true, false, 0, false);
    assert!(tree_has_spin(&tree), "a running tile spins");
    assert!(!tree_has_bounce(&tree), "a running tile never hops");
    let mut app = running_app();
    app.sync_status_motion_deadline(&tree, Instant::now());
    assert!(spin_deadline(&app).is_some());
    assert_eq!(app.test_bounce_deadline(), None);
    assert_eq!(app.test_motion_deadline(), None);
}

/// A tree with only the carousel (and an empty collapsed sidebar), whose cards all show a
/// working agent, to isolate what a present card arms.
fn working_cards_only_tree(app: &mut App, collapsed: bool) -> WidgetTree {
    let mut tree = tree_with(app, false, false, false);
    for n in &mut tree.nodes {
        match n {
            WidgetNode::Sidebar {
                collapsed: c,
                tiles,
                current,
                elsewhere,
                ..
            } => {
                *c = collapsed;
                tiles.clear();
                current.clear();
                elsewhere.clear();
            }
            WidgetNode::PreviewCarousel { cards, .. } => cards.iter_mut().for_each(|card| {
                card.is_running = true;
                card.is_agent_idle = false;
                card.is_process = false;
                card.is_waiting = false;
                card.attention = None;
            }),
            _ => {}
        }
    }
    tree.nodes
        .retain(|n| !matches!(n, WidgetNode::MainTerminalContainer { .. }));
    tree
}

#[test]
fn a_working_card_alone_arms_spin_even_when_the_sidebar_is_collapsed() {
    let mut app = running_app();
    // #139: a carousel needs two rows.
    app.test_seed_fake_session_inactive();
    let tree = working_cards_only_tree(&mut app, true);
    assert!(
        tree.nodes
            .iter()
            .any(|n| matches!(n, WidgetNode::PreviewCarousel { cards, .. } if !cards.is_empty())),
        "the seeded project shows a card"
    );
    assert!(tree_has_spin(&tree), "the working card spins");
    assert!(!tree_has_bounce(&tree), "the working card never hops");
    app.sync_status_motion_deadline(&tree, Instant::now());
    assert!(spin_deadline(&app).is_some());
    assert_eq!(armed(&app), (false, false));
}

#[test]
fn a_hidden_carousels_working_card_arms_nothing() {
    let mut app = running_app();
    app.test_seed_fake_session_inactive();
    let mut tree = working_cards_only_tree(&mut app, true);
    assert!(
        tree_has_spin(&tree),
        "the carousel is shown and its card works"
    );
    // #139: a hidden carousel has no node at all.
    tree.nodes
        .retain(|n| !matches!(n, WidgetNode::PreviewCarousel { .. }));
    assert!(!tree_has_spin(&tree));
    app.sync_status_motion_deadline(&tree, Instant::now());
    assert_eq!(spin_deadline(&app), None);
    assert_eq!(armed(&app), (false, false));
}
#[test]
fn a_plain_process_shows_a_grey_dot_and_does_not_arm_motion() {
    use crate::widget_tree::WidgetNode;
    let mut app = App::new_test_app().unwrap();
    let (tid, fake) = app.test_seed_fake_session();
    fake.lock().unwrap().push_incoming(COMMAND);
    app.test_pump_all_sessions();
    app.sync_shell_integration_events();
    frame(&mut app);
    assert_eq!(armed(&app), (false, false), "a process never moves");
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
fn an_agent_working_arms_spin_while_standby_arms_nothing() {
    use crate::widget_tree::WidgetNode;
    let mut run_app = running_app();
    frame(&mut run_app);
    assert_eq!(
        armed(&run_app),
        (false, false),
        "working agent never bounces"
    );
    assert!(spin_deadline(&run_app).is_some(), "working agent spins");

    let mut idle_app = idle_agent_app();
    frame(&mut idle_app);
    assert_eq!(armed(&idle_app), (false, false), "idle agent stays still");
    assert_eq!(spin_deadline(&idle_app), None);

    let tree = idle_app.test_build_widget_tree();
    let any = tree.nodes.iter().any(|n| match n {
        WidgetNode::Sidebar { current, tiles, .. } => {
            current
                .iter()
                .any(|r| r.is_agent_idle && !r.is_running && !r.is_process)
                && tiles
                    .iter()
                    .any(|t| t.agent_idle && !t.running && !t.process)
        }
        _ => false,
    });
    assert!(
        any,
        "agent row and tile are agent_idle, neither is running or process"
    );
}
