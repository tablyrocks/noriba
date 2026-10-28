//! macOS `Window`: the OS services `App` reaches through
//! `crate::window::Window` (spec §2.6, D16, D17). Method signatures match
//! the Windows `Window` exactly so shared code compiles on both.
//!
//! `Clone` is cheap (one `Arc`) because `App::window()` hands out a clone
//! on every `invalidate()` / clipboard call. Side effects on AppKit are
//! asynchronous (`invalidate` and `post_quit` post to the GCD main queue,
//! spec §2.5 rule 3) so AppKit never re-enters the view while `App` is
//! borrowed — `cancel_ime_composition` is the one synchronous exception.

use std::cell::RefCell;
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use dispatch2::{DispatchQueue, MainThreadBound};
use objc2::MainThreadOnly;
use objc2::rc::{Retained, Weak};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSApplication, NSBeep, NSPasteboard, NSPasteboardTypeString, NSRequestUserAttentionType,
    NSView, NSWindow, NSWorkspace,
};
use objc2_foundation::{MainThreadMarker, NSRect, NSString, NSURL};
use objc2_quartz_core::CAMetalLayer;
use objc2_web_kit::WKWebView;

use noriba_config::settings::WindowGeometry;
use noriba_gallery::primitives::Rect;
use noriba_pty::WakeFn;

use crate::cocoa_geometry::GeometryTracker;
use crate::dirty_region::DirtyRegion;
use crate::platform::frame_cause::{FrameCause, FrameCauseFlags};
use crate::platform::macos::side_effects::{self, SideEffect};

use super::event_loop::{ContainerView, TerminalView};
use super::geometry::{backing_scale_factor, cocoa_frame, physical_size, primary_screen_height};
use super::modal::{HeadlessModals, SheetHost};
use super::os_notify::{HeadlessOsNotify, OsNotifyHost};
use super::redraw::RedrawScheduler;
use super::viewer::{ViewerHost, apply_viewer};

/// Client size reported by [`Window::headless`]; matches the 800×600
/// headless `MetalBackend` the test constructors build.
const HEADLESS_CLIENT_SIZE: (u32, u32) = (800, 600);

/// Set by [`Window::post_quit`] once `App` has decided to quit (workspace
/// flushed; ExitApp confirmed or nothing live). `applicationShouldTerminate:`
/// lets AppKit terminate only when this is set; every other termination
/// request (⌘Q, Dock Quit, logout) is cancelled and re-asked through
/// `App::on_close_request`, the same function as the ✕ button (spec §2-3).
pub static QUIT_CONFIRMED: AtomicBool = AtomicBool::new(false);

/// What `applicationShouldTerminate:` answers (spec §2-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminateReply {
    /// `NSTerminateNow`: `post_quit` already confirmed the quit.
    Now,
    /// `NSTerminateCancel`, then run `App::on_close_request` on a later
    /// main-queue turn.
    CancelAndRequestClose,
}

/// Test-only: undo `post_quit`'s [`QUIT_CONFIRMED`] so the next
/// `applicationShouldTerminate:` test starts from a fresh process state.
#[doc(hidden)]
pub fn reset_quit_confirmed_for_test() {
    QUIT_CONFIRMED.store(false, Ordering::SeqCst);
}

/// Pure decision behind `applicationShouldTerminate:`.
pub fn terminate_reply(quit_confirmed: bool) -> TerminateReply {
    if quit_confirmed {
        TerminateReply::Now
    } else {
        TerminateReply::CancelAndRequestClose
    }
}

/// Whether a cancelled termination's close request must bring noriba
/// forward once `App::on_close_request` has run (final review I1): Dock ▸
/// Quit and logout arrive while noriba is in the background, hidden or
/// minimized, where the ExitApp modal — or the modal that blocked the
/// quit — would go unseen. `modal_open` is `None` while the host is busy
/// (the request is still queued and may yet show ExitApp); a confirmed
/// quit needs nothing.
pub fn close_request_brings_app_forward(modal_open: Option<bool>, quit_confirmed: bool) -> bool {
    !quit_confirmed && modal_open.unwrap_or(true)
}

/// What [`Window::flash_taskbar`] asks the Dock for: one bounce, the
/// Terminal.app / iTerm2 default (v0.5.0-mac.5a spec §2-3). `Critical`
/// would keep bouncing until noriba is activated.
pub const DOCK_ATTENTION_REQUEST: NSRequestUserAttentionType =
    NSRequestUserAttentionType::InformationalRequest;

/// The directory file URL [`Window::open_reports_folder`] hands to
/// `NSWorkspace` (spec §2-4). `None` for a path `NSURL` rejects (empty,
/// interior NUL). Makes no AppKit call, so it is safe on any thread.
pub fn reports_folder_url(dir: &Path) -> Option<Retained<NSURL>> {
    NSURL::from_directory_path(dir)
}

#[derive(Clone)]
pub struct Window {
    inner: Arc<Inner>,
    /// The latest viewer-surface declaration (v0.5.0 stub).
    viewer: Arc<crate::viewer::surface::ViewerSlot>,
    /// v0.5.10: the pending `request_frame_at` deadline (`deadline.rs`).
    deadline: Arc<Mutex<Option<Instant>>>,
    /// #148: why the next frame was asked for (shared with the `WakeFn`).
    frame_cause: Arc<FrameCauseFlags>,
}

