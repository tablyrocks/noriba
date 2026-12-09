//! `AppDelegate`: routes every AppKit termination request through the ✕
//! path (spec §2-3) and brings noriba forward when that needs an answer.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::atomic::Ordering;

use block2::RcBlock;
use dispatch2::{DispatchQueue, MainThreadBound};
use objc2::rc::{Retained, Weak};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSApplicationDelegate, NSApplicationTerminateReply};
use objc2_foundation::{
    MainThreadMarker, NSDistributedNotificationCenter, NSNotification, NSObject, NSObjectProtocol,
    NSOperationQueue, NSString,
};

use crate::platform::macos::side_effects::{self, SideEffect};
use crate::platform::macos::window::{
    QUIT_CONFIRMED, TerminateReply, close_request_brings_app_forward, terminate_reply,
};
use crate::platform::macos::{os_notify, os_state};

use super::{PendingInput, TerminalView};

/// Instance variables for `AppDelegate`.
#[derive(Default)]
pub struct AppDelegateIvars {
    /// The view whose `App` answers termination requests; set by
    /// `run_app` once the view exists. Weak: the window owns the view.
    view: RefCell<Option<Weak<TerminalView>>>,
}

define_class!(
    // SAFETY:
    // - The superclass NSObject does not have any subclassing requirements.
    // - `AppDelegate` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = AppDelegateIvars]
    pub struct AppDelegate;

    // SAFETY: NSObjectProtocol has no requirements beyond NSObject's own.
    unsafe impl NSObjectProtocol for AppDelegate {}

    // SAFETY: the methods below match the NSApplicationDelegate
    // selectors' signatures.
    unsafe impl NSApplicationDelegate for AppDelegate {
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate_after_last_window_closed(&self, _app: &NSApplication) -> bool {
            // Quitting goes through `App::on_close_request` → ExitApp →
            // `Window::post_quit` only (D8, spec §4.6).
            false
        }

        /// Every AppKit termination request (⌘Q / Quit menu, Dock Quit,
        /// logout) lands here (spec §2-3). Only a quit `App` already
        /// confirmed via `post_quit` passes; anything else is cancelled
        /// and re-asked through `App::on_close_request` — the ✕ path —
        /// which shows ExitApp, quits at once with nothing live, or does
        /// nothing while a modal is open.
        #[unsafe(method(applicationShouldTerminate:))]
        fn application_should_terminate(
            &self,
            _sender: &NSApplication,
        ) -> NSApplicationTerminateReply {
            let view = self.ivars().view.borrow().as_ref().and_then(Weak::load);
            match (terminate_reply(QUIT_CONFIRMED.load(Ordering::SeqCst)), view) {
                (TerminateReply::CancelAndRequestClose, Some(view)) => {
                    schedule_close_request(&view);
                    NSApplicationTerminateReply::TerminateCancel
                }
                // Confirmed by `post_quit`, or no view left whose `App`
                // could ask the user: nothing left to protect.
                _ => NSApplicationTerminateReply::TerminateNow,
            }
        }

        /// AppKit is about to exit (after `applicationShouldTerminate:`
        /// answered `NSTerminateNow`): release the viewer page before the
        /// process ends (spec §9.4). `viewer::shutdown` takes the page out
        /// of its host before any WebKit call, and nothing here borrows the
        /// App: `terminate:` runs on its own main-queue turn (`post_quit`).
        #[unsafe(method(applicationWillTerminate:))]
        fn application_will_terminate(&self, _notification: &NSNotification) {
            // The ivar borrow ends with this statement.
            let view = self.ivars().view.borrow().as_ref().and_then(Weak::load);
            if let Some(window) = view.and_then(|v| v.window_services()) {
                // v0.5.2: remove this instance's notifications (spec §5.5).
                os_notify::remove_own_on_terminate(&window);
                crate::platform::macos::viewer::shutdown_on_terminate(&window);
                // #169: every held dialog / download is answered, then the
                // browser pages are released.
                crate::platform::macos::browser::shutdown(&window);
                // #144: the menu bar item goes with the process.
                crate::platform::macos::status_item::remove_on_terminate(&window);
            }
            // AppKit calls `exit()` next, so the App (and its IPC server) is
            // never dropped: remove the `noriba-cli` socket here.
            crate::viewer::ipc::remove_sockets_at_exit();
            // The App is never dropped here, so no host is torn down by the exit itself; this
            // only bounds a wait for a cleanup a rename / passcode change started a moment ago.
            crate::messaging::host_cleanup::wait_for_cleanups(
                crate::messaging::host_cleanup::EXIT_CLEANUP_WAIT,
            );
        }

        /// v0.5.2: noriba became active: re-read the notification
        /// authorization (the user may have changed it in System Settings;
        /// spec §5.2). The read runs on its own main-queue turn.
        #[unsafe(method(applicationDidBecomeActive:))]
        fn application_did_become_active(&self, _notification: &NSNotification) {
            // The ivar borrow ends with this statement.
            let view = self.ivars().view.borrow().as_ref().and_then(Weak::load);
            if let Some(window) = view.and_then(|v| v.window_services()) {
                os_notify::refresh(&window);
            }
        }

        /// A display was attached / detached or its resolution or
        /// arrangement changed (`NSApplicationDidChangeScreenParametersNotification`,
        /// delivered to the delegate by `NSApplication`; spec §2-5).
        #[unsafe(method(applicationDidChangeScreenParameters:))]
        fn application_did_change_screen_parameters(&self, _notification: &NSNotification) {
            // The ivar borrow ends with this statement, before the view
            // makes any AppKit call.
            let view = self.ivars().view.borrow().as_ref().and_then(Weak::load);
            if let Some(view) = view {
                view.screen_parameters_changed();
            }
        }
    }
);

