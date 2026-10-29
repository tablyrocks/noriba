#![cfg(target_os = "windows")]
//! v0.5.10 (spec §5 D): a frame requested from inside `render` survives the
//! post-paint `ValidateRect`, nothing is posted without a request (no
//! `WM_PAINT` spin), and `Window::request_frame_at` wakes the window
//! through `WM_NORIBA_DEADLINE` at its deadline. v0.5.10 (spec §4 C): a key
//! that only went to the shell paints from the echo's wake, or at the
//! `ECHO_FALLBACK` deadline when no echo comes.

use std::time::{Duration, Instant};

use noriba_config::settings::SettingsState;
use noriba_gui::app::{App, ECHO_FALLBACK};
use noriba_gui::window::test_synth::{
    HandlerHarness, RecordedOp, RecordingHandler, install_handler_for_test,
};
use noriba_gui::window::{Runner, WM_NORIBA_WAKE, Window, WindowHandler};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage, WM_CHAR, WM_MOUSEFIRST,
    WM_MOUSELAST, WM_PAINT,
};

/// `WM_MOUSELEAVE` (winuser.h); windows-rs puts it in `UI::Controls`.
const WM_MOUSELEAVE: u32 = 0x02A3;

/// Counts paints; each paint may ask for one follow-up frame while
/// `requests_left` lasts, the way `App::render` does for a PTY backlog.
struct FrameHandler {
    window: Window,
    paints: u32,
    requests_left: u32,
}

impl WindowHandler for FrameHandler {
    fn on_paint(&mut self) {
        self.paints += 1;
        if self.requests_left > 0 {
            self.requests_left -= 1;
            self.window.request_frame_after_render();
        }
    }
    fn on_key_down(&mut self, _vk: u32, _mods: u32, _repeat: u16) {}
    fn on_char(&mut self, _ch: u16, _repeat: u16) {}
    fn on_resize(&mut self, _w: u32, _h: u32) {}
    fn on_close_request(&mut self) {}
}

/// A shown (no-activate) window, so an update region produces `WM_PAINT`,
/// with the paint `ShowWindow` scheduled already consumed.
fn frame_harness() -> HandlerHarness<FrameHandler> {
    let window = Window::create_test_with_real_proc_shown().expect("shown test window");
    let mut h = install_handler_for_test(
        window,
        FrameHandler {
            window,
            paints: 0,
            requests_left: 0,
        },
    );
    h.send(WM_PAINT, 0, 0);
    h.pump();
    h.handler_mut().paints = 0;
    h
}

#[test]
fn request_after_render_paints_once_after_validate() {
    let mut h = frame_harness();
    h.handler_mut().requests_left = 1;
    // The paint asks for one more frame; `wnd_proc` then validates the
    // update region, which used to wipe an `InvalidateRect` made here.
    h.send(WM_PAINT, 0, 0);
    assert_eq!(h.handler().paints, 1);
    h.pump();
    assert_eq!(
        h.handler().paints,
        2,
        "the requested frame arrives after ValidateRect, exactly once"
    );
}

#[test]
fn no_request_no_extra_paint() {
    let mut h = frame_harness();
    h.send(WM_PAINT, 0, 0);
    h.pump();
    assert_eq!(
        h.handler().paints,
        1,
        "a paint that asks for nothing posts nothing (no WM_PAINT spin)"
    );
}

