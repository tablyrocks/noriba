#![cfg(target_os = "windows")]
//! v0.5.10 (spec §5 D): a frame requested from inside `render` survives the
//! post-paint `ValidateRect`, nothing is posted without a request (no
//! `WM_PAINT` spin), and `Window::request_frame_at` wakes the window
//! through `WM_NORIBA_DEADLINE` at its deadline.

use std::time::{Duration, Instant};

use noriba_config::settings::SettingsState;
use noriba_gui::app::App;
use noriba_gui::window::test_synth::{
    HandlerHarness, RecordedOp, RecordingHandler, install_handler_for_test,
};
use noriba_gui::window::{Runner, Window, WindowHandler};
use windows::Win32::UI::WindowsAndMessaging::WM_PAINT;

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
    fn on_key_down(&mut self, _vk: u32, _mods: u32) {}
    fn on_char(&mut self, _ch: u16) {}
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
        fired_at >= Duration::from_millis(20) && fired_at <= Duration::from_millis(200),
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