impl AppDelegate {
    pub(crate) fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(AppDelegateIvars::default());
        // SAFETY: The signature of `NSObject`'s `init` method is correct.
        unsafe { msg_send![super(this), init] }
    }

    /// Point termination requests at `view`'s `App`.
    pub(crate) fn attach_view(&self, view: &TerminalView) {
        *self.ivars().view.borrow_mut() = Some(Weak::new(view));
    }
}

/// Run the ✕ path (`PendingInput::CloseRequest` → `App::on_close_request`)
/// on a later main-queue turn, after `terminate:` has returned, rather
/// than inside AppKit's termination callback (spec §2-3). If a modal is
/// then up, noriba is brought forward so it can be answered.
fn schedule_close_request(view: &TerminalView) {
    let weak = MainThreadBound::new(Weak::new(view), view.mtm());
    DispatchQueue::main().exec_async(move || {
        let Some(mtm) = MainThreadMarker::new() else {
            tracing::error!("close-request block ran off the main thread");
            return;
        };
        if let Some(view) = weak.get(mtm).load() {
            view.dispatch(PendingInput::CloseRequest);
            // The host borrow is released here: the AppKit calls below
            // re-enter through `windowDidDeminiaturize:` / `windowDidBecomeKey:`.
            if close_request_brings_app_forward(
                view.modal_open(),
                QUIT_CONFIRMED.load(Ordering::SeqCst),
            ) {
                bring_app_forward(mtm, &view);
            }
        }
    });
}

/// v0.4.21: bring noriba forward when a second launch of the same
/// executable posts its activation request (`single_instance`). Installed
/// only when this process holds the single-instance lock; the observer lives
/// for the process lifetime.
pub(super) fn install_activation_observer(view: &TerminalView) {
    let Some(key) = crate::platform::activation_key() else {
        return;
    };
    let weak = Weak::new(view);
    let block: RcBlock<dyn Fn(NonNull<NSNotification>)> =
        RcBlock::new(move |_notification: NonNull<NSNotification>| {
            let Some(mtm) = MainThreadMarker::new() else {
                tracing::error!("activation request ran off the main thread");
                return;
            };
            if let Some(view) = weak.load() {
                bring_app_forward(mtm, &view);
            }
        });
    let name = NSString::from_str(
        &crate::platform::macos::single_instance::activation_notification_name(&key),
    );
    let center = NSDistributedNotificationCenter::defaultCenter();
    let queue = NSOperationQueue::mainQueue();
    // SAFETY: a valid name, any sender, the main queue (the block touches
    // AppKit and the view, so it must run on the main thread).
    let token = unsafe {
        center.addObserverForName_object_queue_usingBlock(Some(&name), None, Some(&queue), &block)
    };
    std::mem::forget(token);
}

/// v0.5.2: `bring_app_forward` for callers outside the delegate (an OS
/// notification click), always on its own main-queue turn.
pub(crate) fn bring_app_forward_for(view: &TerminalView) {
    let Some(mtm) = MainThreadMarker::new() else {
        tracing::error!("bring_app_forward_for called off the main thread");
        return;
    };
    bring_app_forward(mtm, view);
}

/// Unhide and activate noriba, deminiaturize its window if needed and
/// order it front (final review I1).
fn bring_app_forward(mtm: MainThreadMarker, view: &TerminalView) {
    if side_effects::recording() {
        let deminiaturize = view
            .window()
            .is_some_and(|window| os_state::is_miniaturized(&window));
        side_effects::note(SideEffect::BringForward { deminiaturize });
        return;
    }
    let app = NSApplication::sharedApplication(mtm);
    app.unhide(None);
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
    if let Some(window) = view.window() {
        if window.isMiniaturized() {
            window.deminiaturize(None);
        }
        window.makeKeyAndOrderFront(None);
    }
}
