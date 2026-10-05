//! Window and application delegates, and the launch geometry restore,
//! through the real window and `TerminalView` (v0.4.18 Task 8).
//!
//! No window is ever key (spec §9.1): key / resign-key, miniaturize and
//! occlusion come from `os_state` overrides plus hand-posted
//! notifications, and nothing here calls the real `miniaturize:`,
//! `toggleFullScreen:`, `terminate:` or `activate`. The geometry tests use
//! [`MacHarness::boot_hidden`]: a never-ordered window whose frame may sit
//! on a real screen without ever being shown (spec §9.2 (t)).

use std::io::Write;
use std::sync::{Arc, Mutex};

use objc2::msg_send;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSApplicationDidChangeScreenParametersNotification, NSApplicationTerminateReply,
    NSRequestUserAttentionType, NSScreen, NSWindow, NSWindowDidBecomeKeyNotification,
    NSWindowDidChangeOcclusionStateNotification, NSWindowDidChangeScreenNotification,
    NSWindowDidDeminiaturizeNotification, NSWindowDidExitFullScreenNotification,
    NSWindowDidMiniaturizeNotification, NSWindowDidResignKeyNotification, NSWindowStyleMask,
    NSWindowWillEnterFullScreenNotification,
};
use objc2_foundation::{NSNotificationCenter, NSPoint, NSRect, NSSize};
use tracing_subscriber::fmt::MakeWriter;

use noriba_config::settings::{SettingsState, WindowGeometry, WindowShowState};
use noriba_gui::cocoa_geometry::{geometry_to_frame, is_frame_reachable, rescue_frame};
use noriba_gui::platform::macos::event_loop::PendingInput;
use noriba_gui::platform::macos::geometry::{cocoa_frame, ns_rect, visible_screen_frames};
use noriba_gui::platform::macos::os_state;
use noriba_gui::platform::macos::power::trigger_power_observers_for_test;
use noriba_gui::platform::macos::side_effects::{self, SideEffect};
use noriba_gui::platform::macos::single_instance::post_activation_request;
use noriba_gui::platform::macos::test_synth::{HarnessDir, MacHarness};
use noriba_gui::state::modal::ModalForm;
use noriba_gui::state::window_state::PowerSource;

/// Default content size `run.rs` opens at (`INITIAL_CONTENT_SIZE`).
const DEFAULT_CONTENT: (f64, f64) = (1024.0, 640.0);

/// What `build_main_window` logs when the saved frame is not used.
const FALLBACK_LOG: &str =
    "saved window geometry is off-screen or invalid; falling back to the centered default";

fn saved_settings(dir: &HarnessDir) -> SettingsState {
    noriba_config::settings_io::load(&dir.path().join("settings.toml"))
        .expect("settings.toml written")
}

fn saved_window(dir: &HarnessDir) -> WindowGeometry {
    saved_settings(dir).window.expect("[window] saved")
}

fn close(a: NSRect, b: NSRect) -> bool {
    (a.origin.x - b.origin.x).abs() <= 1.0
        && (a.origin.y - b.origin.y).abs() <= 1.0
        && (a.size.width - b.size.width).abs() <= 1.0
        && (a.size.height - b.size.height).abs() <= 1.0
}

/// The saved `[window]` normal frame as an `NSRect`.
fn saved_frame(h: &MacHarness, g: &WindowGeometry) -> NSRect {
    ns_rect(geometry_to_frame(g, h.primary_screen_height()))
}

fn primary_visible_frame(h: &MacHarness) -> NSRect {
    NSScreen::screens(h.mtm)
        .firstObject()
        .expect("a screen")
        .visibleFrame()
}

/// A frame fully inside the primary screen's visible area and unlike the
/// centred default. Only used on a never-ordered (`boot_hidden`) window,
/// so nothing appears on screen.
fn on_screen_frame(h: &MacHarness) -> NSRect {
    let screen = primary_visible_frame(h);
    NSRect::new(
        NSPoint::new(screen.origin.x + 40.0, screen.origin.y + 50.0),
        NSSize::new(900.0, 560.0),
    )
}

/// The `[window]` value noriba would persist right now.
fn live_geometry(h: &MacHarness) -> WindowGeometry {
    h.with_app(|app| app.window().geometry())
        .expect("a geometry")
}