pub(super) enum Inner {
    AppKit {
        redraw: RedrawScheduler,
        /// Weak so `App` (owned by the view) does not keep its own view
        /// alive. `MainThreadBound` because `Weak<NSView>` is not `Send`.
        view: MainThreadBound<Weak<NSView>>,
        /// Zoom / full-screen bookkeeping behind [`Window::geometry`]
        /// (spec §3-2), fed by `TerminalView`'s window-delegate callbacks.
        tracker: Mutex<GeometryTracker>,
        /// v0.4.20: the modal sheets attached to this window
        /// (`platform/macos/modal.rs`). Never borrowed across an AppKit call.
        sheets: MainThreadBound<RefCell<SheetHost>>,
        /// v0.5.0 plan 3: the viewer WKWebView (`platform/macos/viewer`).
        /// Never borrowed across an AppKit / WebKit call. Boxed: it holds
        /// the whole last declaration (clippy `large_enum_variant`).
        viewer: MainThreadBound<Box<RefCell<ViewerHost>>>,
        /// v0.5.2: the `UNUserNotificationCenter` state
        /// (`platform/macos/os_notify.rs`). Never borrowed across a UN call.
        /// Boxed for the same reason as `viewer`.
        os_notify: MainThreadBound<Box<RefCell<OsNotifyHost>>>,
        /// #144: the menu bar item and its popup panel (`platform/macos/status_item.rs`).
        status_item: MainThreadBound<Box<RefCell<super::status_item::StatusItemHost>>>,
    },
    Headless {
        clipboard: Mutex<Option<String>>,
        dirty: Mutex<DirtyRegion>,
        /// Test-only: how many times `post_quit` was called.
        quit_requests: AtomicU32,
        /// v0.4.20: the declared modal surfaces (`platform/macos/modal.rs`).
        modals: Mutex<HeadlessModals>,
        /// v0.5.2: recorded OS notification commands and availability.
        os_notify: Mutex<HeadlessOsNotify>,
        /// v0.5.3: recorded `set_dark_chrome` requests.
        dark_chrome: Mutex<Vec<bool>>,
        /// #144: the recorded status item and popup (`platform/macos/status_item.rs`).
        status_item: Mutex<super::status_item::HeadlessStatusItem>,
    },
}

impl Window {
    /// A window backed by `view` (the `TerminalView` hosting `App`).
    /// `redraw` is the scheduler whose render callback drives that view.
    pub fn new(mtm: MainThreadMarker, view: &NSView, redraw: RedrawScheduler) -> Self {
        Self {
            inner: Arc::new(Inner::AppKit {
                redraw,
                view: MainThreadBound::new(Weak::new(view), mtm),
                tracker: Mutex::new(GeometryTracker::default()),
                sheets: MainThreadBound::new(RefCell::new(SheetHost::default()), mtm),
                viewer: MainThreadBound::new(Box::default(), mtm),
                os_notify: MainThreadBound::new(Box::new(RefCell::new(OsNotifyHost::new())), mtm),
                status_item: MainThreadBound::new(Box::default(), mtm),
            }),
            viewer: Arc::default(),
            deadline: Arc::default(),
            frame_cause: Arc::default(),
        }
    }

    /// **Test only — the explicit D17 exception (spec §2.6).** `cargo test`
    /// runs on worker threads where the GCD main queue never drains and no
    /// `MainThreadMarker` exists, so this window makes no AppKit call at
    /// all: it is always active, `invalidate` / `invalidate_body_rect` only
    /// record the dirt (taken by `get_update_rect`, so App-level tests see
    /// the same full / partial decisions as AppKit), `make_wake_fn` is a
    /// no-op, and the clipboard is process memory shared by clones.
    pub fn headless() -> Self {
        Self {
            inner: Arc::new(Inner::Headless {
                clipboard: Mutex::new(None),
                dirty: Mutex::new(DirtyRegion::Clean),
                quit_requests: AtomicU32::new(0),
                modals: Mutex::new(HeadlessModals::default()),
                os_notify: Mutex::default(),
                dark_chrome: Mutex::default(),
                status_item: Mutex::default(),
            }),
            viewer: Arc::default(),
            deadline: Arc::default(),
            frame_cause: Arc::default(),
        }
    }

    /// Enable the viewer WKWebView for this window (v0.5.0 plan 3): it is
    /// created on the first visible declaration. No-op headless.
    pub fn enable_viewer(&self) {
        self.with_viewer_host(|h| h.enabled = true);
    }

