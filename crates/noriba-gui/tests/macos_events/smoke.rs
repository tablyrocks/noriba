//! Harness smoke tests (v0.4.18 Task 5): the real window stack builds,
//! stays off screen and in the background, never touches the user's
//! pasteboard / shell / saves, and `Drop` restores the process state.

use std::sync::atomic::Ordering;

use objc2::ClassType;

use objc2_app_kit::{
    NSApplicationActivationPolicy, NSEventModifierFlags, NSEventType, NSPasteboard, NSWorkspace,
};
use objc2_foundation::{MainThreadMarker, NSPoint};

use noriba_gui::app::KeyRouted;
use noriba_gui::platform::macos::event_loop::PendingInput;
use noriba_gui::platform::macos::os_state::{self, Overrides};
use noriba_gui::platform::macos::side_effects::{self, SideEffect};
use noriba_gui::platform::macos::test_synth::{MacHarness, events};
use noriba_gui::platform::macos::window::QUIT_CONFIRMED;

pub fn runner_runs_on_the_main_thread() {
    assert!(
        MainThreadMarker::new().is_some(),
        "macos_events tests must run on the main thread"
    );
}

pub fn harness_builds_the_real_window_stack() {
    let h = MacHarness::new();
    let content = h.main.window.contentView().expect("content view");
    assert!(
        std::ptr::eq(&*content, h.main.container.as_super()),
        "the ContainerView is the content view"
    );
    let subviews = content.subviews();
    assert_eq!(
        subviews.len(),
        1,
        "only the terminal until a viewer is shown"
    );
    assert!(std::ptr::eq(
        &*subviews.objectAtIndex(0),
        h.main.view.as_super()
    ));
    assert!(content.isFlipped());
    // The terminal still fills the content area and stays first responder.
    assert_eq!(h.main.view.frame(), content.bounds());
    let fr = h.main.window.firstResponder().expect("first responder");
    assert!(std::ptr::eq(&*fr, h.main.view.as_super().as_super()));
    assert!(h.main.app.mainMenu().is_some(), "install_main_menu ran");
    assert!(h.main.app.delegate().is_some(), "AppDelegate installed");
    assert_eq!(
        h.main.app.activationPolicy(),
        NSApplicationActivationPolicy::Accessory
    );
    h.with_app(|app| {
        assert!(app.modal_stack().is_empty());
        assert!(app.test_fake_spawns().is_empty(), "boot spawns nothing");
    });
}

pub fn harness_window_does_not_take_the_foreground() {
    let front = || {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map(|a| a.processIdentifier())
    };
    let before = front();
    let h = MacHarness::new();
    h.render();
    // A bounded settle, so a slow asynchronous activation still lands.
    let settle = std::time::Instant::now() + std::time::Duration::from_millis(300);
    while std::time::Instant::now() < settle {
        h.pump();
    }
    assert_eq!(
        front(),
        before,
        "building and drawing the harness changed the frontmost app"
    );
    assert_eq!(
        h.main.app.activationPolicy(),
        NSApplicationActivationPolicy::Accessory,
        "the harness app stays an accessory (no Dock icon, no menu bar)"
    );
    assert!(!h.main.app.isActive(), "the harness never activates noriba");
    assert!(!h.main.window.isKeyWindow(), "the test window is never key");
    assert!(h.main.app.keyWindow().is_none(), "noriba has no key window");
    drop(h);
    noriba_gui::platform::macos::test_synth::assert_still_in_background(
        std::time::Duration::from_millis(300),
    );
}

