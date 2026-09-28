//! NSApplication / NSWindow / `TerminalView` event loop hosting the shared
//! multi-terminal `App` (v0.5.0-mac.3, spec §2.5 / §4.5 / §4.6 / §4.7).
//!
//! Implementation contract (mac.0 spikes 01/02):
//! - Use `NSView` + `CAMetalLayer`, not `MTKView`.
//! - Call `setLayer:` BEFORE `setWantsLayer:YES` (layer-hosting view);
//!   overriding `+layerClass` does not work in objc2 0.6.4 (fix f5a11d2).
//! - `define_class!` ivars live in a separate struct (`#[ivars = X]`),
//!   accessed via `self.ivars()`.
//!
//! Host borrow discipline (spec §2.5):
//! 1. `TerminalViewIvars::host` is borrowed for exactly one `App` /
//!    `InputRouter` call and released before any AppKit call that can
//!    re-enter the view.
//! 2. Every host-mutating event goes through [`PendingInput`]: it is
//!    queued, then drained while the host is free. An event that arrives
//!    while the host is borrowed (AppKit re-entrancy) stays queued and is
//!    drained by the outer frame once it releases — it is never dropped.
//! 3. `App`-side effects on AppKit (`Window::invalidate` / `post_quit`)
//!    are asynchronous, so they never re-enter the view mid-borrow.
//!
//! Rendering has a single entry point, [`TerminalView::render_now`], driven
//! by the coalesced [`RedrawScheduler`] (D11); `drawRect:` is only a
//! fallback, since a layer-hosting view never gets it from
//! `setNeedsDisplay`.

use std::cell::{RefCell, RefMut};
use std::collections::VecDeque;
use std::sync::Once;
use std::time::Duration;

use objc2::rc::{Retained, Weak};
use objc2::runtime::ProtocolObject;
use objc2::{ClassType, DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSAutoresizingMaskOptions,
    NSBackingStoreType, NSCursor, NSEvent, NSEventModifierFlags, NSView, NSWindow,
    NSWindowDelegate, NSWindowStyleMask,
};
use objc2_foundation::{
    MainThreadMarker, NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize,
    ns_string,
};
use objc2_quartz_core::CAMetalLayer;

use noriba_config::Config;
use noriba_config::settings::SettingsState;
use noriba_render::RenderBackend;
use noriba_render::metal::MetalBackend;

use crate::app::{App, CursorShape, InputHost, InputRouter};
use crate::cli::Cli;
use crate::crash::PreviousCrash;
use crate::state::shell_choice::ShellChoice;

use super::geometry::{backing_scale_factor, physical_size};
use super::input::ns_modifiers_to_mods;
use super::redraw::RedrawScheduler;
use super::timer::{arm_sync_watchdog, cancel_sync_watchdog, start_tick_threads};
use super::window::Window;

/// Initial content size (DIP) of the main window.
const INITIAL_CONTENT_SIZE: (f64, f64) = (1024.0, 640.0);

/// Double-click drift tolerance in DIP. AppKit exposes no system metric
/// for it; 4 DIP matches the Windows default (`SM_CXDOUBLECLK` = 4 px at
/// 96 DPI).
const DOUBLE_CLICK_SLOP_DIP: f64 = 4.0;

/// Fallback when `NSEvent.doubleClickInterval` reports a non-positive or
/// non-finite value (Windows' default `GetDoubleClickTime`).
const FALLBACK_DOUBLE_CLICK_INTERVAL: Duration = Duration::from_millis(500);

/// A host-mutating event, applied with the host borrowed (borrow rule 2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PendingInput {
    /// The view's frame changed; the new physical size is read from
    /// `Window::client_size` when applied, so a stale queued resize never
    /// applies an outdated size.
    Resize,
    /// The backing scale factor changed to the carried value (D15).
    BackingChanged(f64),
    /// `windowDidBecomeKey:` (`true`) / `windowDidResignKey:` (D10).
    Focus(bool),
    /// `windowDidMiniaturize:` (`true`) / `windowDidDeminiaturize:`.
    Minimized(bool),
    /// `windowShouldClose:` — the ✕ button.
    CloseRequest,
    AnimTick,
    BlinkTick,
}