    /// Declare the viewer page for this frame (`None`: no viewer). The
    /// declaration is remembered; when it changed, one `apply_viewer` turn
    /// is queued on the main queue (at most one at a time), so the
    /// WKWebView is never created / moved while `App` is borrowed.
    pub fn set_viewer_surface(&self, spec: Option<crate::viewer::surface::ViewerSurfaceSpec>) {
        self.viewer.set(spec.clone());
        let queue = self
            .with_viewer_host(|h| {
                // This declaration was made after the App saw any focus
                // the page reported: a turn may now act on `focus: false`.
                let settled = h.settle_focus();
                if h.declared == spec && !settled {
                    return false;
                }
                h.declared = spec;
                h.enabled && !std::mem::replace(&mut h.queued, true)
            })
            .unwrap_or(false);
        if queue {
            self.queue_apply_viewer();
        }
    }

    /// Queue one `apply_viewer` turn (the caller marked it queued).
    pub(super) fn queue_apply_viewer(&self) {
        let window = self.clone();
        DispatchQueue::main().exec_async(move || window.apply_viewer());
    }

    /// The page reported `ready` (its `NoribaPageDelegate`, before the
    /// message reaches the App): push everything again on the next turn.
    pub(crate) fn viewer_page_ready_from_platform(&self) {
        let queue = self
            .with_viewer_host(|h| {
                if h.failed.is_some() {
                    return false;
                }
                if let Some(p) = h.page.as_mut() {
                    p.ready = true;
                    p.sync.reset();
                }
                h.wants_turn()
            })
            .unwrap_or(false);
        if queue {
            self.queue_apply_viewer();
        }
    }

    /// The page was given up on (or never created): what it still posts
    /// is dropped.
    pub(crate) fn viewer_failed(&self) -> bool {
        self.with_viewer_host(|h| h.failed.is_some())
            .unwrap_or(false)
    }

    /// The page gained or lost real focus by itself (its
    /// `becomeFirstResponder` / `resignFirstResponder`), recorded so the
    /// next `apply_viewer` turn knows the real focus. Skipped (with a debug
    /// line) if the host is somehow borrowed: AppKit can call the page's
    /// responder methods from inside other AppKit calls.
    pub(crate) fn viewer_page_focus_reported(&self, focused: bool) {
        let Inner::AppKit { viewer, .. } = &*self.inner else {
            return;
        };
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        match viewer.get(mtm).try_borrow_mut() {
            Ok(mut h) => h.focus_reported(focused),
            Err(_) => tracing::debug!(focused, "viewer host busy; page focus not recorded"),
        }
    }

    /// `webViewWebContentProcessDidTerminate:` (spec §7.4): reload once,
    /// then give up (`viewer::process_terminated`).
    pub(crate) fn viewer_process_terminated(&self) {
        super::viewer::process_terminated(self);
    }

    /// `windowDidMiniaturize:` (`true`) / `windowDidDeminiaturize:`: the
    /// page is hidden while minimized. The App renders nothing then (Gate
    /// 1), so no declaration would hide it: a turn is queued here.
    pub fn set_viewer_minimized(&self, minimized: bool) {
        let queue = self
            .with_viewer_host(|h| {
                std::mem::replace(&mut h.minimized, minimized) != minimized && h.wants_turn()
            })
            .unwrap_or(false);
        if queue {
            self.queue_apply_viewer();
        }
    }

    /// The shell is (re)loading: push nothing until it is `ready` again.
    pub(crate) fn viewer_page_unloaded(&self) {
        self.with_viewer_host(|h| {
            if let Some(p) = h.page.as_mut() {
                p.ready = false;
                p.sync.reset();
            }
        });
    }

