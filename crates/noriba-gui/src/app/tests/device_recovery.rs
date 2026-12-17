//! #397: a lost GPU device is retried on a `DeviceRecovery` deadline with a
//! doubling delay, and the App forgets its layer bookkeeping once the
//! backend has rebuilt the device. Direct2D only: Metal has no device loss.
#![cfg(target_os = "windows")]

use std::time::{Duration, Instant};

use noriba_render::RenderError;

use crate::app::{App, AppError, DeadlineKind};
use crate::state::modal::Modal;
use crate::status_item::StatusItemInput;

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

/// A native modal window recovers in its own `begin_frame`: a loss on its
/// own device does not need the main window.
#[test]
fn modal_recovers_on_its_own_paint() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(Modal::new_project());
    assert_eq!(app.window().modal_surface_count(), 1, "a native modal");
    app.render_modal_surface(0);
    let before = app
        .window()
        .test_modal_present_count(0)
        .expect("the modal has a render target");
    app.window().test_simulate_modal_device_loss(0);
    app.render_modal_surface(0);
    let after = app.window().test_modal_present_count(0).unwrap();
    assert!(
        after > before,
        "the modal presents after its own rebuild ({before} -> {after})"
    );
}

/// Open the status popup on a real (hidden) popup window.
fn open_real_status_popup(app: &mut App) {
    app.window()
        .test_create_status_popup_hidden()
        .expect("the popup window is created");
    app.on_status_item_input(StatusItemInput::IconClicked);
    assert!(app.status_popup.is_some(), "the popup is open");
}

/// Review Focus 5: the popup is outside `App::invalidate`, so the main
/// window's recovery has to redraw it itself.
#[test]
fn status_popup_is_redrawn_after_main_window_recovery() {
    let mut app = App::new_test_app().unwrap();
    // The first frame pushes the tray view (and would redraw an open popup
    // by itself); settle it before the popup opens.
    app.render().unwrap();
    open_real_status_popup(&mut app);
    let before = app
        .window()
        .test_status_popup_present_count()
        .expect("the popup has a render target");
    app.render().unwrap();
    assert_eq!(
        app.window().test_status_popup_present_count(),
        Some(before),
        "an ordinary frame does not redraw the popup"
    );
    app.backend.test_simulate_device_loss();
    // The first frame rebuilds the main device; the next one sees the new
    // generation and redraws what the main frame does not draw.
    app.render().unwrap();
    app.render().unwrap();
    let after = app.window().test_status_popup_present_count().unwrap();
    assert!(
        after > before,
        "the popup is redrawn after the main recovery ({before} -> {after})"
    );
}

#[test]
fn status_popup_recovers_on_its_own_paint() {
    let mut app = App::new_test_app().unwrap();
    open_real_status_popup(&mut app);
    let before = app.window().test_status_popup_present_count().unwrap();
    app.window().test_simulate_status_popup_device_loss();
    app.render_status_popup();
    let after = app.window().test_status_popup_present_count().unwrap();
    assert!(
        after > before,
        "the popup presents after its own rebuild ({before} -> {after})"
    );
}

/// Task 6 review N3: a draw-only timed kind that every frame re-arms (the
/// working agent's spinner, 15 fps) must not make each lost frame a retry; only
/// `DeviceRecovery` paces the retries. A deadline an event armed once (the
/// tooltip's) stays armed: no frame would arm it again.
#[test]
fn a_lost_frame_leaves_the_recovery_deadline_as_the_only_draw_wake_up() {
    use super::sidebar_motion::running_app;

    let mut app = running_app();
    app.render().unwrap();
    assert!(
        app.frame_deadlines
            .deadline_of(DeadlineKind::Spin)
            .is_some(),
        "a working agent arms the spinner"
    );
    let far = Instant::now() + Duration::from_secs(60);
    app.arm_frame_deadline(DeadlineKind::Tooltip, far);
    app.backend.test_simulate_device_loss();
    app.backend.test_fail_next_device_creations(1);
    let t = Instant::now();
    assert_device_lost(app.render());
    for kind in [
        DeadlineKind::Spin,
        DeadlineKind::Bounce,
        DeadlineKind::SidebarMotion,
        DeadlineKind::PreviewRefresh,
        DeadlineKind::StatusLabel,
        DeadlineKind::SidebarAge,
    ] {
        assert_eq!(
            app.frame_deadlines.deadline_of(kind),
            None,
            "{kind:?} would spend the retries"
        );
    }
    assert_eq!(
        app.frame_deadlines.deadline_of(DeadlineKind::Tooltip),
        Some(far),
        "an event-armed deadline no frame re-arms is kept"
    );
    let earliest = app.frame_deadlines.earliest().expect("the retry is armed");
    assert!(
        earliest >= t + Duration::from_millis(250),
        "{earliest:?} is earlier than the retry delay"
    );
    // The retry frame re-arms the spinner.
    app.render().unwrap();
    assert!(
        app.frame_deadlines
            .deadline_of(DeadlineKind::Spin)
            .is_some()
    );
}

/// Task 6 review N4: the recovering frame can be a partial `WM_PAINT` on a
/// fresh buffer, so a presented frame that rebuilt the device asks for one
/// more, full, frame.
#[test]
fn a_frame_that_rebuilt_the_device_requests_a_follow_up_frame() {
    let mut app = App::new_test_app().unwrap();
    app.render().unwrap();
    let plain = app.window().test_invalidation_counts().0;
    app.render().unwrap();
    let plain = app.window().test_invalidation_counts().0 - plain;
    app.backend.test_simulate_device_loss();
    let before = app.window().test_invalidation_counts().0;
    app.render().unwrap();
    let recovering = app.window().test_invalidation_counts().0 - before;
    assert!(
        recovering > plain,
        "the recovering frame asks for one more ({recovering} vs {plain})"
    );
}