/// Apply queued items one at a time. `acquire` borrows the host (or
/// returns `None` while it is busy, leaving the queue intact for the
/// outer frame); the queue itself is borrowed only for each `pop_front`,
/// so `apply` may push new items, which this same call then drains.
pub(crate) fn drain_pending<T, G>(
    queue: &RefCell<VecDeque<T>>,
    mut acquire: impl FnMut() -> Option<G>,
    mut apply: impl FnMut(&mut G, T),
) {
    loop {
        let Some(mut guard) = acquire() else {
            return;
        };
        let Some(item) = queue.borrow_mut().pop_front() else {
            return;
        };
        apply(&mut guard, item);
    }
}

/// AppKit implementation of the OS services `InputRouter` needs.
pub struct MacInputHost {
    redraw: RedrawScheduler,
    /// Current backing scale factor, for the DIP → physical slop.
    scale: f64,
}

impl MacInputHost {
    pub fn new(redraw: RedrawScheduler, scale: f64) -> Self {
        Self { redraw, scale }
    }
}

impl InputHost for MacInputHost {
    fn set_cursor(&mut self, shape: CursorShape) {
        let cursor = match shape {
            CursorShape::Arrow => NSCursor::arrowCursor(),
            // The replacement (`columnResizeCursorInDirections:`) is
            // macOS 15+ only; this one works on every supported release.
            #[allow(deprecated)]
            CursorShape::ResizeLeftRight => NSCursor::resizeLeftRightCursor(),
        };
        cursor.set();
    }

    fn double_click_interval(&self) -> Duration {
        let secs = NSEvent::doubleClickInterval();
        if secs.is_finite() && secs > 0.0 {
            Duration::from_secs_f64(secs)
        } else {
            FALLBACK_DOUBLE_CLICK_INTERVAL
        }
    }

    fn double_click_slop(&self) -> (i32, i32) {
        let px = ((DOUBLE_CLICK_SLOP_DIP * self.scale).round() as i32).max(1);
        (px, px)
    }

    fn live_modifiers(&self) -> u32 {
        ns_modifiers_to_mods(NSEvent::modifierFlags_class())
    }

    fn arm_sync_watchdog(&mut self) {
        arm_sync_watchdog(&self.redraw);
    }

    fn cancel_sync_watchdog(&mut self) {
        cancel_sync_watchdog();
    }
}

/// The shared `App` plus the router and platform services that drive it —
/// the macOS counterpart of the Windows bin's `Runner`.
pub struct MacHost {
    pub app: App,
    pub router: InputRouter,
    pub host: MacInputHost,
}

impl MacHost {
    pub fn new(app: App, host: MacInputHost) -> Self {
        Self {
            app,
            router: InputRouter::new(),
            host,
        }
    }

    /// Render one frame; a `SyncPending` skip arms the sync watchdog.
    pub fn render(&mut self) {
        self.router.render_frame(&mut self.app, &mut self.host);
    }

    /// Apply one event. Resize / backing changes do not request a redraw:
    /// their callers render synchronously right after (live resize must
    /// not lag a main-queue turn), and a re-entrant caller whose render
    /// finds the host busy requests one itself.
    pub fn apply(&mut self, input: PendingInput) {
        match input {
            PendingInput::Resize => self.resize_to_view(),
            PendingInput::BackingChanged(scale) => {
                self.host.scale = scale;
                self.app.rescale(scale as f32);
                self.resize_to_view();
            }
            PendingInput::Focus(focused) => self.app.set_window_focus(focused),
            PendingInput::Minimized(minimized) => self.app.set_window_minimized(minimized),
            PendingInput::CloseRequest => {
                self.app.on_close_request();
                self.app.window().invalidate();
            }
            PendingInput::AnimTick => self.router.on_anim_tick(&mut self.app),
            PendingInput::BlinkTick => self.router.on_blink_tick(&mut self.app),
        }
    }

