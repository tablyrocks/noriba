//! #158 (Ruling R9): the "Running — Ns" header label is kept live by the
//! `StatusLabel` deadline at the next whole second of the label shown, on
//! the ambient grid; `render` never invalidates for it.
//!
//! The "no invalidate" half is observable only on Windows test windows
//! (`test_invalidation_counts`); the armed deadline is checked on every OS.

use std::time::{Duration, Instant};

use noriba_gallery::widgets::{StatusLabel, WaitKind};

use super::sidebar_motion::running_app;
use crate::app::App;
use crate::app::DeadlineKind;
use crate::app::frame_deadlines::AMBIENT_SNAP_SLACK;
use crate::attention::{Attention, AttentionSource};
use crate::state::window_state::MOTION_FRAME_MS;
use crate::widget_tree::WidgetNode;

/// Full-window invalidations so far (Windows test windows count them).
fn invalidations(app: &App) -> Option<u32> {
    #[cfg(target_os = "windows")]
    {
        Some(app.window().test_invalidation_counts().0)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        None
    }
}

fn header_label(app: &App) -> Option<StatusLabel> {
    app.last_tree.as_ref()?.nodes.iter().find_map(|n| match n {
        WidgetNode::MainTerminalContainer { status_label, .. } => status_label.clone(),
        _ => None,
    })
}

fn label_deadline(app: &App) -> Option<Instant> {
    app.frame_deadlines.deadline_of(DeadlineKind::StatusLabel)
}

/// The deadline lies on or after the second boundary and at most one grid
/// interval (plus the snap slack) after it.
fn assert_at_boundary(at: Instant, boundary: Instant, interval: Duration) {
    assert!(at >= boundary, "never before the label's second changes");
    assert!(
        at <= boundary + interval + AMBIENT_SNAP_SLACK,
        "at most one ambient interval late: {:?}",
        at.duration_since(boundary)
    );
}

#[test]
fn a_running_agent_asks_for_frames_only_at_second_boundaries() {
    let mut app = running_app();
    let (start, _) = app.shown_label_clock().expect("the active agent runs");
    app.render().unwrap();
    // Well past the old 66 ms spinner interval, nothing else changes.
    std::thread::sleep(Duration::from_millis(80));
    let before = invalidations(&app);
    for _ in 0..3 {
        app.render().unwrap();
    }
    if let (Some(b), Some(a)) = (before, invalidations(&app)) {
        assert_eq!(a, b, "render never invalidates for the label");
    }
    let now = Instant::now();
    let at = label_deadline(&app).expect("a Running label arms its second");
    let secs = now.saturating_duration_since(start).as_secs();
    let boundary = start + Duration::from_secs(secs + 1);
    assert_at_boundary(at, boundary, Duration::from_millis(MOTION_FRAME_MS));
    // #272: a Running dot spins, so Spin is armed alongside the label's second
    // (and the dot no longer bounces).
    assert!(
        app.frame_deadlines
            .deadline_of(DeadlineKind::Spin)
            .is_some()
    );
    assert!(
        app.frame_deadlines
            .deadline_of(DeadlineKind::Bounce)
            .is_none()
    );
    // When sidebar motion is disabled, only the second boundary deadline is armed.
    app.test_set_sidebar_motion(false);
    app.render().unwrap();
    assert_eq!(
        app.frame_deadlines.earliest(),
        Some(at),
        "no other frame is wanted while motion is off"
    );
}

#[test]
fn the_label_second_advances_in_an_unfocused_window_with_no_output() {
    let mut app = running_app();
    app.set_window_focus(false);
    app.render().unwrap();
    let shown = header_label(&app)
        .expect("the header shows the label")
        .text();
    assert!(shown.starts_with("Running — "), "{shown}");
    let at = label_deadline(&app).expect("armed while unfocused");
    // The deadline wakes the window: once it is due a frame is drawn.
    while Instant::now() < at {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.frame_deadlines.due(Instant::now()));
    app.render().unwrap();
    let next = header_label(&app).unwrap().text();
    assert_ne!(next, shown, "the shown second advanced");
    let rearmed = label_deadline(&app).expect("the next second is armed");
    assert!(rearmed > at, "the following second, not the past one");
}

#[test]
fn a_wait_wins_the_label_and_its_deadline_counts_from_the_wait() {
    let mut app = running_app();
    app.render().unwrap();
    assert!(label_deadline(&app).is_some());
    // A wait wins the label (spec §3.1 priority): the deadline now counts
    // from the wait's start, not the command's.
    let since = Instant::now() - Duration::from_millis(1_500);
    let tid = app.test_state_mut().active_terminal.unwrap();
    app.test_state_mut().attention.insert(
        tid,
        Attention::Waiting {
            since,
            source: AttentionSource::Osc7501,
            kind: WaitKind::Question,
        },
    );
    app.render().unwrap();
    let at = label_deadline(&app).expect("the wait label counts too");
    assert_at_boundary(
        at,
        since + Duration::from_secs(2),
        Duration::from_millis(MOTION_FRAME_MS),
    );
}

#[test]
fn a_bounce_burst_leaves_the_label_tick_alone() {
    let mut app = running_app();
    app.render().unwrap();
    let at = label_deadline(&app).unwrap();
    // During a burst the next hop frame is due within one BOUNCE_FRAME;
    // the label keeps its own second and nothing invalidates.
    app.frame_deadlines.arm(
        DeadlineKind::Bounce,
        Instant::now() + Duration::from_millis(10),
        Instant::now(),
    );
    let before = invalidations(&app);
    app.render().unwrap();
    if let (Some(b), Some(a)) = (before, invalidations(&app)) {
        assert_eq!(a, b);
    }
    assert_eq!(label_deadline(&app), Some(at));
}
