//! #148: frames whose only cause is background output are deferred to the
//! ambient tick; this file holds the window-side cause bookkeeping tests
//! and the `render` tests of which frames are deferred.

use std::time::{Duration, Instant};

use crate::app::ambient::{FedSummary, may_defer_frame};
use crate::app::{App, DeadlineKind, InputRouter};
use crate::platform::FrameCause;
use crate::shortcut::ShortcutScheme;
use crate::state::ids::TerminalId;

#[test]
fn test_window_records_wake_and_explicit() {
    let app = App::new_test_app().unwrap();
    let window = app.window();
    // Drop anything the construction itself asked for.
    let _ = window.take_frame_cause();

    window.test_note_wake();
    assert_eq!(
        window.take_frame_cause(),
        FrameCause {
            wake: true,
            explicit: false
        }
    );
    assert_eq!(window.take_frame_cause(), FrameCause::default());

    window.invalidate();
    assert_eq!(
        window.take_frame_cause(),
        FrameCause {
            wake: false,
            explicit: true
        }
    );
}

#[test]
fn may_defer_only_a_wake_with_nothing_active_and_nothing_due() {
    for wake in [false, true] {
        for explicit in [false, true] {
            for active in [false, true] {
                for due in [false, true] {
                    let cause = FrameCause { wake, explicit };
                    let fed = FedSummary {
                        active,
                        background: true,
                    };
                    let expected = wake && !explicit && !active && !due;
                    assert_eq!(
                        may_defer_frame(cause, fed, due),
                        expected,
                        "wake={wake} explicit={explicit} active={active} due={due}"
                    );
                }
            }
        }
    }
    // The background flag alone never decides: a bare wake defers too.
    let wake_only = FrameCause {
        wake: true,
        explicit: false,
    };
    assert!(may_defer_frame(wake_only, FedSummary::default(), false));
}

#[test]
fn fed_summary_splits_the_active_terminal_from_background_ones() {
    use noriba_terminal::FedChange;
    let mut fed = FedSummary::default();
    fed.note_local(true, FedChange::Nothing);
    fed.note_local(false, FedChange::Nothing);
    assert_eq!(fed, FedSummary::default(), "nothing visible changed");
    fed.note_local(false, FedChange::Content);
    assert_eq!(
        fed,
        FedSummary {
            active: false,
            background: true
        }
    );
    fed.note_local(true, FedChange::CursorVisibility);
    assert!(
        fed.active,
        "a cursor show / hide of the active terminal shows"
    );
    assert_eq!(
        FedSummary {
            active: true,
            background: false
        }
        .merge(FedSummary {
            active: false,
            background: true
        }),
        FedSummary {
            active: true,
            background: true
        }
    );
}

type FakeHandle = std::sync::Arc<std::sync::Mutex<noriba_pty::FakePty>>;

struct Shown {
    app: App,
    active: TerminalId,
    active_pty: FakeHandle,
    background: TerminalId,
    background_pty: FakeHandle,
}

/// An app with an active and a background session whose first frame is
/// presented and whose frame cause that frame left behind is consumed.
fn shown_app() -> Shown {
    let mut app = App::new_test_app().unwrap();
    let (active, active_pty) = app.test_seed_fake_session();
    let (background, background_pty) = app.test_seed_fake_session_inactive();
    app.render().unwrap();
    // A request made while drawing the first frame asks for a frame of its own (macOS); treat it as served.
    let _ = app.window().take_frame_cause();
    Shown {
        app,
        active,
        active_pty,
        background,
        background_pty,
    }
}

fn push(fake: &FakeHandle, bytes: &[u8]) {
    fake.lock().unwrap().push_incoming(bytes);
}

/// Render the frame a PTY wake asks for.
fn render_on_wake(app: &mut App) {
    app.window().test_note_wake();
    app.render().unwrap();
}

/// A frame that draws "at once" must not be explained by a due deadline.
fn assert_nothing_due(app: &App) {
    assert!(
        !app.frame_deadlines.due(Instant::now()),
        "no deadline is due before the frame"
    );
}