/// A `MakeWriter` that appends everything to a shared buffer.
#[derive(Clone, Default)]
struct LogBuf(Arc<Mutex<Vec<u8>>>);

impl Write for LogBuf {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for LogBuf {
    type Writer = LogBuf;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

impl LogBuf {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

/// Run `f` with a scoped subscriber that captures this thread's logs.
fn capture_logs<R>(f: impl FnOnce() -> R) -> (R, String) {
    let buf = LogBuf::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(buf.clone())
        .with_ansi(false)
        .finish();
    let out = tracing::subscriber::with_default(subscriber, f);
    (out, buf.text())
}

pub fn mev010_resize_and_move_resnapshot_geometry() {
    let h = MacHarness::new();
    let before = live_geometry(&h);
    let mut f = h.main.window.frame();
    f.size.width += 30.0;
    h.main.window.setFrame_display(f, false);
    let d = h.take_dispatched();
    assert!(d.contains(&PendingInput::Resize), "setFrameSize: → Resize");
    assert!(
        d.contains(&PendingInput::GeometryChanged),
        "windowDidResize: → GeometryChanged: {d:?}"
    );
    f.origin.x += 15.0;
    h.main.window.setFrame_display(f, false);
    let d = h.take_dispatched();
    assert!(
        d.contains(&PendingInput::GeometryChanged),
        "windowDidMove: → GeometryChanged: {d:?}"
    );
    assert!(!d.contains(&PendingInput::Resize), "a move is not a resize");
    let after = live_geometry(&h);
    assert_eq!(after.normal_width, before.normal_width + 30);
    assert_eq!(after.normal_x, before.normal_x + 15);
}

pub fn mev011_key_miniaturize_and_occlusion_delegates() {
    let h = MacHarness::new();
    let state = |h: &MacHarness| {
        h.with_app(|app| {
            let w = &app.test_state_mut().window_state;
            (w.focused, w.minimized, w.occluded)
        })
    };
    assert_eq!(state(&h), (true, false, false), "precondition");

    h.notify_window(unsafe { NSWindowDidResignKeyNotification });
    assert_eq!(h.take_dispatched(), vec![PendingInput::Focus(false)]);
    assert_eq!(state(&h), (false, false, false), "resign key → unfocused");

    h.notify_window(unsafe { NSWindowDidBecomeKeyNotification });
    assert_eq!(h.take_dispatched(), vec![PendingInput::Focus(true)]);
    assert_eq!(state(&h), (true, false, false), "become key → focused");

    h.notify_window(unsafe { NSWindowDidMiniaturizeNotification });
    assert_eq!(h.take_dispatched(), vec![PendingInput::Minimized(true)]);
    assert_eq!(state(&h), (true, true, false), "miniaturized");

    h.notify_window(unsafe { NSWindowDidDeminiaturizeNotification });
    assert_eq!(h.take_dispatched(), vec![PendingInput::Minimized(false)]);
    assert_eq!(state(&h), (true, false, false), "deminiaturized");

    os_state::update_overrides_for_test(|o| o.occlusion_visible = Some(false));
    h.notify_window(unsafe { NSWindowDidChangeOcclusionStateNotification });
    assert_eq!(h.take_dispatched(), vec![PendingInput::Occluded(true)]);
    assert_eq!(state(&h), (true, false, true), "occluded");

    os_state::update_overrides_for_test(|o| o.occlusion_visible = Some(true));
    h.notify_window(unsafe { NSWindowDidChangeOcclusionStateNotification });
    assert_eq!(h.take_dispatched(), vec![PendingInput::Occluded(false)]);
    assert_eq!(state(&h), (true, false, false), "visible again");
}

pub fn mev012_backing_and_screen_changes_apply_the_scale() {
    let h = MacHarness::new();
    let scale = h.main.window.backingScaleFactor();
    let wrong = if scale == 3.0 { 1.0 } else { 3.0 };

    // `viewDidChangeBackingProperties`: noriba reads the real scale and
    // applies it, replacing a stale one.
    h.main
        .view
        .test_dispatch(PendingInput::BackingChanged(wrong));
    assert_eq!(h.with_app(|app| app.test_backend_dpi_scale()), wrong as f32);
    h.take_dispatched();
    // SAFETY: NSView hook implemented by TerminalView.
    let _: () = unsafe { msg_send![h.view_object(), viewDidChangeBackingProperties] };
    assert_eq!(
        h.take_dispatched(),
        vec![PendingInput::BackingChanged(scale)]
    );
    assert_eq!(h.with_app(|app| app.test_backend_dpi_scale()), scale as f32);
    let layer = h.with_app(|app| app.test_metal_layer());
    assert_eq!(layer.contentsScale(), scale);

    // `windowDidChangeScreen:`: re-snapshots the geometry and, when the
    // layer still carries another screen's scale, re-applies the real one.
    layer.setContentsScale(wrong);
    h.main
        .view
        .test_dispatch(PendingInput::BackingChanged(wrong));
    h.take_dispatched();
    h.notify_window(unsafe { NSWindowDidChangeScreenNotification });
    assert_eq!(
        h.take_dispatched(),
        vec![
            PendingInput::BackingChanged(scale),
            PendingInput::ScreenChanged
        ]
    );
    assert_eq!(h.with_app(|app| app.test_backend_dpi_scale()), scale as f32);
    assert_eq!(layer.contentsScale(), scale);

    // Same screen, same scale: only the geometry re-snapshot.
    h.notify_window(unsafe { NSWindowDidChangeScreenNotification });
    assert_eq!(h.take_dispatched(), vec![PendingInput::ScreenChanged]);
}

pub fn mev013_window_should_close_requests_close() {
    let h = MacHarness::new();
    let (_tid, _fake) = h.seed_fake_session();
    let window: &NSWindow = &h.main.window;
    // SAFETY: TerminalView implements `windowShouldClose:` with this
    // signature.
    let allowed: bool = unsafe { msg_send![h.view_object(), windowShouldClose: window] };
    assert!(!allowed, "AppKit never closes the window itself");
    assert_eq!(h.take_dispatched(), vec![PendingInput::CloseRequest]);
    h.with_app(|app| {
        assert_eq!(app.modal_stack().len(), 1, "a modal for a live terminal");
        assert!(matches!(
            app.modal_stack()[0].form,
            ModalForm::ExitApp { .. }
        ));
    });
    assert!(side_effects::take_for_test().is_empty(), "no quit");
}

pub fn mev014_terminate_and_screen_parameters() {
    let h = MacHarness::new();
    assert_eq!(
        h.with_app(|app| app.test_session_count()),
        0,
        "precondition"
    );
    side_effects::take_for_test();

    // Not confirmed yet: cancel and re-ask `App` on a later turn, which
    // quits at once with nothing live (recorded, never performed).
    assert_eq!(
        h.app_should_terminate(),
        NSApplicationTerminateReply::TerminateCancel
    );
    assert!(h.take_dispatched().is_empty(), "not inside the callback");
    h.pump_until("the close request", |h| {
        h.take_dispatched().contains(&PendingInput::CloseRequest)
    });
    assert_eq!(side_effects::take_for_test(), vec![SideEffect::Terminate]);
    // `post_quit` confirmed the quit: the next request passes.
    assert_eq!(
        h.app_should_terminate(),
        NSApplicationTerminateReply::TerminateNow
    );

    // Screen parameters: the window at (-20000, -20000) is unreachable, so
    // it is rescued onto the primary screen. Ordered out first so the
    // rescued frame is never shown.
    h.main.window.orderOut(None);
    let before = h.main.window.frame();
    let expected = rescue_frame(cocoa_frame(before), &visible_screen_frames(h.mtm))
        .expect("the off-screen frame is unreachable");
    let app_obj: &AnyObject = &h.main.app;
    // SAFETY: AppKit's notification-name static; NSApp as the object, as
    // AppKit posts it (it delivers it to the delegate).
    unsafe {
        NSNotificationCenter::defaultCenter().postNotificationName_object(
            NSApplicationDidChangeScreenParametersNotification,
            Some(app_obj),
        )
    };
    let d = h.take_dispatched();
    assert!(
        d.contains(&PendingInput::ScreenParametersChanged),
        "delegate → ScreenParametersChanged: {d:?}"
    );
    let after = h.main.window.frame();
    assert!(close(after, ns_rect(expected)), "{after:?} vs {expected:?}");
    assert!(is_frame_reachable(
        cocoa_frame(after),
        &visible_screen_frames(h.mtm)
    ));
    assert!(!h.main.window.isVisible(), "the rescue never showed it");

    // Reachable now: a second change leaves the window alone.
    unsafe {
        NSNotificationCenter::defaultCenter().postNotificationName_object(
            NSApplicationDidChangeScreenParametersNotification,
            Some(app_obj),
        )
    };
    assert!(
        h.take_dispatched()
            .contains(&PendingInput::ScreenParametersChanged)
    );
    assert!(close(h.main.window.frame(), after), "not moved again");
}

pub fn mev015_power_observers_apply_the_reprobed_values() {
    // Boot on AC / Low Power Mode off, whatever this Mac is on.
    os_state::update_overrides_for_test(|o| {
        o.power_source = Some(PowerSource::Ac);
        o.low_power_mode = Some(false);
    });
    let h = MacHarness::new();
    let power = |h: &MacHarness| {
        h.with_app(|app| {
            let w = &app.test_state_mut().window_state;
            (w.power_source, w.low_power_mode)
        })
    };
    h.pump();
    assert_eq!(power(&h), (PowerSource::Ac, false), "precondition");

    os_state::update_overrides_for_test(|o| {
        o.power_source = Some(PowerSource::Battery);
        o.low_power_mode = Some(true);
    });
    trigger_power_observers_for_test();
    h.pump_until("power callbacks", |h| {
        power(h) == (PowerSource::Battery, true)
    });
    let d = h.take_dispatched();
    assert!(d.contains(&PendingInput::PowerSource(PowerSource::Battery)));
    assert!(d.contains(&PendingInput::LowPowerMode(true)));

    // And back.
    os_state::update_overrides_for_test(|o| {
        o.power_source = Some(PowerSource::Ac);
        o.low_power_mode = Some(false);
    });
    trigger_power_observers_for_test();
    h.pump_until("power callbacks back", |h| {
        power(h) == (PowerSource::Ac, false)
    });
}

pub fn mev016_full_screen_delegates_freeze_and_release_the_tracker() {
    let h = MacHarness::new();
    let grow = |h: &MacHarness| {
        let mut f = h.main.window.frame();
        f.size.width += 100.0;
        h.main.window.setFrame_display(f, false);
    };

    // windowWillEnterFullScreen: → frozen; windowDidExitFullScreen: → released.
    let before = live_geometry(&h);
    h.notify_window(unsafe { NSWindowWillEnterFullScreenNotification });
    grow(&h);
    assert_eq!(
        live_geometry(&h),
        before,
        "frozen while entering full screen"
    );
    h.take_dispatched();
    h.notify_window(unsafe { NSWindowDidExitFullScreenNotification });
    assert_eq!(h.take_dispatched(), vec![PendingInput::GeometryChanged]);
    let released = live_geometry(&h);
    assert_eq!(released.normal_width, before.normal_width + 100, "released");

    // windowDidFailToEnterFullScreen: also releases it.
    h.notify_window(unsafe { NSWindowWillEnterFullScreenNotification });
    grow(&h);
    assert_eq!(live_geometry(&h), released, "frozen again");
    let window: &NSWindow = &h.main.window;
    // SAFETY: TerminalView implements `windowDidFailToEnterFullScreen:`,
    // which takes the window (not a notification).
    let _: () = unsafe { msg_send![h.view_object(), windowDidFailToEnterFullScreen: window] };
    assert_eq!(
        live_geometry(&h).normal_width,
        released.normal_width + 100,
        "released after a failed entry"
    );
}

pub fn mev016_should_zoom_records_the_pre_zoom_frame() {
    let dir = HarnessDir::new();
    let h = MacHarness::boot_hidden(&dir, SettingsState::default());
    let f = on_screen_frame(&h);
    h.main.window.setFrame_display(f, false);
    let pre = h.main.window.frame();
    // The real `zoom:` asks `windowShouldZoom:toFrame:` before resizing.
    h.main.window.zoom(None);
    assert!(h.main.window.isZoomed(), "zoomed");
    assert!(!h.main.window.isVisible(), "never shown");
    assert!(
        !close(h.main.window.frame(), pre),
        "the zoom changed the frame"
    );
    let g = live_geometry(&h);
    assert_eq!(g.show_state, WindowShowState::Maximized);
    assert!(
        close(saved_frame(&h, &g), pre),
        "the normal frame is the pre-zoom one: {g:?} vs {pre:?}"
    );
}

pub fn win001_frame_round_trips_through_settings_toml() {
    let dir = HarnessDir::new();
    let frame = {
        let h = MacHarness::boot_hidden(&dir, SettingsState::default());
        let f = on_screen_frame(&h);
        h.main.window.setFrame_display(f, false);
        h.with_app(|app| app.test_flush_saves());
        h.main.window.frame()
    };
    let saved = saved_window(&dir);
    assert_eq!(saved.show_state, WindowShowState::Normal);
    let h = MacHarness::boot_hidden(&dir, saved_settings(&dir));
    assert!(
        close(h.main.window.frame(), frame),
        "{:?} vs {frame:?}",
        h.main.window.frame()
    );
    assert!(!h.main.window.isZoomed());
}

pub fn win001_unreachable_saved_frames_fall_back_to_the_centred_default() {
    for bad in [
        WindowGeometry {
            normal_x: 99999,
            normal_y: 100,
            normal_width: 900,
            normal_height: 600,
            show_state: WindowShowState::Normal,
        },
        WindowGeometry {
            normal_x: 100,
            normal_y: 100,
            normal_width: 0,
            normal_height: 600,
            show_state: WindowShowState::Normal,
        },
    ] {
        let dir = HarnessDir::new();
        let settings = SettingsState {
            window: Some(bad.clone()),
            ..SettingsState::default()
        };
        let (h, logs) = capture_logs(|| MacHarness::boot_hidden(&dir, settings));
        assert!(logs.contains(FALLBACK_LOG), "{bad:?}: log was {logs}");
        let frame = h.main.window.frame();
        let content = h.main.window.contentRectForFrameRect(frame);
        assert_eq!((content.size.width, content.size.height), DEFAULT_CONTENT);
        let screen = primary_visible_frame(&h);
        let mid_x = frame.origin.x + frame.size.width / 2.0;
        assert!(
            (mid_x - (screen.origin.x + screen.size.width / 2.0)).abs() <= 1.0,
            "{bad:?}: horizontally centred: {frame:?} on {screen:?}"
        );
        assert!(
            is_frame_reachable(cocoa_frame(frame), &visible_screen_frames(h.mtm)),
            "{bad:?}: on a screen"
        );
    }
}

pub fn win002_zoomed_window_reopens_zoomed_and_unzooms_to_the_pre_zoom_frame() {
    let dir = HarnessDir::new();
    let pre = {
        let h = MacHarness::boot_hidden(&dir, SettingsState::default());
        let f = on_screen_frame(&h);
        h.main.window.setFrame_display(f, false);
        let pre = h.main.window.frame();
        h.main.window.zoom(None);
        assert!(h.main.window.isZoomed());
        h.with_app(|app| app.test_flush_saves());
        pre
    };
    let saved = saved_window(&dir);
    assert_eq!(saved.show_state, WindowShowState::Maximized);
    let h = MacHarness::boot_hidden(&dir, saved_settings(&dir));
    assert!(h.main.window.isZoomed(), "reopens zoomed");
    assert!(!h.main.window.isVisible(), "never shown");
    h.main.window.zoom(None);
    assert!(!h.main.window.isZoomed(), "un-zoomed");
    assert!(
        close(h.main.window.frame(), pre),
        "un-zoom returns to the pre-zoom frame: {:?} vs {pre:?}",
        h.main.window.frame()
    );
}

pub fn win003_full_screen_freezes_and_saves_the_pre_full_screen_frame() {
    let dir = HarnessDir::new();
    let pre = {
        let h = MacHarness::boot_hidden(&dir, SettingsState::default());
        let f = on_screen_frame(&h);
        h.main.window.setFrame_display(f, false);
        let pre = h.main.window.frame();
        h.notify_window(unsafe { NSWindowWillEnterFullScreenNotification });
        let mut big = pre;
        big.size.width += 300.0;
        h.main.window.setFrame_display(big, false);
        assert!(
            h.take_dispatched().contains(&PendingInput::GeometryChanged),
            "the resize re-snapshotted"
        );
        h.with_app(|app| app.test_flush_saves());
        pre
    };
    let h = MacHarness::boot_hidden(&dir, saved_settings(&dir));
    assert!(
        close(h.main.window.frame(), pre),
        "opens at the frame from before full screen: {:?} vs {pre:?}",
        h.main.window.frame()
    );
    assert!(
        !h.main
            .window
            .styleMask()
            .contains(NSWindowStyleMask::FullScreen)
    );
    assert!(!h.main.window.isZoomed());
}

/// Wait for the debounced `settings.toml` (no `test_flush_saves`, which
/// would re-snapshot) to hold the frame the window is at now.
fn wait_for_saved_current_frame(h: &MacHarness, dir: &HarnessDir) -> NSRect {
    let current = h.main.window.frame();
    let path = dir.path().join("settings.toml");
    h.pump_until("settings.toml with the current frame", |h| {
        noriba_config::settings_io::load(&path)
            .and_then(|s| s.window)
            .is_some_and(|g| close(saved_frame(h, &g), current))
    });
    current
}

pub fn win004_untouched_first_launch_saves_the_centred_default() {
    let no_saved = None;
    let off_screen = Some(WindowGeometry {
        normal_x: 99999,
        normal_y: 100,
        normal_width: 900,
        normal_height: 600,
        show_state: WindowShowState::Normal,
    });
    for saved in [no_saved, off_screen] {
        let dir = HarnessDir::new();
        let settings = SettingsState {
            window: saved.clone(),
            ..SettingsState::default()
        };
        let first = {
            let h = MacHarness::boot_hidden(&dir, settings);
            let frame = h.main.window.frame();
            let content = h.main.window.contentRectForFrameRect(frame);
            assert_eq!((content.size.width, content.size.height), DEFAULT_CONTENT);
            assert!(
                is_frame_reachable(cocoa_frame(frame), &visible_screen_frames(h.mtm)),
                "{saved:?}: centred on a screen"
            );
            let screen = primary_visible_frame(&h);
            let mid_x = frame.origin.x + frame.size.width / 2.0;
            assert!(
                (mid_x - (screen.origin.x + screen.size.width / 2.0)).abs() <= 1.0,
                "{saved:?}: horizontally centred: {frame:?} on {screen:?}"
            );
            // What the product saves by itself, not a test re-snapshot.
            wait_for_saved_current_frame(&h, &dir)
        };
        let h = MacHarness::boot_hidden(&dir, saved_settings(&dir));
        assert!(
            close(h.main.window.frame(), first),
            "{saved:?}: still centred at the default size"
        );
    }
}

pub fn start005_terminate_cancels_shows_exit_app_and_brings_noriba_forward_once() {
    for miniaturized in [false, true] {
        let h = MacHarness::new();
        let (_tid, _fake) = h.seed_fake_session();
        os_state::update_overrides_for_test(|o| o.miniaturized = Some(miniaturized));
        side_effects::take_for_test();
        assert_eq!(
            h.app_should_terminate(),
            NSApplicationTerminateReply::TerminateCancel
        );
        h.pump_until("ExitApp", |h| {
            h.with_app(|app| !app.modal_stack().is_empty())
        });
        h.with_app(|app| {
            assert_eq!(app.modal_stack().len(), 1);
            assert!(matches!(
                app.modal_stack()[0].form,
                ModalForm::ExitApp { .. }
            ));
        });
        h.pump();
        // ExitApp's sheet attach (v0.4.20) is logged too; not this test's subject.
        let effects: Vec<_> = side_effects::take_for_test()
            .into_iter()
            .filter(|e| !matches!(e, SideEffect::SheetAttached { .. }))
            .collect();
        assert_eq!(
            effects,
            vec![SideEffect::BringForward {
                deminiaturize: miniaturized
            }],
            "miniaturized = {miniaturized}"
        );
        // Still not confirmed: a second request is cancelled again.
        assert_eq!(
            h.app_should_terminate(),
            NSApplicationTerminateReply::TerminateCancel
        );
        h.pump();
    }
}

pub fn render004_returning_from_occlusion_draws_a_full_frame_with_the_latest_output() {
    // Blink off: the return itself must schedule the frame. Blink on: the
    // blink tick that resumes with it must not make that frame partial.
    for blinking in [false, true] {
        let h = MacHarness::new();
        let (tid, fake) = h.seed_fake_session();
        h.with_app(|app| app.test_set_cursor_blinking(blinking));
        h.render();
        os_state::update_overrides_for_test(|o| o.occlusion_visible = Some(false));
        h.notify_window(unsafe { NSWindowDidChangeOcclusionStateNotification });
        let presents = h.with_app(|app| app.test_present_count());
        fake.lock().unwrap().push_incoming(b"while-hidden\r\n");
        h.render();
        // Let every redraw the output queued run while still hidden.
        h.pump();
        h.pump();
        assert_eq!(
            h.with_app(|app| app.test_present_count()),
            presents,
            "blinking = {blinking}: hidden, no GPU frame"
        );
        assert!(
            h.with_app(|app| app.test_session_visible_text(tid))
                .contains("while-hidden"),
            "the output was still fed while hidden"
        );
        let partials = h.with_app(|app| app.test_partial_frame_count());
        os_state::update_overrides_for_test(|o| o.occlusion_visible = Some(true));
        h.notify_window(unsafe { NSWindowDidChangeOcclusionStateNotification });
        // No explicit render: returning to visible must schedule the frame.
        h.pump_until("a frame on return", |h| {
            h.with_app(|app| app.test_present_count()) > presents
        });
        assert_eq!(
            h.with_app(|app| app.test_partial_frame_count()),
            partials,
            "blinking = {blinking}: that frame was full"
        );
    }
}

pub fn notif008_background_bell_and_long_command_bounce_the_dock_once_each() {
    let mut settings = SettingsState::default();
    settings.notification.long_command_threshold_secs = 0;
    let dir = HarnessDir::new();
    let h = MacHarness::boot(&dir, settings);
    let (_tid, fake) = h.seed_fake_session();
    os_state::update_overrides_for_test(|o| o.key_window = Some(false));
    h.with_app(|app| app.set_window_focus(false));
    let attention = || -> Vec<SideEffect> {
        side_effects::take_for_test()
            .into_iter()
            .filter(|e| matches!(e, SideEffect::RequestAttention(_)))
            .collect()
    };
    let once = vec![SideEffect::RequestAttention(
        NSRequestUserAttentionType::InformationalRequest,
    )];
    side_effects::take_for_test();
    fake.lock().unwrap().push_incoming(b"\x07");
    h.render();
    assert_eq!(attention(), once, "background bell");
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b]133;A\x07\x1b]133;B\x07\x1b]133;C\x07");
    h.render();
    assert_eq!(attention(), vec![], "nothing while the command runs");
    fake.lock().unwrap().push_incoming(b"\x1b]133;D;0\x07");
    h.render();
    assert_eq!(attention(), once, "background long command");
    h.render();
    assert_eq!(attention(), vec![], "no repeat");
}