    /// The queued turn behind `set_viewer_surface`: the terminal view's
    /// superview is the `ContainerView` the page lives in.
    fn apply_viewer(&self) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let Inner::AppKit { viewer, .. } = &*self.inner else {
            return;
        };
        let host: &RefCell<ViewerHost> = viewer.get(mtm);
        let terminal = self.terminal_view();
        let container = terminal
            .as_ref()
            // SAFETY: AppKit does not retain a superview for its subview;
            // the terminal's superview is the window's content view (the
            // `ContainerView`), which the window and `MainWindow` keep
            // alive, and it is retained here before any other call.
            .and_then(|t| unsafe { t.superview() })
            .and_then(|v| v.downcast::<ContainerView>().ok());
        match (terminal, container) {
            (Some(terminal), Some(container)) => apply_viewer(host, &container, &terminal),
            _ => host.borrow_mut().queued = false,
        }
    }

    /// Run `f` on the viewer host (`None` headless or off the main
    /// thread). The borrow ends when `f` returns: never call AppKit in it.
    pub(super) fn with_viewer_host<R>(&self, f: impl FnOnce(&mut ViewerHost) -> R) -> Option<R> {
        let Inner::AppKit { viewer, .. } = &*self.inner else {
            return None;
        };
        let mtm = MainThreadMarker::new()?;
        Some(f(&mut viewer.get(mtm).borrow_mut()))
    }

    /// Whether `point_dip` (the container's flipped points) is over the
    /// viewer page: a page exists, the declaration is visible and the point
    /// is inside its body. Reads only the remembered declaration.
    pub fn viewer_body_contains(&self, (x, y): (f64, f64)) -> bool {
        self.with_viewer_host(|h| {
            if h.page.is_none() || !h.shows_page() {
                return false;
            }
            let Some(spec) = h.declared.as_ref() else {
                return false;
            };
            let r = spec.body_rect_dip;
            let (left, top) = (f64::from(r.x), f64::from(r.y));
            x >= left && x < left + f64::from(r.width) && y >= top && y < top + f64::from(r.height)
        })
        .unwrap_or(false)
    }

    /// The toast overlay's layer (spec §4.7), once the page and the
    /// overlay with it exist. Read from the host, never from AppKit, so the
    /// App may ask while it is borrowed.
    pub fn viewer_overlay_layer(&self) -> Option<Retained<CAMetalLayer>> {
        self.with_viewer_host(|h| h.page.as_ref().map(|p| p.overlay_layer.clone()))
            .flatten()
    }

    /// The toast rects (DIP) the last frame drew on the overlay: the only
    /// places the overlay takes the pointer. Touches only the overlay's own
    /// state (no AppKit call), so the App sets it while rendering.
    pub fn set_overlay_hit_rects(&self, rects: impl Iterator<Item = Rect>) {
        let overlay = self
            .with_viewer_host(|h| h.page.as_ref().map(|p| p.overlay.clone()))
            .flatten();
        if let Some(overlay) = overlay {
            overlay.set_hit_rects(rects.collect());
        }
    }

    /// Whether `point_dip` (the container's flipped points) is inside a
    /// toast rect of the overlay.
    pub fn overlay_hit_contains(&self, (x, y): (f64, f64)) -> bool {
        self.with_viewer_host(|h| h.page.as_ref().map(|p| p.overlay.clone()))
            .flatten()
            .is_some_and(|o| o.contains(x, y))
    }

    /// Test-only: the viewer WKWebView, once created.
    #[doc(hidden)]
    pub fn test_viewer_page(&self) -> Option<Retained<WKWebView>> {
        self.with_viewer_host(|h| h.page.as_ref().map(|p| p.web_view()))
            .flatten()
    }

    /// Test-only: the page's frame in the container, read from AppKit.
    #[doc(hidden)]
    pub fn test_viewer_frame(&self) -> Option<NSRect> {
        self.test_viewer_page().map(|w| w.frame())
    }

    /// Test-only: whether the page is hidden, read from AppKit.
    #[doc(hidden)]
    pub fn test_viewer_hidden(&self) -> Option<bool> {
        self.test_viewer_page().map(|w| w.isHidden())
    }

    /// The page is ready: forget the last pushed document so the next
    /// declaration resends it.
    pub fn reset_viewer_pushed(&self) {
        self.viewer.reset_pushed();
        // The declaration may not change again: queue a turn that resends.
        let queue = self
            .with_viewer_host(|h| {
                if let Some(p) = h.page.as_mut() {
                    p.sync.reset();
                }
                h.wants_turn()
            })
            .unwrap_or(false);
        if queue {
            self.queue_apply_viewer();
        }
    }

    /// Test-only: make the next page creation fail (spec §7.4).
    #[doc(hidden)]
    pub fn test_fail_next_viewer(&self) {
        self.with_viewer_host(|h| h.fail_next = true);
    }

    /// Test-only: what `webViewWebContentProcessDidTerminate:` does, without
    /// a real termination.
    #[doc(hidden)]
    pub fn test_viewer_process_terminated(&self) {
        self.viewer_process_terminated();
    }

    /// Test-only: the page reported `ready` and has not reloaded since.
    #[doc(hidden)]
    pub fn test_viewer_page_ready(&self) -> bool {
        self.with_viewer_host(|h| h.page.as_ref().is_some_and(|p| p.ready))
            .unwrap_or(false)
    }

    /// Test-only: start evaluating `js` in the page (`evaluateJavaScript`);
    /// [`Self::test_viewer_eval_result`] gives its result as JSON.
    #[doc(hidden)]
    pub fn test_viewer_eval(&self, js: &str) -> u64 {
        super::viewer::test_eval(self, js)
    }

    /// Test-only: the JSON result of `test_viewer_eval` `id` once WebKit
    /// answered (`undefined` for no value, `error: ..` when it threw).
    #[doc(hidden)]
    pub fn test_viewer_eval_result(&self, id: u64) -> Option<String> {
        super::viewer::test_eval_result(self, id)
    }

    /// Test-only: delay every background image read of the viewer scheme.
    #[doc(hidden)]
    pub fn test_set_doc_asset_delay(&self, delay: std::time::Duration) {
        super::viewer::scheme::set_test_read_delay(delay);
    }

    /// Test-only: image reads (process-wide) whose task WebKit had stopped
    /// by the time they came back, so they were dropped unanswered.
    #[doc(hidden)]
    pub fn test_viewer_dropped_asset_answers(&self) -> u64 {
        super::viewer::scheme::test_dropped_answers()
    }

    /// Test-only: the last declared viewer surface.
    #[doc(hidden)]
    pub fn test_viewer_surface(&self) -> Option<crate::viewer::surface::ViewerSurfaceSpec> {
        self.viewer.last()
    }

    /// Test-only: which (terminal, doc version) was last pushed.
    #[doc(hidden)]
    pub fn test_viewer_pushed(&self) -> Option<(crate::state::ids::TerminalId, u64)> {
        self.viewer.pushed()
    }

    /// The window's backing (AppKit view or headless test state), for the
    /// sibling modules that extend `Window` (`modal.rs`).
    pub(super) fn inner(&self) -> &Inner {
        &self.inner
    }

    /// The live view, or `None` for a headless window, a torn-down view,
    /// or a call off the main thread (logged: every `App` path runs on it).
    fn view(&self) -> Option<Retained<NSView>> {
        let Inner::AppKit { view, .. } = &*self.inner else {
            return None;
        };
        let Some(mtm) = MainThreadMarker::new() else {
            tracing::error!("macOS Window used off the main thread");
            return None;
        };
        view.get(mtm).load()
    }

    /// The `TerminalView` hosting `App` (the stored view, downcast).
    pub(crate) fn terminal_view(&self) -> Option<Retained<TerminalView>> {
        self.view()?.downcast::<TerminalView>().ok()
    }

    /// Dark (`true`) or light window appearance (spec §6.3).
    pub fn set_dark_chrome(&self, dark: bool) {
        match &*self.inner {
            Inner::Headless { dark_chrome, .. } => dark_chrome.lock().unwrap().push(dark),
            // Applied on its own main-queue turn: `setAppearance:` re-enters
            // AppKit and must never run while `App` is borrowed.
            Inner::AppKit { .. } => {
                let window = self.clone();
                DispatchQueue::main().exec_async(move || {
                    if side_effects::note(SideEffect::Appearance { dark }) {
                        return;
                    }
                    let Some(view) = window.terminal_view() else {
                        return;
                    };
                    if let Some(ns_window) = view.window() {
                        set_ns_appearance(&ns_window, dark);
                    }
                });
            }
        }
    }

    #[doc(hidden)]
    pub fn test_dark_chrome_requests(&self) -> Vec<bool> {
        match &*self.inner {
            Inner::Headless { dark_chrome, .. } => {
                std::mem::take(&mut *dark_chrome.lock().unwrap())
            }
            Inner::AppKit { .. } => Vec::new(),
        }
    }

    pub fn os_notify_availability(&self) -> crate::os_notify::OsNotifyAvailability {
        match &*self.inner {
            Inner::Headless { os_notify, .. } => os_notify
                .lock()
                .unwrap()
                .availability
                .unwrap_or(crate::os_notify::OsNotifyAvailability::Available),
            Inner::AppKit { .. } => crate::platform::macos::os_notify::availability(self),
        }
    }

    pub fn apply_os_notifications(&self, cmds: Vec<crate::os_notify::OsNotifyCommand>) {
        match &*self.inner {
            Inner::Headless { os_notify, .. } => os_notify.lock().unwrap().commands.extend(cmds),
            Inner::AppKit { .. } => crate::platform::macos::os_notify::queue(self, cmds),
        }
    }

    /// Bring noriba forward on its own main-queue turn: `bring_app_forward`
    /// re-enters AppKit and must never run while `App` is borrowed.
    pub fn bring_to_front(&self) {
        match &*self.inner {
            Inner::Headless { os_notify, .. } => os_notify.lock().unwrap().bring_to_front += 1,
            Inner::AppKit { .. } => {
                let window = self.clone();
                DispatchQueue::main().exec_async(move || {
                    if let Some(view) = window.terminal_view() {
                        crate::platform::macos::event_loop::bring_app_forward_for(&view);
                    }
                });
            }
        }
    }

    #[doc(hidden)]
    pub fn test_os_notify_commands(&self) -> Vec<crate::os_notify::OsNotifyCommand> {
        match &*self.inner {
            Inner::Headless { os_notify, .. } => {
                std::mem::take(&mut os_notify.lock().unwrap().commands)
            }
            Inner::AppKit { .. } => Vec::new(),
        }
    }

    #[doc(hidden)]
    pub fn test_set_os_notify_availability(&self, a: crate::os_notify::OsNotifyAvailability) {
        if let Inner::Headless { os_notify, .. } = &*self.inner {
            os_notify.lock().unwrap().availability = Some(a);
        }
    }

    #[doc(hidden)]
    pub fn test_bring_to_front_requests(&self) -> u32 {
        match &*self.inner {
            Inner::Headless { os_notify, .. } => os_notify.lock().unwrap().bring_to_front,
            Inner::AppKit { .. } => 0,
        }
    }

    /// The system alert sound (`NSBeep`, the Windows `MessageBeep(MB_OK)`
    /// counterpart). No-op headless.
    pub fn play_bell_sound(&self) {
        if let Inner::Headless { .. } = &*self.inner {
            return;
        }
        if side_effects::note(SideEffect::Beep) {
            return;
        }
        NSBeep();
    }

    /// Bounce the Dock icon once ([`DOCK_ATTENTION_REQUEST`]), the
    /// counterpart of Windows' `FlashWindowEx`. The shared callers only
    /// ask while noriba is not the key window, and AppKit itself ignores
    /// the request while the app is active. No-op headless.
    pub fn flash_taskbar(&self) {
        if let Inner::Headless { .. } = &*self.inner {
            return;
        }
        if side_effects::note(SideEffect::RequestAttention(DOCK_ATTENTION_REQUEST)) {
            return;
        }
        let Some(mtm) = MainThreadMarker::new() else {
            tracing::error!("flash_taskbar called off the main thread");
            return;
        };
        // The returned request id is only needed to cancel a Critical
        // request; an Informational bounce ends by itself.
        let _request =
            NSApplication::sharedApplication(mtm).requestUserAttention(DOCK_ATTENTION_REQUEST);
    }

    /// Whether the window or one of its modal sheets is the key window
    /// (D10: key, not main, matches keyboard-focus semantics; v0.4.20 spec
    /// §3.4).
    pub fn is_window_active(&self) -> bool {
        match &*self.inner {
            Inner::Headless { .. } => true,
            Inner::AppKit { .. } => self.key_window_is_ours(),
        }
    }

    /// Queue one coalesced full render on the main queue (D11). Headless
    /// windows only record the dirt.
    pub fn invalidate(&self) {
        self.frame_cause.note_explicit();
        match &*self.inner {
            Inner::AppKit { redraw, .. } => redraw.request(),
            Inner::Headless { dirty, .. } => record(dirty, DirtyRegion::Full),
        }
    }

    /// #148: mark the next frame explicit without queueing a redraw, for a
    /// caller that renders synchronously right after (resize, DPI change).
    pub fn note_explicit_frame(&self) {
        self.frame_cause.note_explicit();
    }

    /// Ask for one more frame after the current render (v0.5.10). The same
    /// as `invalidate`: `RedrawScheduler` takes a request made during render.
    pub fn request_frame_after_render(&self) {
        self.invalidate();
    }

    /// Ask for a full frame at `at` (v0.5.10), through a delayed main-queue
    /// block. Coalesced: a pending earlier deadline covers it. Headless
    /// windows record the dirt at once.
    pub fn request_frame_at(&self, at: Instant) {
        if !super::deadline::claim(&self.deadline, at, Instant::now()) {
            return;
        }
        match &*self.inner {
            Inner::AppKit { redraw, .. } => super::deadline::redraw_at(redraw.requester(), at),
            Inner::Headless { dirty, .. } => record(dirty, DirtyRegion::Full),
        }
    }

    /// Queue a render that only needs `rect_dip` (v0.5.0-mac.5b spec §2-4).
    pub fn invalidate_body_rect(&self, rect_dip: Rect, _dpi: f32) {
        self.frame_cause.note_explicit();
        match &*self.inner {
            Inner::AppKit { redraw, .. } => redraw.request_partial(rect_dip),
            Inner::Headless { dirty, .. } => record(dirty, DirtyRegion::Partial(rect_dip)),
        }
    }

    /// The partial rect the render about to run may limit itself to, or
    /// `None` for a full frame. **Takes** the recorded dirt, so call it
    /// exactly once per render (`App::render` does). A render nobody
    /// requested (e.g. `render_now` from a resize) finds `Clean` and is
    /// full.
    pub fn get_update_rect(&self, _dpi: f32) -> Option<Rect> {
        let taken = match &*self.inner {
            Inner::AppKit { redraw, .. } => redraw.take_dirty(),
            Inner::Headless { dirty, .. } => {
                std::mem::take(&mut *dirty.lock().unwrap_or_else(PoisonError::into_inner))
            }
        };
        taken.partial_rect()
    }

    /// Whether `invalidate_body_rect` can produce a partial frame: true on
    /// macOS (Metal partial frames, spec §1), false on Windows.
    pub fn supports_partial_redraw(&self) -> bool {
        true
    }

    /// Discard the in-flight marked text. Runs synchronously while `App`
    /// is borrowed (spec §2.5 rule 3 exception); AppKit may re-enter the
    /// view's `unmarkText` / query methods, which must not borrow the host.
    pub fn cancel_ime_composition(&self) {
        // v0.4.20 spec §4.2: while a sheet is attached the IME composes in
        // the top sheet's `ModalView`. The view is cloned out first, so no
        // sheet-host borrow is held across `discardMarkedText`.
        let view: Option<Retained<NSView>> = match self.top_sheet_view() {
            Some(sheet) => Some(Retained::into_super(sheet)),
            None => self.view(),
        };
        if let Some(context) = view.and_then(|v| v.inputContext()) {
            context.discardMarkedText();
        }
    }

    /// Intentional no-op: macOS pulls the candidate-window position via
    /// `firstRectForCharacterRange:actualRange:` instead of being pushed it.
    pub fn position_ime_window(&self, _anchor: (i32, i32), _exclude: (i32, i32, i32, i32)) {}

    /// `NSApp.terminate(nil)`, posted asynchronously so AppKit's
    /// termination callbacks never run while `App` is borrowed. Sets
    /// [`QUIT_CONFIRMED`] first so `applicationShouldTerminate:` answers
    /// `NSTerminateNow` for this request instead of re-asking `App`.
    /// Headless windows have no application to terminate and leave the
    /// flag alone.
    pub fn post_quit(&self) {
        if let Inner::Headless { quit_requests, .. } = &*self.inner {
            quit_requests.fetch_add(1, Ordering::SeqCst);
            return;
        }
        QUIT_CONFIRMED.store(true, Ordering::SeqCst);
        if side_effects::note(SideEffect::Terminate) {
            return;
        }
        DispatchQueue::main().exec_async(|| {
            let Some(mtm) = MainThreadMarker::new() else {
                tracing::error!("post_quit block ran off the main thread");
                return;
            };
            NSApplication::sharedApplication(mtm).terminate(None);
        });
    }

    /// Test-only: how many times `post_quit` was called on this headless
    /// window (zero for a real window).
    #[doc(hidden)]
    pub fn test_quit_requests(&self) -> u32 {
        match &*self.inner {
            Inner::Headless { quit_requests, .. } => quit_requests.load(Ordering::SeqCst),
            Inner::AppKit { .. } => 0,
        }
    }

    /// Whether this is a headless (test) window: no AppKit calls.
    pub(super) fn is_headless(&self) -> bool {
        matches!(&*self.inner, Inner::Headless { .. })
    }

    /// Open the crash-reports folder in Finder (`NSWorkspace openURL:`
    /// with a directory file URL), the counterpart of Windows'
    /// `ShellExecuteW("open", dir)`. Best effort: a failure is only
    /// logged, as on Windows. No-op headless.
    pub fn open_reports_folder(&self, dir: &Path) {
        if let Inner::Headless { .. } = &*self.inner {
            return;
        }
        if side_effects::note(SideEffect::OpenFolder(dir.to_path_buf())) {
            return;
        }
        let Some(url) = reports_folder_url(dir) else {
            tracing::warn!(path = %dir.display(), "crash reports folder is not a valid file URL");
            return;
        };
        if !NSWorkspace::sharedWorkspace().openURL(&url) {
            tracing::warn!(path = %dir.display(), "NSWorkspace failed to open the crash reports folder");
        }
    }

    /// Open `url` (an `http(s)` link from the viewer page) in the default
    /// browser through `NSWorkspace`. Best effort; a headless window only
    /// records it (when a test turned record mode on).
    pub fn open_url(&self, url: &str) {
        let Some(url) = crate::viewer::url::validate_web_url(url) else {
            tracing::warn!(%url, "refused to open a URL that is not plain http(s)");
            return;
        };
        let url = url.as_str();
        // Record first so a headless test window can observe the call.
        if side_effects::note(SideEffect::OpenUrl(url.to_string())) {
            return;
        }
        if let Inner::Headless { .. } = &*self.inner {
            return;
        }
        let Some(ns_url) = NSURL::URLWithString(&NSString::from_str(url)) else {
            tracing::warn!(%url, "not a valid URL");
            return;
        };
        let scheme_ok = ns_url.scheme().is_some_and(|s| {
            matches!(
                s.to_string().to_ascii_lowercase().as_str(),
                "http" | "https"
            )
        });
        if !scheme_ok {
            tracing::warn!(%url, "NSURL scheme is not http(s)");
            return;
        }
        if !NSWorkspace::sharedWorkspace().openURL(&ns_url) {
            tracing::warn!(%url, "NSWorkspace failed to open the URL");
        }
    }

    /// Test-only: the URLs `open_url` was asked to open. A headless window
    /// returns nothing; with record mode on, the recorded `OpenUrl`s are
    /// returned (and drained along with the other effects: the caller owns
    /// the recorder).
    #[doc(hidden)]
    pub fn test_opened_urls(&self) -> Vec<String> {
        side_effects::take_for_test()
            .into_iter()
            .filter_map(|e| match e {
                SideEffect::OpenUrl(u) => Some(u),
                _ => None,
            })
            .collect()
    }

    /// Write `text` to the general pasteboard as `NSPasteboardTypeString`.
    /// Returns whether the write succeeded.
    pub fn write_clipboard_text(&self, text: &str) -> bool {
        if let Inner::Headless { clipboard, .. } = &*self.inner {
            *clipboard.lock().unwrap_or_else(PoisonError::into_inner) = Some(text.to_owned());
            return true;
        }
        if side_effects::recording() {
            side_effects::memory_clipboard_write(text);
            return true;
        }
        let pasteboard = NSPasteboard::generalPasteboard();
        pasteboard.clearContents();
        // SAFETY: `NSPasteboardTypeString` is an immutable AppKit constant
        // that is initialised before any Rust code runs.
        let ty = unsafe { NSPasteboardTypeString };
        pasteboard.setString_forType(&NSString::from_str(text), ty)
    }

    /// Read the general pasteboard's `NSPasteboardTypeString`, if any.
    pub fn read_clipboard_text(&self) -> Option<String> {
        if let Inner::Headless { clipboard, .. } = &*self.inner {
            return clipboard
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
        }
        if side_effects::recording() {
            return side_effects::memory_clipboard_read();
        }
        // SAFETY: see `write_clipboard_text`.
        let ty = unsafe { NSPasteboardTypeString };
        NSPasteboard::generalPasteboard()
            .stringForType(ty)
            .map(|s| s.to_string())
    }

    /// The `[window]` snapshot `App::mark_settings_dirty` persists (spec
    /// §3-2): Cocoa points, top-left origin at the primary screen;
    /// `isZoomed` → `Maximized` with the pre-zoom frame; native full
    /// screen reports the geometry it was entered from. Only AppKit
    /// getters run here (nothing re-enters the view), so it is safe while
    /// `App` is borrowed. `None` headless or without a window / screen —
    /// `mark_settings_dirty` then keeps the loaded value.
    pub fn geometry(&self) -> Option<WindowGeometry> {
        let tracker = self.tracker()?;
        let (window, primary_height) = self.ns_window_and_primary_height()?;
        let frame = cocoa_frame(window.frame());
        let zoomed = window.isZoomed();
        let tracker = tracker.lock().unwrap_or_else(PoisonError::into_inner);
        Some(tracker.geometry(frame, zoomed, primary_height))
    }

    /// `windowShouldZoom:toFrame:`: record the frame a zoom starts from.
    pub fn note_will_zoom(&self) {
        let Some(tracker) = self.tracker() else {
            return;
        };
        let Some((window, _)) = self.ns_window_and_primary_height() else {
            return;
        };
        let frame = cocoa_frame(window.frame());
        let zoomed = window.isZoomed();
        tracker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .will_zoom(frame, zoomed);
    }

    /// `windowWillEnterFullScreen:`: freeze the pre-full-screen geometry.
    pub fn note_will_enter_full_screen(&self) {
        let Some(tracker) = self.tracker() else {
            return;
        };
        let Some((window, primary_height)) = self.ns_window_and_primary_height() else {
            return;
        };
        let frame = cocoa_frame(window.frame());
        let zoomed = window.isZoomed();
        tracker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .will_enter_full_screen(frame, zoomed, primary_height);
    }

    /// `windowDidExitFullScreen:` / `windowDidFailToEnterFullScreen:`.
    pub fn note_did_exit_full_screen(&self) {
        if let Some(tracker) = self.tracker() {
            tracker
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .did_exit_full_screen();
        }
    }

    fn tracker(&self) -> Option<&Mutex<GeometryTracker>> {
        match &*self.inner {
            Inner::AppKit { tracker, .. } => Some(tracker),
            Inner::Headless { .. } => None,
        }
    }

    /// The live `NSWindow` plus the primary screen height every
    /// conversion needs.
    fn ns_window_and_primary_height(&self) -> Option<(Retained<NSWindow>, f64)> {
        let view = self.view()?;
        let window = view.window()?;
        let primary_height = primary_screen_height(view.mtm())?;
        Some((window, primary_height))
    }

    /// The view's bounds in physical pixels (bounds × backing scale).
    /// Falls back to `(1, 1)` if the view is gone, like Windows does when
    /// `GetClientRect` fails.
    pub fn client_size(&self) -> (u32, u32) {
        match &*self.inner {
            Inner::Headless { .. } => HEADLESS_CLIENT_SIZE,
            Inner::AppKit { .. } => match self.view() {
                Some(view) => {
                    let size = view.bounds().size;
                    physical_size(size.width, size.height, backing_scale_factor(&view))
                }
                None => (1, 1),
            },
        }
    }

    /// A [`WakeFn`] that queues a coalesced render from any thread. It
    /// holds only a weak requester, so a PTY reader thread outliving the
    /// view never drops main-thread state.
    pub fn make_wake_fn(&self) -> WakeFn {
        let flags = Arc::clone(&self.frame_cause);
        match &*self.inner {
            Inner::AppKit { redraw, .. } => {
                let requester = redraw.requester();
                Arc::new(move || {
                    flags.note_wake();
                    requester.request()
                })
            }
            Inner::Headless { .. } => Arc::new(move || flags.note_wake()),
        }
    }

    /// #148: read and clear why the frame being rendered was asked for.
    pub fn take_frame_cause(&self) -> FrameCause {
        self.frame_cause.take()
    }

    /// #148: call at every exit of a render. A no-op here: `RedrawScheduler`
    /// keeps a request made during render, so no mark needs forgetting.
    pub fn end_render(&self) {}

    /// Test seam: record a wake as the `WakeFn` would, without requesting.
    #[doc(hidden)]
    pub fn test_note_wake(&self) {
        self.frame_cause.note_wake();
    }
}

impl fmt::Debug for Window {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match &*self.inner {
            Inner::AppKit { .. } => "AppKit",
            Inner::Headless { .. } => "Headless",
        };
        f.debug_struct("Window").field("kind", &kind).finish()
    }
}

fn record(dirty: &Mutex<DirtyRegion>, region: DirtyRegion) {
    let mut d = dirty.lock().unwrap_or_else(PoisonError::into_inner);
    *d = d.merge(region);
}

/// Give `window` the dark (`true`) or light Aqua appearance. Callers hold no
/// `App` borrow: the product's boot path calls it directly before the window
/// is ordered on screen, `Window::set_dark_chrome` on its own main-queue turn.
pub(crate) fn set_ns_appearance(window: &NSWindow, dark: bool) {
    // SAFETY: both names are immutable AppKit string constants.
    let name = unsafe {
        if dark {
            NSAppearanceNameDarkAqua
        } else {
            NSAppearanceNameAqua
        }
    };
    window.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
}