#[test]
fn background_output_on_a_wake_is_deferred_and_drawn_on_the_tick() {
    let Shown {
        mut app,
        background,
        background_pty,
        ..
    } = shown_app();
    let before = app.test_presented_frames();

    push(&background_pty, b"hello");
    let now = Instant::now();
    render_on_wake(&mut app);
    assert!(
        app.test_session_visible_text(background).contains("hello"),
        "Phase A took the output in"
    );
    assert_eq!(app.test_presented_frames(), before, "the frame is deferred");
    let at = app
        .frame_deadlines
        .deadline_of(DeadlineKind::AmbientOutput)
        .expect("the ambient deadline is armed");
    assert!(at <= Instant::now() + Duration::from_millis(100), "{at:?}");
    assert!(at > now, "the tick is ahead of the wake, never behind it");

    // The tick comes: the frame is drawn and the deadline is satisfied.
    app.test_force_deadline_due(DeadlineKind::AmbientOutput);
    push(&background_pty, b" again");
    render_on_wake(&mut app);
    assert_eq!(app.test_presented_frames(), before + 1, "drawn on the tick");
    assert_eq!(
        app.frame_deadlines.deadline_of(DeadlineKind::AmbientOutput),
        None
    );
}

#[test]
fn deferred_frame_always_arms_the_ambient_deadline() {
    let Shown { mut app, .. } = shown_app();
    let before = app.test_presented_frames();
    render_on_wake(&mut app);
    assert_eq!(app.test_presented_frames(), before, "nothing to show yet");
    assert!(
        app.frame_deadlines
            .deadline_of(DeadlineKind::AmbientOutput)
            .is_some(),
        "a deferred frame never leaves the screen without a tick"
    );
}

#[test]
fn render_without_a_wake_draws_at_once() {
    let Shown {
        mut app,
        background_pty,
        ..
    } = shown_app();
    let before = app.test_presented_frames();
    push(&background_pty, b"hello");
    assert_nothing_due(&app);
    app.render().unwrap();
    assert_eq!(app.test_presented_frames(), before + 1);
}

#[test]
fn explicit_request_draws_at_once() {
    let Shown {
        mut app,
        background_pty,
        ..
    } = shown_app();
    let before = app.test_presented_frames();
    push(&background_pty, b"hello");
    app.window().test_note_wake();
    app.invalidate();
    assert_nothing_due(&app);
    app.render().unwrap();
    assert_eq!(app.test_presented_frames(), before + 1);
}

#[test]
fn active_output_draws_at_once() {
    let Shown {
        mut app,
        active,
        active_pty,
        ..
    } = shown_app();
    let before = app.test_presented_frames();
    push(&active_pty, b"hello");
    assert_nothing_due(&app);
    render_on_wake(&mut app);
    assert_eq!(app.test_presented_frames(), before + 1);
    assert!(app.test_session_visible_text(active).contains("hello"));
}

#[test]
fn echo_draws_at_once_during_background_output() {
    let Shown {
        mut app,
        active,
        active_pty,
        background_pty,
        ..
    } = shown_app();
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    push(&background_pty, b"busy");
    render_on_wake(&mut app);
    let before = app.test_presented_frames();
    assert!(
        app.frame_deadlines
            .deadline_of(DeadlineKind::AmbientOutput)
            .is_some(),
        "the background output was deferred"
    );

    r.on_scalar(&mut app, 'a');
    assert!(app.frame_deadlines.awaits_echo(), "the echo is awaited");
    push(&active_pty, b"a");
    push(&background_pty, b" more");
    render_on_wake(&mut app);
    assert_eq!(app.test_presented_frames(), before + 1, "the echo draws");
    assert!(app.test_session_visible_text(active).contains('a'));
    assert!(!app.frame_deadlines.awaits_echo());
}