    fn resize_to_view(&mut self) {
        let (w, h) = self.app.window().client_size();
        self.app.resize(w, h);
    }
}

/// Everything `main_macos` hands to [`run_app`] (spec §4.7).
pub struct BootArgs {
    pub config: Config,
    pub cli_shell: Option<ShellChoice>,
    pub cli: Cli,
    pub previous_crashes: Vec<PreviousCrash>,
}

/// Instance variables for `TerminalView`.
pub struct TerminalViewIvars {
    /// `None` until [`TerminalView::boot`] has built the `App`.
    pub(crate) host: RefCell<Option<MacHost>>,
    pub(crate) pending: RefCell<VecDeque<PendingInput>>,
    /// Strong owner of the view's redraw scheduler. Lives on the main
    /// thread with the view; other threads only get its requester.
    redraw: RedrawScheduler,
}

define_class!(
    // SAFETY:
    // - NSView has no subclassing requirements beyond what's overridden here.
    // - `TerminalView` does not implement `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = TerminalViewIvars]
    pub struct TerminalView;

    // SAFETY: NSObjectProtocol has no requirements beyond NSObject's own.
    unsafe impl NSObjectProtocol for TerminalView {}

    impl TerminalView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            // SAFETY: Forwarding to NSView's mouseDown: with the same event.
            let _: () = unsafe { msg_send![super(self), mouseDown: event] };
            if let Some(window) = self.window() {
                window.makeFirstResponder(Some(self.as_super()));
            }
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty_rect: NSRect) {
            self.render_now();
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, new_size: NSSize) {
            // SAFETY: Forwarding to NSView's designated method to preserve AppKit layout.
            let _: () = unsafe { msg_send![super(self), setFrameSize: new_size] };
            self.dispatch(PendingInput::Resize);
            self.render_now();
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn view_did_change_backing_properties(&self) {
            // SAFETY: Forwarding to the NSView hook.
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            let scale = backing_scale_factor(self);
            self.metal_layer().setContentsScale(scale);
            self.dispatch(PendingInput::BackingChanged(scale));
            self.render_now();
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            if event.modifierFlags().contains(NSEventModifierFlags::Command) {
                // SAFETY: Forwarding to NSView's keyDown: keeps Command
                // combinations on the responder chain (D13).
                let _: () = unsafe { msg_send![super(self), keyDown: event] };
                return;
            }
            // Keyboard / IME routing through `InputRouter` lands in mac.3
            // Task 10; until then keys are dropped (without a beep).
            static WARNED: Once = Once::new();
            WARNED.call_once(|| {
                tracing::warn!("keyboard input is not routed on macOS yet");
            });
        }
    }

    // SAFETY: every method below matches the NSWindowDelegate selector's
    // signature; the window holds its delegate weakly and the view outlives
    // it as the window's content view.
    unsafe impl NSWindowDelegate for TerminalView {
        #[unsafe(method(windowShouldClose:))]
        fn window_should_close(&self, _sender: &NSWindow) -> bool {
            // The ExitApp confirmation (or `Window::post_quit` when no
            // terminal is live) decides; AppKit must never close the
            // window itself (spec §4.6).
            self.dispatch(PendingInput::CloseRequest);
            false
        }

        #[unsafe(method(windowDidBecomeKey:))]
        fn window_did_become_key(&self, _notification: &NSNotification) {
            self.dispatch(PendingInput::Focus(true));
        }

        #[unsafe(method(windowDidResignKey:))]
        fn window_did_resign_key(&self, _notification: &NSNotification) {
            self.dispatch(PendingInput::Focus(false));
        }

        #[unsafe(method(windowDidMiniaturize:))]
        fn window_did_miniaturize(&self, _notification: &NSNotification) {
            self.dispatch(PendingInput::Minimized(true));
        }

        #[unsafe(method(windowDidDeminiaturize:))]
        fn window_did_deminiaturize(&self, _notification: &NSNotification) {
            self.dispatch(PendingInput::Minimized(false));
        }
    }
);

