//! Main-thread test harness (v0.4.18 spec §3.3): the real NSApplication /
//! NSWindow / TerminalView assembled by `build_main_window`, booted with a
//! hermetic test `App`. One harness at a time; `Drop` restores every piece
//! of process state a test may have changed (Review Focus 1).
//!
//! What the harness guarantees (spec §9.1):
//! - The app is an `Accessory` and is never activated; the window is an
//!   [`OffscreenWindow`](crate::platform::macos::event_loop::OffscreenWindow)
//!   ordered in at (-20000, -20000), where no screen shows it (mouse and
//!   scroll events only reach an ordered window), behind every other app's
//!   window (Mission Control hands the foreground to the topmost window's
//!   owner, spec §9.2 (y)). It never becomes key, so
//!   focus is always decided by the `os_state` `key_window` override.
//! - `os_state` overrides `occlusion_visible = Some(true)` for the whole
//!   test (AppKit never reports the off-screen window `Visible`), merged
//!   into any override the test set before boot.
//! - `side_effects` record mode is on: the bell, Dock bounce, Finder,
//!   bring-forward and `terminate:` are recorded, never performed, and the
//!   clipboard lives in process memory.
//! - The `App` is a `TestBoot`: temp-dir saves, `hook_dir = None`, every
//!   spawn a `FakePty`.

mod browser;
pub mod dragging;
pub mod events;

pub use browser::remove_used_data_stores;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{ClassType, msg_send};
use objc2_app_kit::{
    NSApplication, NSApplicationTerminateReply, NSApplicationWillTerminateNotification,
    NSEventMask, NSRunningApplication, NSScreen, NSView, NSWindow, NSWorkspace,
};
use objc2_core_foundation::{CFRunLoop, kCFRunLoopDefaultMode};
use objc2_foundation::{
    MainThreadMarker, NSDate, NSDefaultRunLoopMode, NSNotification, NSNotificationCenter,
    NSNotificationName, NSObjectProtocol, NSPoint,
};

use noriba_config::settings::SettingsState;

use crate::app::{App, KeyRouted, TestBoot};
use crate::platform::macos::event_loop::{
    AppBoot, MacHost, MainWindow, PendingInput, ShowMode, WindowOpts, build_main_window,
};
use crate::platform::macos::window::reset_quit_confirmed_for_test;
use crate::platform::macos::{os_state, side_effects, timer};
use crate::state::ids::TerminalId;
use crate::widget_id::WidgetId;

/// A temp directory for one test's saves; removed on drop. (No `tempfile`:
/// this module ships in the lib, where only normal deps are available.)
pub struct HarnessDir(PathBuf);