#[test]
fn deadline_posts_wm_noriba_deadline() {
    let window = Window::create_test_with_real_proc().expect("real-proc test window");
    let mut h = install_handler_for_test(window, RecordingHandler::default());
    h.handler_mut().take();
    let start = Instant::now();
    h.window()
        .request_frame_at(start + Duration::from_millis(20));
    let mut fired_at = None;
    while start.elapsed() < Duration::from_secs(2) {
        h.pump();
        if fired_at.is_none() && h.handler().ops.contains(&RecordedOp::Deadline) {
            fired_at = Some(start.elapsed());
        }
        // Keep pumping a while after the deadline: it must fire only once.
        if fired_at.is_some_and(|t| start.elapsed() > t + Duration::from_millis(100)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let fired_at = fired_at.expect("on_deadline was called");
    assert!(
        fired_at >= Duration::from_millis(20) && fired_at <= Duration::from_millis(500),
        "fired after {fired_at:?}"
    );
    let deadlines = h
        .handler_mut()
        .take()
        .into_iter()
        .filter(|op| *op == RecordedOp::Deadline)
        .count();
    assert_eq!(deadlines, 1);
}

#[test]
fn backlog_keeps_draining_on_windows() {
    let window = Window::create_test_with_real_proc_shown().expect("shown test window");
    let mut app = App::new_test_app_on(window, SettingsState::default(), Vec::new()).expect("app");
    let (tid, fake) = app.test_seed_fake_session();
    let mut h = install_handler_for_test(window, Runner::new(app));
    // The first frame resizes the session to its layout (and clears it).
    h.send(WM_PAINT, 0, 0);
    h.pump();

    // More than one frame's pump budget (64 KiB).
    let mut burst = b"y\r\n".repeat(116 * 1024 / 3);
    burst.extend_from_slice(b"PROMPT$ ");
    fake.lock().unwrap().push_incoming(&burst);
    h.send(WM_PAINT, 0, 0);
    assert!(
        !h.handler()
            .app()
            .test_session_visible_text(tid)
            .contains("PROMPT$ "),
        "the budget leaves a backlog after one frame"
    );
    // No PTY wake is left to announce the rest: only the frame `render`
    // asked for after hitting the budget can take it in.
    h.pump();
    assert!(
        h.handler()
            .app()
            .test_session_visible_text(tid)
            .contains("PROMPT$ "),
        "the requested next frame drains the backlog"
    );
}

/// App + Runner on a shown window with an active FakePty session, the
/// first frame (which resizes the session) already presented.
fn typing_harness() -> (
    HandlerHarness<Runner>,
    std::sync::Arc<std::sync::Mutex<noriba_pty::FakePty>>,
    noriba_gui::state::ids::TerminalId,
) {
    let window = Window::create_test_with_real_proc_shown().expect("shown test window");
    let mut app = App::new_test_app_on(window, SettingsState::default(), Vec::new()).expect("app");
    let (tid, fake) = app.test_seed_fake_session();
    let mut h = install_handler_for_test(window, Runner::new(app));
    h.send(WM_PAINT, 0, 0);
    // Past the preview-card refresh throttle, so a later frame refreshes
    // the card itself instead of arming a PreviewRefresh deadline.
    pump_for(&mut h, Duration::from_millis(150));
    (h, fake, tid)
}

/// Dispatch the window's messages except mouse input. The shown test
/// window sits at (0, 0) wherever the real cursor is, and other test
/// windows appearing or closing over it make Windows synthesize mouse
/// moves; the hover change they cause paints a frame these tests did not
/// (seen in the parallel `qa run --record`). These tests drive no mouse.
fn pump_no_mouse(h: &mut HandlerHarness<Runner>) {
    let mut msg = MSG::default();
    // SAFETY: a plain message loop on this thread for its own window, as
    // `HandlerHarness::pump` does.
    unsafe {
        while PeekMessageW(&mut msg, Some(h.hwnd()), 0, 0, PM_REMOVE).as_bool() {
            if (WM_MOUSEFIRST..=WM_MOUSELAST).contains(&msg.message) || msg.message == WM_MOUSELEAVE
            {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn presented(h: &HandlerHarness<Runner>) -> u64 {
    h.handler().app().test_presented_frames()
}

/// Pump for `d`, so a pending deadline wake-up would be dispatched.
fn pump_for(h: &mut HandlerHarness<Runner>, d: Duration) {
    let start = Instant::now();
    while start.elapsed() < d {
        pump_no_mouse(h);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_key_does_not_paint_until_output_arrives() {
    let (mut h, fake, tid) = typing_harness();
    let before = presented(&h);
    let typed = Instant::now();
    h.send(WM_CHAR, 'a' as usize, 0);
    pump_no_mouse(&mut h);
    assert_eq!(fake.lock().unwrap().outgoing(), b"a");
    let elapsed = typed.elapsed();
    if elapsed < ECHO_FALLBACK {
        assert_eq!(
            presented(&h),
            before,
            "no frame right after the key ({elapsed:?} after it)"
        );
    } else {
        // The test thread stalled past the fallback deadline, which may
        // have painted already: "no frame yet" cannot be checked.
        eprintln!("skipped the no-frame check: {elapsed:?} after the key");
    }

    // The shell echoes; its reader thread posts WM_NORIBA_WAKE.
    fake.lock().unwrap().push_incoming(b"a");
    h.send(WM_NORIBA_WAKE, 0, 0);
    pump_no_mouse(&mut h);
    assert_eq!(presented(&h), before + 1, "the echo's wake paints");
    assert!(
        h.handler()
            .app()
            .test_session_visible_text(tid)
            .contains('a')
    );

    // The echo frame satisfied the fallback: its wake-up paints nothing.
    pump_for(&mut h, ECHO_FALLBACK + Duration::from_millis(100));
    assert_eq!(
        presented(&h),
        before + 1,
        "no fallback frame after the echo"
    );
}

#[test]
fn a_key_without_echo_paints_at_the_deadline() {
    let (mut h, fake, _tid) = typing_harness();
    // A blink tick hid the cursor before the key.
    h.handler_mut().app_mut().toggle_blink();
    assert!(!h.handler().app().blink_visible());
    let before = presented(&h);
    let typed = Instant::now();
    h.send(WM_CHAR, 'a' as usize, 0);
    assert_eq!(fake.lock().unwrap().outgoing(), b"a");
    let mut painted_at = None;
    while typed.elapsed() < Duration::from_secs(2) {
        pump_no_mouse(&mut h);
        if presented(&h) > before {
            painted_at = Some(typed.elapsed());
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let painted_at = painted_at.expect("the fallback deadline paints");
    assert!(
        painted_at >= ECHO_FALLBACK && painted_at <= Duration::from_millis(500),
        "painted {painted_at:?} after the key"
    );
    assert!(
        h.handler().app().blink_visible(),
        "the fallback frame draws the cursor in its visible phase"
    );
    pump_for(&mut h, Duration::from_millis(100));
    assert_eq!(presented(&h), before + 1, "exactly one fallback frame");
}

#[test]
fn a_cursor_hide_chunk_wake_does_not_paint_before_the_echo() {
    let (mut h, fake, tid) = typing_harness();
    let before = presented(&h);
    let typed = Instant::now();
    h.send(WM_CHAR, 'a' as usize, 0);
    // PSReadLine hides the cursor ~2 ms after the key; its reader thread
    // posts WM_NORIBA_WAKE.
    fake.lock().unwrap().push_incoming(b"\x1b[m\x1b[?25l");
    h.send(WM_NORIBA_WAKE, 0, 0);
    pump_no_mouse(&mut h);
    let elapsed = typed.elapsed();
    let in_time = elapsed < ECHO_FALLBACK;
    if in_time {
        assert_eq!(
            presented(&h),
            before,
            "the hide-only wake paints nothing ({elapsed:?} after the key)"
        );
    } else {
        // The deadline was due, so that frame painted and refreshed the
        // preview card; the echo's card refresh is then throttled and
        // asks for a `PreviewRefresh` frame of its own (seen under the
        // parallel `qa run --record`).
        eprintln!("skipped the frame-count checks: {elapsed:?} after the key");
    }

    // The echo's wake paints once; the deadline then has nothing to do.
    fake.lock().unwrap().push_incoming(b"a\x1b[?25h");
    h.send(WM_NORIBA_WAKE, 0, 0);
    pump_no_mouse(&mut h);
    let after_echo = presented(&h);
    assert!(after_echo > before, "the echo's wake paints");
    assert!(
        h.handler()
            .app()
            .test_session_visible_text(tid)
            .contains('a')
    );
    pump_for(&mut h, ECHO_FALLBACK + Duration::from_millis(100));
    if in_time {
        assert_eq!(
            presented(&h),
            after_echo,
            "no fallback frame after the echo"
        );
    }
}

#[test]
fn a_cursor_hide_chunk_without_echo_paints_at_the_deadline() {
    let (mut h, fake, _tid) = typing_harness();
    let before = presented(&h);
    let typed = Instant::now();
    h.send(WM_CHAR, 'a' as usize, 0);
    fake.lock().unwrap().push_incoming(b"\x1b[?25l");
    h.send(WM_NORIBA_WAKE, 0, 0);
    let mut painted_at = None;
    while typed.elapsed() < Duration::from_secs(2) {
        pump_no_mouse(&mut h);
        if presented(&h) > before {
            painted_at = Some(typed.elapsed());
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let painted_at = painted_at.expect("the fallback deadline paints");
    assert!(
        painted_at >= ECHO_FALLBACK && painted_at <= Duration::from_millis(500),
        "painted {painted_at:?} after the key"
    );
    pump_for(&mut h, Duration::from_millis(100));
    assert_eq!(presented(&h), before + 1, "exactly one frame");
}

/// Paints that run `on_paint` actions for the frame-cause tests (#148).
struct CauseHandler {
    window: Window,
    /// Run inside the next paint, in order: request-after-render, invalidate.
    request_after_render: bool,
    invalidate: bool,
}

impl WindowHandler for CauseHandler {
    fn on_paint(&mut self) {
        if std::mem::take(&mut self.request_after_render) {
            self.window.request_frame_after_render();
        }
        if std::mem::take(&mut self.invalidate) {
            self.window.invalidate();
        }
        self.window.end_render();
    }
    fn on_key_down(&mut self, _vk: u32, _mods: u32, _repeat: u16) {}
    fn on_char(&mut self, _ch: u16, _repeat: u16) {}
    fn on_resize(&mut self, _w: u32, _h: u32) {}
    fn on_close_request(&mut self) {}
}

fn cause_harness() -> HandlerHarness<CauseHandler> {
    let window = Window::create_test_with_real_proc_shown().expect("shown test window");
    let mut h = install_handler_for_test(
        window,
        CauseHandler {
            window,
            request_after_render: false,
            invalidate: false,
        },
    );
    h.send(WM_PAINT, 0, 0);
    h.pump();
    let _ = window.take_frame_cause();
    h
}

#[test]
fn wake_fn_marks_a_wake_and_invalidate_marks_explicit() {
    let mut h = cause_harness();
    let window = h.window();
    (window.make_wake_fn())();
    h.pump();
    let cause = window.take_frame_cause();
    assert!(cause.wake, "the WakeFn marks a wake");
    assert!(!cause.explicit, "a wake alone is not an explicit request");

    window.invalidate();
    let cause = window.take_frame_cause();
    assert!(cause.explicit, "invalidate marks explicit");
    assert!(!cause.wake);
}

#[test]
fn request_after_render_is_explicit_after_end_render() {
    let mut h = cause_harness();
    h.handler_mut().request_after_render = true;
    h.send(WM_PAINT, 0, 0);
    // Dispatch only the posted wparam-1 wake: a full pump would also run the
    // paint it invalidates, whose `take` + `end_render` consume the cause.
    let mut msg = MSG::default();
    // SAFETY: a plain message loop on this thread for its own window.
    unsafe {
        while PeekMessageW(
            &mut msg,
            Some(h.hwnd()),
            WM_NORIBA_WAKE,
            WM_NORIBA_WAKE,
            PM_REMOVE,
        )
        .as_bool()
        {
            DispatchMessageW(&msg);
        }
    }
    let cause = h.window().take_frame_cause();
    assert!(cause.explicit, "the requested frame is explicit");
    assert!(!cause.wake);
}

#[test]
fn invalidate_inside_render_does_not_leak_into_the_next_frame() {
    let mut h = cause_harness();
    h.handler_mut().invalidate = true;
    h.send(WM_PAINT, 0, 0);
    assert!(
        !h.window().take_frame_cause().explicit,
        "end_render forgets an invalidate the ValidateRect wipes"
    );
}

/// #148: a background session's backlog keeps draining while the window is
/// minimized, where an invalidate (or a deadline frame) gets no `WM_PAINT`.
#[test]
fn background_backlog_keeps_draining_while_minimized() {
    let window = Window::create_test_with_real_proc_shown().expect("shown test window");
    let mut app = App::new_test_app_on(window, SettingsState::default(), Vec::new()).expect("app");
    let (_active, _active_pty) = app.test_seed_fake_session();
    let (background, fake) = app.test_seed_fake_session_inactive();
    let mut h = install_handler_for_test(window, Runner::new(app));
    h.send(WM_PAINT, 0, 0);
    h.pump();
    h.minimize_no_activate();
    h.pump();

    let mut burst = b"y\r\n".repeat(116 * 1024 / 3);
    burst.extend_from_slice(b"PROMPT$ ");
    fake.lock().unwrap().push_incoming(&burst);
    // The reader thread's wake: the WakeFn marks it, then posts wparam 0.
    (window.make_wake_fn())();
    // Only what is queued now, no deadline wake-up: each frame's own request
    // must reach Phase A of the next one (this test window gets WM_PAINT
    // even when iconic, so a later deadline frame would hide the stall).
    for _ in 0..4 {
        h.pump();
    }
    assert!(
        h.handler()
            .app()
            .test_session_visible_text(background)
            .contains("PROMPT$ "),
        "the minimized window keeps taking the background backlog in"
    );
}

/// #148: `request_wake_frame` marks the frame a wake when `wnd_proc`
/// dispatches it, and an iconic window paints it directly (v0.4.7 QA-6).
#[test]
fn wake_frame_request_paints_an_iconic_window_as_a_wake() {
    let window = Window::create_test_with_real_proc().expect("real-proc test window");
    let mut h = install_handler_for_test(window, RecordingHandler::default());
    h.minimize_no_activate();
    h.pump();
    h.handler_mut().take();
    let _ = window.take_frame_cause();
    window.request_wake_frame();
    assert_eq!(
        window.take_frame_cause(),
        Default::default(),
        "nothing is marked until the request is dispatched"
    );
    h.pump();
    assert!(h.handler_mut().take().contains(&RecordedOp::Paint));
    let cause = window.take_frame_cause();
    assert!(cause.wake, "the dispatched request is a wake");
    assert!(!cause.explicit, "and may wait for the ambient tick");
}