/// Spec §9.1: the ordered test window sits at (-20000, -20000), where no
/// screen shows it, and stays there after a frame and a run-loop turn.
pub fn harness_window_stays_off_screen() {
    let h = MacHarness::new();
    h.render();
    h.pump();
    let frame = h.main.window.frame();
    assert_eq!(
        frame.origin,
        NSPoint::new(-20000.0, -20000.0),
        "the window was pulled back on screen"
    );
    assert!(
        h.main.window.isVisible(),
        "ordered in (mouse / scroll events need it)"
    );
    let screens = objc2_app_kit::NSScreen::screens(h.mtm);
    for screen in screens.iter() {
        let s = screen.frame();
        let overlaps = frame.origin.x < s.origin.x + s.size.width
            && s.origin.x < frame.origin.x + frame.size.width
            && frame.origin.y < s.origin.y + s.size.height
            && s.origin.y < frame.origin.y + frame.size.height;
        assert!(!overlaps, "the window {frame:?} overlaps screen {s:?}");
    }
}

/// Spec §9.2 (y): the ordered test window is behind every other app's
/// window. Leaving Mission Control without picking a window makes the Dock
/// activate the owner of the topmost window; a test window ordered above
/// the developer's windows made noriba the active app mid-run. (On a
/// machine with no other windows this holds trivially.)
pub fn harness_window_is_behind_every_other_app_window() {
    let h = MacHarness::new();
    h.render();
    h.pump();
    assert!(h.main.window.isVisible(), "the test window is ordered in");
    let below = noriba_gui::platform::macos::test_synth::other_app_windows_below(h.window_number());
    assert!(
        below.is_empty(),
        "the test window is above other apps' windows: {below:?}"
    );
}

pub fn harness_drop_restores_process_state() {
    {
        let h = MacHarness::new();
        // Dirty every piece of process state the harness owns.
        QUIT_CONFIRMED.store(true, Ordering::SeqCst);
        os_state::set_overrides_for_test(Overrides {
            key_window: Some(false),
            ..Overrides::default()
        });
        assert!(side_effects::recording());
        let dir = h.own_dir_path().expect("new() owns its dir").to_path_buf();
        assert!(dir.exists());
        drop(h);
        // Final review I1: the save handles are flushed and joined in
        // `Drop`, so no debounced save (500 ms) can recreate the removed
        // dir after the harness is gone.
        std::thread::sleep(std::time::Duration::from_millis(600));
        assert!(
            !dir.exists(),
            "a late save recreated the dropped harness's dir {}",
            dir.display()
        );
    }
    assert!(
        !QUIT_CONFIRMED.load(Ordering::SeqCst),
        "QUIT_CONFIRMED reset"
    );
    assert!(!os_state::overrides_active(), "os_state overrides cleared");
    assert!(!side_effects::recording(), "record mode off");
    let mtm = MainThreadMarker::new().unwrap();
    let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
    assert!(app.delegate().is_none(), "delegate removed");
    assert!(app.mainMenu().is_none(), "main menu removed");
    // A second harness builds cleanly after the first one.
    let again = MacHarness::new();
    again.render();
}

/// Task 4 review: the harness itself turns record mode on, so a bell /
/// Dock bounce / Finder open from a test is logged, never performed.
pub fn harness_records_os_side_effects_instead_of_performing_them() {
    let h = MacHarness::new();
    assert!(side_effects::recording(), "MacHarness turns record mode on");
    h.with_app(|app| {
        app.window().play_bell_sound();
        app.window().flash_taskbar();
    });
    let effects = side_effects::take_for_test();
    assert_eq!(effects.len(), 2, "{effects:?}");
    assert_eq!(effects[0], SideEffect::Beep);
    assert!(matches!(effects[1], SideEffect::RequestAttention(_)));
}

/// Compares the general pasteboard's `changeCount` before and after, so a
/// developer copying anything while this test runs (about 1 s) makes it
/// fail falsely; re-run it.
pub fn record_mode_clipboard_never_touches_the_general_pasteboard() {
    let before = NSPasteboard::generalPasteboard().changeCount();
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    fake.lock().unwrap().push_incoming(b"copy me\r\n");
    h.render();
    h.with_app(|app| {
        app.window().write_clipboard_text("from test");
        assert_eq!(
            app.window().read_clipboard_text().as_deref(),
            Some("from test")
        );
    });
    drop(h);
    assert_eq!(
        NSPasteboard::generalPasteboard().changeCount(),
        before,
        "general pasteboard untouched"
    );
}