impl HarnessDir {
    pub fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("noriba-macos-events-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create harness dir");
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Default for HarnessDir {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for HarnessDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct MacHarness {
    pub mtm: MainThreadMarker,
    pub main: MainWindow,
    _own_dir: Option<HarnessDir>,
}

static FINISHED_LAUNCHING: std::sync::Once = std::sync::Once::new();

impl MacHarness {
    /// Default settings (both mouse-clipboard features off), saving into a
    /// fresh temp dir.
    pub fn new() -> Self {
        let dir = HarnessDir::new();
        let mut h = Self::boot_with(WindowOpts::test(), TestBoot::in_dir(dir.path()));
        h._own_dir = Some(dir);
        h
    }

    /// Default settings with the viewer WKWebView enabled (v0.5.0 plan 3),
    /// saving into `dir`, which the harness keeps until it drops.
    pub fn boot_with_viewer(dir: HarnessDir) -> Self {
        let boot = TestBoot {
            viewer_webview: true,
            ..TestBoot::in_dir(dir.path())
        };
        let mut h = Self::boot_with(WindowOpts::test(), boot);
        h._own_dir = Some(dir);
        h
    }

    /// The `Window` services `App` holds (`TerminalView`'s handle).
    pub fn main_window_services(&self) -> crate::platform::macos::window::Window {
        self.main
            .view
            .window_services_handle()
            .expect("the harness booted an App")
    }

    /// Release the viewer WKWebView the way teardown does (`Drop` runs it
    /// first); a turn already queued must not recreate the page.
    pub fn shutdown_viewer(&self) {
        crate::platform::macos::viewer::shutdown(&self.main_window_services());
    }

    /// Evaluate `js` in the viewer page and wait (pumping, up to 3 s) for
    /// its result as JSON (`"\"text\""`, `"42"`, `undefined`, `error: ..`).
    pub fn page_eval(&self, js: &str) -> String {
        let services = self.main_window_services();
        let id = services.test_viewer_eval(js);
        let mut out = None;
        self.pump_until("page_eval", |_| {
            out = services.test_viewer_eval_result(id);
            out.is_some()
        });
        out.unwrap_or_default()
    }

    /// `settings` (as loaded from `dir`'s settings.toml by a previous
    /// harness, say), saving into `dir`, which the caller keeps alive.
    /// The settings are used verbatim (unlike `new()`, the clipboard
    /// features stay as given; record mode keeps the clipboard in memory).
    pub fn boot(dir: &HarnessDir, settings: SettingsState) -> Self {
        Self::boot_with(
            WindowOpts::test(),
            TestBoot::with_settings(dir.path(), settings),
        )
    }

    /// `boot`, but the window is never ordered on screen
    /// (`ShowMode::Hidden`), so its frame may sit on a real screen without
    /// ever being shown: the launch restore and centring run as in the
    /// product, and `zoom:` computes a real standard frame (spike Q4b; an
    /// off-screen window zooms to a degenerate 1×32 frame). Mouse and
    /// scroll events do not reach a never-ordered window (spike Q8h).
    pub fn boot_hidden(dir: &HarnessDir, settings: SettingsState) -> Self {
        let opts = WindowOpts {
            show: ShowMode::Hidden,
            ..WindowOpts::test()
        };
        let h = Self::boot_with(opts, TestBoot::with_settings(dir.path(), settings));
        assert!(
            !h.main.window.isVisible(),
            "a hidden harness is never shown"
        );
        h
    }

    fn boot_with(opts: WindowOpts, boot: TestBoot) -> Self {
        let mtm = MainThreadMarker::new().expect("MacHarness needs the main thread");
        let saved = boot.settings.window.clone();
        // Before the window exists, so nothing the boot does reaches the OS.
        side_effects::record_for_test(true);
        // #169: browser pages of this harness use a data store of their own.
        browser::use_fresh_store();
        // An off-screen window is never `Visible` and AppKit posts no
        // occlusion notification for it (Task 0 Q10); without this base
        // override noriba would skip every GPU frame. Merged into what a
        // test set before boot (power state, say), so those apply to the
        // boot probes too; `update_overrides_for_test` keeps it later.
        os_state::update_overrides_for_test(|o| o.occlusion_visible = Some(true));
        let app = NSApplication::sharedApplication(mtm);
        // Task 0 Q6: once per process, like the real `-[NSApplication run]`.
        FINISHED_LAUNCHING.call_once(|| finish_launching_in_background(&app));
        let main = build_main_window(mtm, opts, saved.as_ref(), AppBoot::Test(Box::new(boot)))
            .expect("build_main_window");
        main.view.record_dispatch_for_test(true);
        main.view.test_dispatch(PendingInput::Occluded(false));
        let h = Self {
            mtm,
            main,
            _own_dir: None,
        };
        h.pump();
        h.take_dispatched();
        h.take_key_routed();
        // Boot's own `set_dark_chrome` lands on this first turn; a test
        // starts from a clean record.
        side_effects::take_for_test();
        h
    }

    /// Run `f` with the host borrowed. Panics if the host is busy (a test
    /// calling this from inside an AppKit callback) or not booted.
    pub fn with_host<R>(&self, f: impl FnOnce(&mut MacHost) -> R) -> R {
        self.main
            .view
            .test_with_host(f)
            .expect("host free and booted")
    }

    pub fn with_app<R>(&self, f: impl FnOnce(&mut App) -> R) -> R {
        self.with_host(|host| f(&mut host.app))
    }

    /// An active `FakePty` session, laid out by one frame so `cell_point`
    /// works.
    pub fn seed_fake_session(&self) -> (TerminalId, Arc<Mutex<noriba_pty::FakePty>>) {
        let seeded = self.with_app(|app| app.test_seed_fake_session());
        self.render();
        seeded
    }

    pub fn render(&self) {
        self.main.view.render_now();
    }

    /// One short turn (Task 0 Q5): run the default run-loop mode for
    /// 20 ms (GCD main-queue blocks: redraws, scheduled close requests,
    /// tick and power callbacks), then hand every queued `NSEvent` to
    /// `sendEvent:` until the queue is empty, as `-[NSApplication run]`
    /// would.
    pub fn pump(&self) {
        pump_main_queue(&self.main.app);
    }

    /// Pump until `f` holds; panics with `what` after 3 s.
    pub fn pump_until(&self, what: &str, mut f: impl FnMut(&MacHarness) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !f(self) {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            self.pump();
        }
    }

    /// The `PendingInput`s the view dispatched since the last take.
    pub fn take_dispatched(&self) -> Vec<PendingInput> {
        self.main.view.test_take_dispatched()
    }

    /// The `keyDown:` / `performKeyEquivalent:` routing answers since the
    /// last take.
    pub fn take_key_routed(&self) -> Vec<KeyRouted> {
        self.main.view.test_take_key_routed()
    }

    pub fn window_number(&self) -> isize {
        self.main.window.windowNumber()
    }

    /// The primary screen's height (points), for [`events::scroll`].
    pub fn primary_screen_height(&self) -> f64 {
        NSScreen::screens(self.mtm)
            .firstObject()
            .expect("a screen")
            .frame()
            .size
            .height
    }

    /// The view point for physical px `(x, y)` (top-left origin), in window
    /// coordinates (bottom-left origin) — what `locationInWindow` carries.
    pub fn px_to_window_point(&self, x: i32, y: i32) -> NSPoint {
        let scale = self.main.window.backingScaleFactor();
        let view_point = NSPoint::new(f64::from(x) / scale, f64::from(y) / scale);
        let view: &NSView = self.main.view.as_super();
        view.convertPoint_toView(view_point, None)
    }

    /// The centre of grid cell `(col, row)` of the active terminal, in
    /// window coordinates.
    pub fn cell_point(&self, col: u16, row: u16) -> NSPoint {
        let (x, y) = self
            .with_app(|app| app.test_cell_center_px(col, row))
            .expect("a laid-out frame");
        self.px_to_window_point(x, y)
    }

    /// The centre of `id`'s hit rect in the last frame, in window
    /// coordinates.
    pub fn widget_point(&self, id: &WidgetId) -> NSPoint {
        let (l, t, r, b) = self
            .with_app(|app| app.test_widget_rect_px(id))
            .expect("widget in the last frame");
        self.px_to_window_point((l + r) / 2, (t + b) / 2)
    }

    /// Deliver an `NSWindow` notification to the window's delegate by
    /// posting it through the default notification center (Task 0: a
    /// hand-posted notification reaches the delegate).
    pub fn notify_window(&self, name: &NSNotificationName) {
        let object: &AnyObject = &self.main.window;
        // SAFETY: a valid notification name, and the window as its object
        // (what AppKit itself posts).
        unsafe {
            NSNotificationCenter::defaultCenter().postNotificationName_object(name, Some(object))
        };
    }

    /// `applicationShouldTerminate:` asked of `NSApp.delegate()` (never
    /// `terminate:` itself).
    pub fn app_should_terminate(&self) -> NSApplicationTerminateReply {
        let delegate = self.main.app.delegate().expect("delegate");
        // SAFETY: AppDelegate implements `applicationShouldTerminate:` with
        // this signature.
        unsafe { msg_send![&*delegate, applicationShouldTerminate: &*self.main.app] }
    }

    /// `applicationWillTerminate:` sent to `NSApp.delegate()` with the
    /// notification AppKit posts (never `terminate:` itself, which would
    /// exit). Panics when the delegate does not implement it.
    pub fn app_will_terminate(&self) {
        let delegate = self.main.app.delegate().expect("delegate");
        assert!(
            delegate.respondsToSelector(objc2::sel!(applicationWillTerminate:)),
            "the app delegate implements applicationWillTerminate:"
        );
        // SAFETY: a valid notification name and object.
        let note = unsafe {
            NSNotification::notificationWithName_object(
                NSApplicationWillTerminateNotification,
                Some(&*self.main.app),
            )
        };
        // SAFETY: the selector exists (checked above) and takes one
        // NSNotification.
        let () = unsafe { msg_send![&*delegate, applicationWillTerminate: &*note] };
    }

    /// The temp dir [`MacHarness::new`] created (removed on drop); `None`
    /// for a harness booted into a caller's dir.
    pub fn own_dir_path(&self) -> Option<&Path> {
        self._own_dir.as_ref().map(HarnessDir::path)
    }

    /// The attached sheet window at stack `index` (v0.4.20), if any.
    pub fn sheet(&self, index: usize) -> Option<Retained<NSWindow>> {
        let window = self.main.view.window_services_handle()?;
        window.sheet_windows().get(index).cloned()
    }

    /// Pump until exactly `n` sheets exist and the top one is attached.
    pub fn wait_for_sheets(&self, n: usize) {
        self.pump_until(&format!("{n} sheet(s) attached"), |h| {
            let top_attached = match n.checked_sub(1) {
                Some(top) => h.sheet(top).is_some_and(|s| s.sheetParent().is_some()),
                None => true,
            };
            top_attached && h.sheet(n).is_none()
        });
    }

    /// DIP `(x, y)` of the widget tree as a point in the content view
    /// (`ContainerView`, flipped): the same numbers, since the terminal
    /// fills the container from its origin.
    pub fn dip_to_container_point(&self, x: f32, y: f32) -> NSPoint {
        debug_assert_eq!(
            {
                let view: &NSView = self.main.view.as_super();
                let o = view.frame().origin;
                (o.x, o.y)
            },
            (0.0, 0.0),
            "the terminal fills the container from its origin"
        );
        NSPoint::new(f64::from(x), f64::from(y))
    }

    /// The deepest view AppKit's `hitTest:` finds at container point `p`
    /// (converted to the container's superview, which `hitTest:` takes).
    pub fn container_hit_test(&self, p: NSPoint) -> Option<Retained<NSView>> {
        let container: &NSView = self.main.container.as_super();
        // SAFETY: the container is in a window, which keeps its superview
        // (the frame view) alive on the main thread.
        let parent = unsafe { container.superview() };
        let at = match &parent {
            Some(sv) => container.convertPoint_toView(p, Some(sv)),
            None => p,
        };
        container.hitTest(at)
    }

    /// A left click at container point `p`, sent through the window (so
    /// AppKit's own `hitTest:` picks the receiving view).
    pub fn click_at_container_point(&self, p: NSPoint) {
        let container: &NSView = self.main.container.as_super();
        let at = container.convertPoint_toView(p, None);
        let win = self.window_number();
        use objc2_app_kit::{NSEventModifierFlags as F, NSEventType as T};
        self.main
            .window
            .sendEvent(&events::mouse(T::LeftMouseDown, win, at, F::empty(), 1));
        self.main
            .window
            .sendEvent(&events::mouse(T::LeftMouseUp, win, at, F::empty(), 1));
    }

    /// The view as a plain object, for `msg_send!` to selectors.
    pub fn view_object(&self) -> &AnyObject {
        let view: &NSView = self.main.view.as_super();
        view
    }
}

/// How long the launch may take to reach LaunchServices.
const LAUNCH_DEADLINE: Duration = Duration::from_secs(5);

/// Switch to `Accessory`, finish launching, and wait until LaunchServices
/// itself reports the launch finished as an accessory app, before any
/// window exists (spec §9.2 (l)). Measured in Task 5: the app's own
/// `activationPolicy` changes at once, but `NSRunningApplication::
/// currentApplication()` still reports `Prohibited` and not finished
/// launching until the next run-loop turn; a window ordered front before
/// that turn made AppKit receive an `NSApplicationActivatedEventType` and
/// noriba took the foreground. Panics if the condition is not reached in
/// [`LAUNCH_DEADLINE`] rather than risk taking the foreground.
fn finish_launching_in_background(app: &NSApplication) {
    let policy = WindowOpts::test().activation;
    app.setActivationPolicy(policy);
    app.finishLaunching();
    let me = NSRunningApplication::currentApplication();
    let deadline = Instant::now() + LAUNCH_DEADLINE;
    while !(me.isFinishedLaunching() && me.activationPolicy() == policy) {
        assert!(
            Instant::now() < deadline,
            "LaunchServices never reported the accessory launch finished; \
             building a window now could take the foreground"
        );
        pump_main_queue(app);
    }
    // A couple more turns for anything the check-in queued behind it.
    pump_main_queue(app);
    pump_main_queue(app);
}

/// Pays AppKit's one-time cold start (window-server connection, ~4 s on an
/// idle machine, far more under CPU load) before any test's watchdog is
/// armed. Creates nothing a test would not create anyway.
pub fn warm_up_appkit() {
    let mtm = MainThreadMarker::new().expect("main thread");
    let app = NSApplication::sharedApplication(mtm);
    let _ = NSWorkspace::sharedWorkspace().frontmostApplication();
    pump_main_queue(&app);
}

/// Pump the main queue for `settle`, then panic unless noriba is still in
/// the background: not active, no key window, not the frontmost app.
/// `macos_events/main.rs` runs it after every test that returned normally
/// (a panicking test is already a failure and skips it, so it never
/// double-panics); the foreground smoke test runs it with a longer settle.
pub fn assert_still_in_background(settle: Duration) {
    let mtm = MainThreadMarker::new().expect("main thread");
    let app = NSApplication::sharedApplication(mtm);
    let deadline = Instant::now() + settle;
    while Instant::now() < deadline {
        pump_main_queue(&app);
    }
    let me = i32::try_from(std::process::id()).expect("pid fits pid_t");
    let front = NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .map(|a| a.processIdentifier());
    assert!(
        !app.isActive(),
        "focus theft: the test left noriba the active app"
    );
    assert!(
        app.keyWindow().is_none(),
        "focus theft: the test left a key window"
    );
    assert_ne!(
        front,
        Some(me),
        "focus theft: the test process is the frontmost app"
    );
}

/// The other apps' normal-level (layer 0) on-screen windows that lie
/// below window `window_number` in the window server's front-to-back
/// order, as `(owner pid, owner name)`. The harness window must have none
/// (spec §9.2 (y)): leaving Mission Control without picking a window makes
/// the Dock activate the owner of the topmost window, so a test window
/// above the developer's windows hands noriba the foreground.
pub fn other_app_windows_below(window_number: isize) -> Vec<(i32, String)> {
    use objc2_core_graphics::{
        CGWindowListCopyWindowInfo, CGWindowListOption, kCGWindowLayer, kCGWindowOwnerName,
        kCGWindowOwnerPID,
    };
    use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString};
    let me = i32::try_from(std::process::id()).expect("pid fits pid_t");
    let id = u32::try_from(window_number).expect("an on-screen window number");
    let Some(list) = CGWindowListCopyWindowInfo(
        CGWindowListOption::OptionOnScreenBelowWindow | CGWindowListOption::ExcludeDesktopElements,
        id,
    ) else {
        return Vec::new();
    };
    // SAFETY: CFArray / CFDictionary / CFString / CFNumber are toll-free
    // bridged to their Foundation counterparts; the list holds window-info
    // dictionaries keyed by CFString.
    let list: &NSArray<NSDictionary<NSString, objc2::runtime::AnyObject>> =
        unsafe { &*(&*list as *const _ as *const NSArray<_>) };
    let key = |k: &objc2_core_foundation::CFString| -> &NSString {
        // SAFETY: as above (CFString <-> NSString).
        unsafe { &*(k as *const _ as *const NSString) }
    };
    let number = |d: &NSDictionary<NSString, objc2::runtime::AnyObject>, k| {
        d.objectForKey(key(k))
            .and_then(|v| v.downcast::<NSNumber>().ok())
            .map(|n| n.intValue())
    };
    // SAFETY: the keys are valid CFString constants from CoreGraphics.
    let (layer_key, pid_key, name_key) =
        unsafe { (kCGWindowLayer, kCGWindowOwnerPID, kCGWindowOwnerName) };
    list.iter()
        .filter(|d| number(d, layer_key) == Some(0))
        .filter_map(|d| {
            let pid = number(&d, pid_key)?;
            let name = d
                .objectForKey(key(name_key))
                .and_then(|v| v.downcast::<NSString>().ok())
                .map(|s| s.to_string())
                .unwrap_or_default();
            (pid != me).then_some((pid, name))
        })
        .collect()
}

/// [`MacHarness::pump`]'s body, also used by the launch wait.
fn pump_main_queue(app: &NSApplication) {
    // SAFETY: called on the main thread; the default mode is valid.
    unsafe { CFRunLoop::run_in_mode(kCFRunLoopDefaultMode, 0.02, false) };
    let past = NSDate::distantPast();
    loop {
        // SAFETY: main thread; `NSDefaultRunLoopMode` is a valid mode.
        let event = unsafe {
            app.nextEventMatchingMask_untilDate_inMode_dequeue(
                NSEventMask::Any,
                Some(&past),
                NSDefaultRunLoopMode,
                true,
            )
        };
        match event {
            Some(event) => app.sendEvent(&event),
            None => break,
        }
    }
}

impl Default for MacHarness {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for MacHarness {
    fn drop(&mut self) {
        // Order matters (Review Focus 1, ruling P13): disconnect everything
        // that can queue work, drain the main queue while record mode is
        // still on (a queued `terminate:` / bring-forward / bell must be
        // recorded, never performed), and only then restore the process
        // state.
        self.main.view.test_clear_render_callback();
        // v0.4.20 spec §6.4: end the sheets before anything else, so no
        // sheet outlives the harness waiting for the App's (autoreleased)
        // drop.
        if let Some(window) = self.main.view.window_services_handle() {
            // v0.5.0 plan 3: no WKWebView outlives the harness.
            crate::platform::macos::viewer::shutdown(&window);
            // #169: nor any browser page.
            browser::release(&window);
            window.test_end_all_sheets();
        }
        timer::clear_tick_callbacks(self.mtm);
        self.main.window.setDelegate(None);
        self.main.window.orderOut(None);
        self.main.window.close();
        self.main.app.setMainMenu(None);
        self.main.app.setWindowsMenu(None);
        self.main.app.setDelegate(None);
        self.pump();
        // Final review I1: the App can outlive this harness inside the
        // test's autorelease pool; join its save threads now, while the
        // temp dir still exists, so no late debounced save recreates it.
        let _ = self
            .main
            .view
            .test_with_host(|host| host.app.test_shutdown_saves());
        self.main.view.record_dispatch_for_test(false);
        side_effects::record_for_test(false);
        os_state::clear_overrides_for_test();
        reset_quit_confirmed_for_test();
    }
}