/// v0.4.21 START-010: a second launch's distributed notification makes the
/// primary (the view that holds the single-instance key) bring itself
/// forward, deminiaturizing a minimized window; a request for another key
/// is ignored.
pub fn mev026_single_instance_activation_request_brings_noriba_forward() {
    for miniaturized in [false, true] {
        let key = format!("test-mev026-{}-{miniaturized}", std::process::id());
        noriba_gui::platform::set_activation_key_for_test(Some(&key));
        let h = MacHarness::new();
        noriba_gui::platform::set_activation_key_for_test(None);
        os_state::update_overrides_for_test(|o| o.miniaturized = Some(miniaturized));
        side_effects::take_for_test();

        // A request for another key first, then ours: the other one must
        // not bring noriba forward, so exactly one BringForward arrives.
        post_activation_request(&format!("{key}-other"));
        post_activation_request(&key);
        let mut effects = Vec::new();
        h.pump_until("the activation request", |_| {
            effects.extend(side_effects::take_for_test());
            effects
                .iter()
                .any(|e| matches!(e, SideEffect::BringForward { .. }))
        });
        for _ in 0..10 {
            h.pump();
        }
        effects.extend(side_effects::take_for_test());
        assert_eq!(
            effects,
            vec![SideEffect::BringForward {
                deminiaturize: miniaturized
            }],
            "miniaturized = {miniaturized}"
        );
    }
}