#[test]
fn output_of_a_newly_active_terminal_is_not_deferred() {
    let Shown {
        mut app,
        background,
        background_pty,
        ..
    } = shown_app();
    let before = app.test_presented_frames();
    app.activate_from_outside(background);
    assert_eq!(app.state.active_terminal, Some(background));
    app.render().unwrap();
    assert_eq!(app.test_presented_frames(), before + 1, "the switch draws");
    let _ = app.window().take_frame_cause();

    push(&background_pty, b"hello");
    assert_nothing_due(&app);
    render_on_wake(&mut app);
    assert_eq!(
        app.test_presented_frames(),
        before + 2,
        "the newly active terminal's output draws at once"
    );
}

#[test]
fn due_deadline_draws_at_once() {
    let Shown {
        mut app,
        background_pty,
        ..
    } = shown_app();
    let before = app.test_presented_frames();
    app.test_force_deadline_due(DeadlineKind::EchoFallback);
    push(&background_pty, b"hello");
    render_on_wake(&mut app);
    assert_eq!(app.test_presented_frames(), before + 1);
}

/// Full-window invalidations recorded so far (Windows test windows count
/// them, `request_frame_after_render` included); `None` elsewhere.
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

/// Windows only: Phase A asked for a frame of its own while `act` ran.
fn assert_request_during(app: &mut App, act: impl FnOnce(&mut App)) {
    let before = invalidations(app);
    act(app);
    if let (Some(b), Some(a)) = (before, invalidations(app)) {
        assert!(a > b, "an active change must request a frame at once");
    }
}

const BLOCKED: &[u8] = b"]7501;state=blocked:kind=question";

fn assert_tick_armed(app: &App) {
    assert!(
        app.frame_deadlines
            .deadline_of(DeadlineKind::AmbientOutput)
            .is_some(),
        "the ambient tick is armed"
    );
}

#[test]
fn background_attention_change_waits_for_the_tick() {
    let Shown {
        mut app,
        background,
        background_pty,
        ..
    } = shown_app();
    let before = app.test_presented_frames();
    push(&background_pty, BLOCKED);
    assert_nothing_due(&app);
    render_on_wake(&mut app);
    assert!(
        app.state.attention.contains_key(&background),
        "Phase A took the attention change in"
    );
    assert_eq!(app.test_presented_frames(), before, "the frame is deferred");
    assert_tick_armed(&app);
}

#[test]
fn background_attention_sync_asks_for_no_explicit_frame() {
    let Shown {
        mut app,
        background,
        background_pty,
        ..
    } = shown_app();
    push(&background_pty, BLOCKED);
    app.test_pump_all_sessions();
    let _ = app.window().take_frame_cause();
    app.test_run_notification_syncs();
    assert!(app.state.attention.contains_key(&background));
    assert!(
        !app.window().take_frame_cause().explicit,
        "a background attention change waits for the tick"
    );
    assert_tick_armed(&app);
}

#[test]
fn active_attention_change_draws_at_once() {
    let Shown {
        mut app,
        active,
        active_pty,
        ..
    } = shown_app();
    push(&active_pty, BLOCKED);
    app.test_pump_all_sessions();
    let _ = app.window().take_frame_cause();
    app.test_run_notification_syncs();
    assert!(app.state.attention.contains_key(&active));
    assert!(
        app.window().take_frame_cause().explicit,
        "the sync itself asks for a frame at once"
    );
}

/// More than one pump's budget (8 reads of 8 KiB) ending in `TAIL`.
fn flood() -> Vec<u8> {
    let mut bytes = vec![b'x'; 8 * 8192 * 2];
    bytes.extend_from_slice(b"TAIL");
    bytes
}

/// The cause the frame requests left pending after `render` returned, once
/// the platform delivered them (Windows: `wnd_proc`, macOS: the main queue).
fn requested_cause(app: &App) -> FrameCause {
    app.window().test_deliver_wake_requests();
    app.window().take_frame_cause()
}

/// Render the wake-only frames a background backlog asks for until `TAIL`
/// is taken in; each of them is deferred.
fn drain_background_backlog(app: &mut App, background: TerminalId) {
    let presented = app.test_presented_frames();
    for _ in 0..8 {
        if app.test_session_visible_text(background).contains("TAIL") {
            return;
        }
        render_on_wake(app);
        assert_eq!(app.test_presented_frames(), presented, "deferred");
        let _ = requested_cause(app);
    }
    panic!("the backlog never drained");
}

