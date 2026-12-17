//! #397: a lost GPU device is retried on a `DeviceRecovery` deadline with a
//! doubling delay, and the App forgets its layer bookkeeping once the
//! backend has rebuilt the device. Direct2D only: Metal has no device loss.
#![cfg(target_os = "windows")]

use std::time::{Duration, Instant};

use noriba_render::RenderError;

use crate::app::{App, AppError, DeadlineKind};

fn assert_device_lost(result: Result<(), AppError>) {
    assert!(
        matches!(result, Err(AppError::Render(RenderError::DeviceLost(_)))),
        "expected DeviceLost, got {result:?}"
    );
}

/// Render once while the device cannot be rebuilt and check the armed retry
/// deadline lies in `[t + delay, now + delay]`.
fn render_lost_and_check(app: &mut App, delay: Duration) {
    let t = Instant::now();
    assert_device_lost(app.render());
    let at = app
        .frame_deadlines
        .deadline_of(DeadlineKind::DeviceRecovery)
        .expect("a retry is armed after DeviceLost");
    assert!(at >= t + delay, "deadline {at:?} earlier than {delay:?}");
    assert!(
        at <= Instant::now() + delay,
        "deadline {at:?} later than {delay:?}"
    );
}

#[test]
fn device_lost_arms_recovery_with_doubling_delay_capped_at_4s() {
    let mut app = App::new_test_app().unwrap();
    app.backend.test_simulate_device_loss();
    // Five hardware attempts and the first WARP attempt fail; the seventh
    // creation succeeds on WARP.
    app.backend.test_fail_next_device_creations(6);
    for ms in [250, 500, 1000, 2000, 4000, 4000] {
        render_lost_and_check(&mut app, Duration::from_millis(ms));
    }
    app.render().expect("the rebuild on WARP succeeds");
    assert_eq!(
        app.frame_deadlines
            .deadline_of(DeadlineKind::DeviceRecovery),
        None,
        "a presented frame drops the retry"
    );
}

#[test]
fn device_retry_resets_after_a_presented_frame() {
    let mut app = App::new_test_app().unwrap();
    app.backend.test_simulate_device_loss();
    app.backend.test_fail_next_device_creations(2);
    render_lost_and_check(&mut app, Duration::from_millis(250));
    render_lost_and_check(&mut app, Duration::from_millis(500));
    app.render().expect("recovers");
    // A new loss starts the delay over.
    app.backend.test_simulate_device_loss();
    app.backend.test_fail_next_device_creations(1);
    render_lost_and_check(&mut app, Duration::from_millis(250));
}

#[test]
fn recovery_resets_preview_bookkeeping() {
    let mut app = App::new_test_app().unwrap();
    let (tid, _fake) = app.test_seed_fake_session();
    app.test_seed_fake_session_inactive();
    app.render().unwrap();
    // An unchanged card keeps its image: the plan reuses it.
    app.render().unwrap();
    let kept = app
        .test_preview_layer_request(tid)
        .expect("the card is planned");
    assert!(kept.allow_stale, "an unchanged card reuses its image");
    let baked = app.test_layer_bake_count();
    app.backend.test_simulate_device_loss();
    // This frame rebuilds the device (generation 1) and draws it fresh.
    app.render().unwrap();
    assert_eq!(app.backend.device_generation(), 1);
    assert!(
        app.test_layer_bake_count() > baked,
        "the rebuilt device re-bakes the card"
    );
    // The next frame sees the new generation and forgets every card, so the
    // plan refreshes the card instead of reusing an image of the old device.
    app.render().unwrap();
    let req = app
        .test_preview_layer_request(tid)
        .expect("the card is planned");
    assert!(
        !req.allow_stale,
        "a refresh is planned for every card again"
    );
}

#[test]
fn device_recovery_is_dropped_while_hidden() {
    let mut app = App::new_test_app().unwrap();
    app.backend.test_simulate_device_loss();
    app.backend.test_fail_next_device_creations(2);
    render_lost_and_check(&mut app, Duration::from_millis(250));
    app.test_state_mut().window_state.minimized = true;
    app.render().unwrap();
    assert_eq!(
        app.frame_deadlines
            .deadline_of(DeadlineKind::DeviceRecovery),
        None,
        "a hidden window leaves the retry to the restore's WM_PAINT"
    );
}

#[test]
fn a_past_due_deadline_of_another_kind_does_not_loop_a_lost_device() {
    let mut app = App::new_test_app().unwrap();
    app.render().unwrap();
    let t = Instant::now();
    // The deadline that caused this frame stays armed in the past when the
    // frame is lost (only a presented frame clears it).
    app.arm_frame_deadline(DeadlineKind::EchoFallback, t);
    app.backend.test_simulate_device_loss();
    app.backend.test_fail_next_device_creations(3);
    assert_device_lost(app.render());
    assert!(
        !app.frame_deadlines.due(Instant::now()),
        "a stale deadline would repaint at once, in a loop"
    );
    let earliest = app.frame_deadlines.earliest().expect("the retry is armed");
    assert!(earliest >= t + Duration::from_millis(250), "{earliest:?}");
}