impl TerminalView {
    /// Creates a `TerminalView` hosted by a `CAMetalLayer`. The `App` is
    /// built later by [`TerminalView::boot`], once the view is in its
    /// window (so the real backing scale factor is known).
    fn new(mtm: MainThreadMarker, frame: NSRect, redraw: RedrawScheduler) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TerminalViewIvars {
            host: RefCell::new(None),
            pending: RefCell::new(VecDeque::new()),
            redraw,
        });
        // SAFETY: `initWithFrame:` is NSView's designated initializer; `this`
        // is freshly allocated and `frame` is a valid, finite NSRect.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };

        // Pre-create the CAMetalLayer and install it via `-setLayer:` before
        // `-setWantsLayer:YES` per spike-02 f5a11d2 contract:
        // Apple's documented pattern is that when a layer is already attached,
        // `-setWantsLayer:YES` uses it as-is instead of asking `-makeBackingLayer`
        // (which consults `+layerClass`) to create a default one.
        let metal_layer = CAMetalLayer::new();
        this.setLayer(Some(&metal_layer));
        this.setWantsLayer(true);

        this.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        this
    }

    /// Downcasts `self.layer()` back to `CAMetalLayer`.
    fn metal_layer(&self) -> Retained<CAMetalLayer> {
        self.layer()
            .expect("setLayer(Some(&metal_layer)) must run before metal_layer() is called")
            .downcast::<CAMetalLayer>()
            .expect("TerminalView's installed layer must remain a CAMetalLayer")
    }

    /// Build the Metal backend, `Window` and `App`, install the host, then
    /// wire the render callback and tick timers (spec §4.7). Call after
    /// the view is its window's content view.
    fn boot(&self, mtm: MainThreadMarker, args: BootArgs) -> anyhow::Result<()> {
        let scale = backing_scale_factor(self);
        let layer = self.metal_layer();
        layer.setContentsScale(scale);
        let size = self.bounds().size;
        let (w_px, h_px) = physical_size(size.width, size.height, scale);

        let mut backend = MetalBackend::new(layer)
            .map_err(|e| anyhow::anyhow!("failed to create MetalBackend: {e:?}"))?;
        backend
            .resize(w_px, h_px)
            .map_err(|e| anyhow::anyhow!("failed to size MetalBackend: {e:?}"))?;

        let redraw = self.ivars().redraw.clone();
        let window = Window::new(mtm, self, redraw.clone());
        let wake = window.make_wake_fn();
        // D9: no workspace, default settings, persistence disabled inside
        // `new_macos`.
        let app = App::new_macos(
            backend,
            window,
            wake,
            &args.config,
            scale as f32,
            None,
            args.cli_shell,
            SettingsState::default(),
            args.cli,
            args.previous_crashes,
        )?;

        *self.ivars().host.borrow_mut() = Some(MacHost::new(app, MacInputHost::new(redraw, scale)));
        self.install_callbacks(mtm);
        // Apply anything AppKit delivered while the host did not exist yet
        // (the `setContentView:` resize, early focus).
        self.drain_pending_inputs();
        Ok(())
    }

    /// Point the redraw scheduler and the tick threads at this view. The
    /// closures hold a weak reference so the view's own scheduler does not
    /// keep it alive.
    fn install_callbacks(&self, mtm: MainThreadMarker) {
        let view = Weak::new(self);
        self.ivars().redraw.set_render_callback(
            mtm,
            Box::new(move || {
                if let Some(view) = view.load() {
                    view.render_now();
                }
            }),
        );
        let anim_view = Weak::new(self);
        let blink_view = Weak::new(self);
        start_tick_threads(
            mtm,
            Box::new(move || {
                if let Some(view) = anim_view.load() {
                    view.dispatch(PendingInput::AnimTick);
                }
            }),
            Box::new(move || {
                if let Some(view) = blink_view.load() {
                    view.dispatch(PendingInput::BlinkTick);
                }
            }),
        );
    }

    /// The single render entry (D11). If the host is already borrowed (a
    /// re-entrant `drawRect:` / `setFrameSize:`), the frame is retried on
    /// the next main-queue turn instead of being skipped for good.
    pub fn render_now(&self) {
        let ivars = self.ivars();
        match ivars.host.try_borrow_mut() {
            Ok(mut guard) => {
                if let Some(host) = guard.as_mut() {
                    host.render();
                }
            }
            Err(_) => {
                ivars.redraw.request();
                return;
            }
        }
        self.drain_pending_inputs();
    }

    /// Queue `input` and apply everything queued if the host is free.
    fn dispatch(&self, input: PendingInput) {
        self.ivars().pending.borrow_mut().push_back(input);
        self.drain_pending_inputs();
    }

    fn drain_pending_inputs(&self) {
        let ivars = self.ivars();
        drain_pending(
            &ivars.pending,
            || {
                let guard = ivars.host.try_borrow_mut().ok()?;
                RefMut::filter_map(guard, Option::as_mut).ok()
            },
            |host, input| host.apply(input),
        );
    }
}