pub fn test_boot_never_spawns_a_native_pty() {
    let dir = noriba_gui::platform::macos::test_synth::HarnessDir::new();
    let settings = noriba_config::settings::SettingsState::default();
    {
        let h = MacHarness::boot(&dir, settings.clone());
        h.with_app(|app| {
            let shell = noriba_gui::state::shell_choice::available_picker_shells()[0].shell;
            app.spawn_terminal(shell).expect("spawn");
            assert_eq!(
                app.test_fake_spawns().len(),
                1,
                "Cmd+T path made a fake session"
            );
            app.test_flush_saves();
        });
    }
    // The saved workspace now lists a terminal; a second boot must not
    // restore it (a restore would spawn through `restore_from_workspace`,
    // not the fake seam, so check the sessions and the projects directly).
    let saved = std::fs::read_to_string(dir.path().join("workspace.toml"))
        .expect("the first boot saved a workspace");
    assert!(saved.contains("[[projects.terminals]]"), "{saved}");
    let h = MacHarness::boot(&dir, settings);
    h.with_app(|app| {
        assert_eq!(app.test_session_count(), 0, "no session was restored");
        assert!(
            app.test_state_mut()
                .projects
                .iter()
                .all(|p| p.terminals.is_empty()),
            "no terminal was restored"
        );
    });
}

/// C6: what the view dispatched / routed is recorded for the test.
pub fn dispatch_recording_captures_inputs_and_key_routes() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    let win = h.window_number();
    h.main.view.keyDown(&events::key_down(
        win,
        NSEventModifierFlags::empty(),
        "\u{f700}",
        "\u{f700}",
        events::kc::UP,
    ));
    assert_eq!(h.take_key_routed(), vec![KeyRouted::Consumed]);
    assert_eq!(
        fake.lock().unwrap().outgoing(),
        b"\x1b[A",
        "Up reached the PTY"
    );

    let at = h.cell_point(2, 3);
    h.main.view.mouseDown(&events::mouse(
        NSEventType::LeftMouseDown,
        win,
        at,
        NSEventModifierFlags::empty(),
        1,
    ));
    let dispatched = h.take_dispatched();
    assert!(
        dispatched
            .iter()
            .any(|i| matches!(i, PendingInput::MouseDown { .. })),
        "{dispatched:?}"
    );
    assert!(h.take_dispatched().is_empty(), "take drains the log");
}

/// Spec §9.1 Q7 (Task 0 review): a scroll built with the CG-location trick
/// and sent through `window.sendEvent` reaches the view at exactly the
/// requested window point.
pub fn scroll_reaches_the_view_at_the_requested_point() {
    let h = MacHarness::new();
    let _ = h.seed_fake_session();
    let at = h.cell_point(5, 5);
    let expected = h.with_app(|app| app.test_cell_center_px(5, 5)).unwrap();
    let ev = events::scroll(-30, at, h.primary_screen_height());
    h.main.window.sendEvent(&ev);
    let wheels: Vec<_> = h
        .take_dispatched()
        .into_iter()
        .filter_map(|i| match i {
            PendingInput::Wheel {
                delta_y,
                precise,
                x,
                y,
                ..
            } => Some((delta_y, precise, x, y)),
            _ => None,
        })
        .collect();
    assert_eq!(wheels.len(), 1, "one scrollWheel: reached the view");
    let (delta_y, precise, x, y) = wheels[0];
    assert!(precise, "pixel scroll is precise");
    assert!(delta_y < 0.0, "delta {delta_y}");
    assert!(
        (x - expected.0).abs() <= 1 && (y - expected.1).abs() <= 1,
        "wheel at ({x}, {y}), expected {expected:?}"
    );
}
