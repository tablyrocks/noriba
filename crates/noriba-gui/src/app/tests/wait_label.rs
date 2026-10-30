//! #158: the wait label of the active terminal's header ("Question — 3s",
//! "Waiting for input — 2m") is kept live by the same label deadline as the
//! Running label, at the label's next visible change counted from
//! `waiting_since`; a hidden window keeps no label deadline.

use std::time::{Duration, Instant};

use noriba_gallery::widgets::{StatusLabel, WaitKind};

use super::sidebar_motion::running_app;
use crate::app::App;
use crate::app::DeadlineKind;
use crate::app::frame_deadlines::AMBIENT_SNAP_SLACK;
use crate::attention::{Attention, AttentionSource};
use crate::state::window_state::MOTION_FRAME_MS;
use crate::widget_tree::WidgetNode;

fn header_label(app: &App) -> Option<StatusLabel> {
    app.last_tree.as_ref()?.nodes.iter().find_map(|n| match n {
        WidgetNode::MainTerminalContainer { status_label, .. } => status_label.clone(),
        _ => None,
    })
}

fn label_deadline(app: &App) -> Option<Instant> {
    app.frame_deadlines.deadline_of(DeadlineKind::StatusLabel)
}

/// An unfocused app whose only (idle) terminal waits since `since`.
fn waiting_app(since: Instant, source: AttentionSource, kind: WaitKind) -> App {
    let mut app = App::new_test_app().unwrap();
    let (tid, _) = app.test_seed_fake_session();
    app.test_state_mut().attention.insert(
        tid,
        Attention::Waiting {
            since,
            source,
            kind,
        },
    );
    app.set_window_focus(false);
    app
}

/// The deadline lies on or after `boundary` and at most one grid interval
/// (plus the snap slack) after it.
fn assert_at_boundary(at: Instant, boundary: Instant) {
    assert!(at >= boundary, "never before the label changes");
    assert!(
        at <= boundary + Duration::from_millis(MOTION_FRAME_MS) + AMBIENT_SNAP_SLACK,
        "at most one ambient interval late: {:?}",
        at.duration_since(boundary)
    );
}

#[test]
fn a_question_wait_advances_its_seconds_in_an_unfocused_window_with_no_output() {
    let since = Instant::now() - Duration::from_millis(3_200);
    let mut app = waiting_app(since, AttentionSource::Osc7501, WaitKind::Question);
    app.render().unwrap();
    assert_eq!(header_label(&app).unwrap().text(), "Question — 3s");
    let at = label_deadline(&app).expect("a counting wait label arms its next second");
    assert_at_boundary(at, since + Duration::from_secs(4));
    while Instant::now() < at {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        app.frame_deadlines.due(Instant::now()),
        "the deadline wakes the window"
    );
    app.render().unwrap();
    assert_eq!(header_label(&app).unwrap().text(), "Question — 4s");
    let next = label_deadline(&app).expect("the following second is armed");
    assert_at_boundary(next, since + Duration::from_secs(5));
}

#[test]
fn a_question_wait_past_a_minute_arms_the_next_minute_not_the_next_second() {
    let since = Instant::now() - Duration::from_secs(90);
    let mut app = waiting_app(since, AttentionSource::Osc7501, WaitKind::Question);
    app.render().unwrap();
    assert_eq!(header_label(&app).unwrap().text(), "Question — 1m");
    let at = label_deadline(&app).expect("armed");
    assert_at_boundary(at, since + Duration::from_secs(120));
}

#[test]
fn a_question_wait_past_an_hour_arms_the_next_hour() {
    let since = Instant::now() - Duration::from_secs(3_600 + 125);
    let mut app = waiting_app(since, AttentionSource::Osc7501, WaitKind::Question);
    app.render().unwrap();
    assert_eq!(header_label(&app).unwrap().text(), "Question — 1h");
    let at = label_deadline(&app).expect("armed");
    assert_at_boundary(at, since + Duration::from_secs(7_200));
}

#[test]
fn a_plain_wait_arms_the_next_minute() {
    let since = Instant::now() - Duration::from_secs(10);
    let mut app = waiting_app(since, AttentionSource::Bell, WaitKind::Question);
    app.render().unwrap();
    assert_eq!(
        header_label(&app).unwrap().text(),
        "Waiting for input — <1m"
    );
    let at = label_deadline(&app).expect("armed");
    assert_at_boundary(at, since + Duration::from_secs(60));
}

#[test]
fn an_idle_terminal_arms_no_label_deadline() {
    let mut app = App::new_test_app().unwrap();
    app.test_seed_fake_session();
    app.render().unwrap();
    assert!(header_label(&app).is_none());
    assert_eq!(label_deadline(&app), None);
}

#[test]
fn a_hidden_window_keeps_no_label_deadline_and_the_first_visible_frame_rearms_it() {
    let mut app = running_app();
    app.render().unwrap();
    assert!(label_deadline(&app).is_some());
    app.test_state_mut().window_state.minimized = true;
    app.render().unwrap();
    assert_eq!(label_deadline(&app), None, "disarmed while hidden");
    app.test_state_mut().window_state.minimized = false;
    app.render().unwrap();
    assert!(
        label_deadline(&app).is_some(),
        "re-armed on the first visible frame"
    );
}