/// Instance variables for `AppDelegate`.
#[derive(Default)]
struct AppDelegateIvars;

define_class!(
    // SAFETY:
    // - The superclass NSObject does not have any subclassing requirements.
    // - `AppDelegate` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = AppDelegateIvars]
    struct AppDelegate;

    // SAFETY: NSObjectProtocol has no requirements beyond NSObject's own.
    unsafe impl NSObjectProtocol for AppDelegate {}

    // SAFETY: the method below matches the NSApplicationDelegate selector's
    // signature.
    unsafe impl NSApplicationDelegate for AppDelegate {
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate_after_last_window_closed(&self, _app: &NSApplication) -> bool {
            // Quitting goes through `App::on_close_request` → ExitApp →
            // `Window::post_quit` only (D8, spec §4.6).
            false
        }
    }
);

impl AppDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(AppDelegateIvars);
        // SAFETY: The signature of `NSObject`'s `init` method is correct.
        unsafe { msg_send![super(this), init] }
    }
}

/// Build the window and the `App`, then run the AppKit event loop. Only
/// returns on a boot failure: quitting terminates the process from
/// `Window::post_quit`.
pub fn run_app(args: BootArgs) -> anyhow::Result<()> {
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| anyhow::anyhow!("run_app must run on the main thread"))?;
    let panic_test = args.cli.panic_test;
    if args.cli.seh_test {
        tracing::warn!("--seh-test is Windows-only; ignored on macOS");
    }

    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);

    let delegate = AppDelegate::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

    let frame = NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(INITIAL_CONTENT_SIZE.0, INITIAL_CONTENT_SIZE.1),
    );
    let style = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Miniaturizable
        | NSWindowStyleMask::Resizable;

    // SAFETY: `initWithContentRect_styleMask_backing_defer` requires a freshly
    // allocated NSWindow and a valid style mask, both of which hold here.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            frame,
            style,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    // SAFETY: disable auto-release-on-close since window lifetime is managed
    // without an NSWindowController.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(ns_string!("noriba"));

    let view = TerminalView::new(mtm, frame, RedrawScheduler::new());
    window.setContentView(Some(view.as_super()));
    window.setDelegate(Some(ProtocolObject::from_ref(&*view)));
    view.boot(mtm, args)?;

    window.makeFirstResponder(Some(view.as_super()));
    window.center();
    window.makeKeyAndOrderFront(None);

    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);

    view.render_now();

    // Fires after boot so the crash writer sees the real `App` state hook,
    // mirroring the Windows ordering (v0.4.8 final review, I1).
    if panic_test {
        panic!("Manual QA panic test triggered by --panic-test flag");
    }

    app.run();
    Ok(())
}