#[test]
fn background_backlog_is_deferred_and_asks_for_a_wake() {
    let Shown {
        mut app,
        background,
        background_pty,
        ..
    } = shown_app();
    let before = app.test_presented_frames();
    push(&background_pty, &flood());
    assert_nothing_due(&app);
    render_on_wake(&mut app);
    assert_eq!(app.test_presented_frames(), before, "the frame is deferred");
    assert_tick_armed(&app);
    assert!(
        !app.test_session_visible_text(background).contains("TAIL"),
        "the budget leaves a backlog"
    );
    let cause = requested_cause(&app);
    assert!(cause.wake, "the backlog asks for one more Phase A");
    assert!(!cause.explicit, "and that frame may wait for the tick");
    drain_background_backlog(&mut app, background);
}

#[test]
fn background_backlog_in_a_presented_frame_still_asks_for_a_wake() {
    let Shown {
        mut app,
        background,
        background_pty,
        active_pty,
        ..
    } = shown_app();
    let before = app.test_presented_frames();
    push(&background_pty, &flood());
    push(&active_pty, b"hello");
    render_on_wake(&mut app);
    assert_eq!(
        app.test_presented_frames(),
        before + 1,
        "active output draws"
    );
    assert_eq!(
        app.frame_deadlines.deadline_of(DeadlineKind::AmbientOutput),
        None,
        "the presented frame satisfied the tick"
    );
    let cause = requested_cause(&app);
    assert!(cause.wake, "the rest of the backlog still has a wake");
    assert!(!cause.explicit);
    drain_background_backlog(&mut app, background);
}

#[test]
fn ambient_output_armed_just_after_a_grid_point_waits_for_the_next_one() {
    let Shown { mut app, .. } = shown_app();
    let interval = Duration::from_millis(100);
    let g = Instant::now() - Duration::from_millis(5);
    app.frame_deadlines = Default::default();
    assert_eq!(app.frame_deadlines.snap_ambient(g, interval), g);
    app.request_ambient_frame();
    assert_eq!(
        app.frame_deadlines.deadline_of(DeadlineKind::AmbientOutput),
        Some(g + interval)
    );
}

#[test]
fn active_backlog_requests_a_frame_at_once() {
    let Shown {
        mut app,
        active_pty,
        ..
    } = shown_app();
    push(&active_pty, &vec![b'x'; 8 * 8192 * 2]);
    assert_request_during(&mut app, render_on_wake);
}

#[test]
fn active_bell_flashes_at_once() {
    let Shown {
        mut app,
        active_pty,
        ..
    } = shown_app();
    push(&active_pty, b"");
    app.test_pump_all_sessions();
    let _ = app.window().take_frame_cause();
    app.sync_bell_events();
    assert!(app.bell_flash.is_some(), "the flash starts");
    assert!(
        app.window().take_frame_cause().explicit,
        "the flash asks for a frame at once"
    );
}

#[test]
fn background_bell_badge_waits_for_the_tick() {
    let Shown {
        mut app,
        background,
        background_pty,
        ..
    } = shown_app();
    let before = app.test_presented_frames();
    push(&background_pty, b"");
    assert_nothing_due(&app);
    render_on_wake(&mut app);
    assert!(
        app.state.unread_bells.contains(&background),
        "the badge is set"
    );
    assert!(app.bell_flash.is_none(), "only the active terminal flashes");
    assert_eq!(app.test_presented_frames(), before, "the frame is deferred");
    assert_tick_armed(&app);
}

#[test]
fn background_bell_sync_asks_for_no_explicit_frame() {
    let Shown {
        mut app,
        background,
        background_pty,
        ..
    } = shown_app();
    push(&background_pty, b"\x07");
    app.test_pump_all_sessions();
    let _ = app.window().take_frame_cause();
    app.sync_bell_events();
    assert!(app.state.unread_bells.contains(&background));
    assert!(
        !app.window().take_frame_cause().explicit,
        "a background bell badge waits for the tick"
    );
    assert_tick_armed(&app);
}
