// spike-01-nswindow: Minimal NSWindow + event loop using objc2.
//
// Pass conditions:
//   1. 800x600 window appears on `cargo run`
//   2. Close button (red traffic light) terminates the process
//   3. Resize events print to stdout
//
// Adapted from the objc2 project's own AppKit examples (objc2 0.6.4 /
// objc2-app-kit 0.3.2 API shape, current as of 2026-09-25):
//   https://github.com/madsmtm/objc2/blob/main/examples/app/delegate.rs
//   https://github.com/madsmtm/objc2/blob/main/examples/app/hello_world_app.rs
//
// Adaptation notes vs. the plan's original skeleton (which assumed an
// objc2 ~0.5 API shape):
//   - The upstream `main` branch examples (fetched during implementation)
//     declare ivars as plain struct fields directly inside the
//     `define_class!` body. That shape is NOT what objc2 0.6.4 (the latest
//     released version, resolved from crates.io) actually accepts — it is
//     an unreleased macro syntax on `main`. Confirmed by reading the
//     macro's own doc example bundled in the 0.6.4 crate source
//     (`~/.cargo/registry/.../objc2-0.6.4/src/macros/define_class.rs`):
//     0.6.4 requires a semicolon-terminated `struct Delegate;` plus a
//     separate `#[ivars = Ivars]` attribute referencing an externally
//     declared ivars struct, accessed via `self.ivars()`. This file uses
//     that (0.6.4-actual) shape.
//   - A single delegate class implements BOTH `NSApplicationDelegate` and
//     `NSWindowDelegate`, rather than two separate delegate classes. This
//     is simpler and is the pattern the upstream examples use; it also
//     answers the "Retain lifecycle" question from the plan (Box::leak vs
//     ivar) — see notes.md.
//   - The window is retained via an ivar (`OnceCell<Retained<NSWindow>>`)
//     on the delegate, not via `Box::leak`. The delegate itself is kept
//     alive for the app's lifetime by never dropping the `Retained<Self>`
//     the AppKit runtime holds as `NSApplication`'s delegate (a weak
//     property internally, but AppKit keeps `app` alive for process
//     lifetime so this is sufficient for a spike).
//   - `AllocAnyThread` is not needed: `Self::alloc(mtm)` takes the
//     `MainThreadMarker` directly because the class is `MainThreadOnly`.
//   - No `.unwrap()` per Global Constraints — `.expect("<message>")` only.

use std::cell::OnceCell;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSBackingStoreType,
    NSWindow, NSWindowDelegate, NSWindowStyleMask,
};
use objc2_foundation::{
    MainThreadMarker, NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize,
    ns_string,
};

// Instance variables for `Delegate`, declared separately per the objc2
// 0.6.4 `define_class!` contract (`#[ivars = Ivars]` below).
struct Ivars {
    // Retained for the app's lifetime; released on delegate dealloc.
    window: OnceCell<Retained<NSWindow>>,
}

define_class!(
    // SAFETY:
    // - The superclass NSObject does not have any subclassing requirements.
    // - `Delegate` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _notification: &NSNotification) {
            println!("[spike-01] applicationDidFinishLaunching");
            let mtm = self.mtm();

            let frame = NSRect::new(NSPoint::new(100.0, 100.0), NSSize::new(800.0, 600.0));
            let style = NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::Miniaturizable
                | NSWindowStyleMask::Resizable;

            // SAFETY: `initWithContentRect_styleMask_backing_defer` requires a
            // freshly allocated NSWindow and a valid style mask, both of which
            // hold here.
            let window = unsafe {
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    NSWindow::alloc(mtm),
                    frame,
                    style,
                    NSBackingStoreType::Buffered,
                    false,
                )
            };
            // SAFETY: Disable auto-release-on-close since we manage the
            // window's lifetime ourselves via the `window` ivar; required
            // when creating an NSWindow outside a window controller.
            unsafe { window.setReleasedWhenClosed(false) };

            window.setTitle(ns_string!("spike-01 NSWindow"));
            window.center();
            window.setDelegate(Some(ProtocolObject::from_ref(self)));
            window.makeKeyAndOrderFront(None);

            self.ivars()
                .window
                .set(window)
                .expect("applicationDidFinishLaunching must fire exactly once");

            let app = NSApplication::sharedApplication(mtm);
            app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
            // Required to bring the window to the front when launched
            // unbundled (as `cargo run` does).
            #[allow(deprecated)]
            app.activateIgnoringOtherApps(true);
        }

        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate_after_last_window_closed(&self, _app: &NSApplication) -> bool {
            true
        }
    }

    unsafe impl NSWindowDelegate for Delegate {
        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _notification: &NSNotification) {
            println!("[spike-01] windowWillClose -> NSApp.terminate:");
            let app = NSApplication::sharedApplication(self.mtm());
            app.terminate(None);
        }

        #[unsafe(method(windowDidResize:))]
        fn window_did_resize(&self, _notification: &NSNotification) {
            let window = self
                .ivars()
                .window
                .get()
                .expect("window ivar must be set before any resize event can fire");
            let frame = window.frame();
            println!(
                "[spike-01] windowDidResize: {}x{}",
                frame.size.width, frame.size.height
            );
        }
    }
);

impl Delegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars {
            window: OnceCell::new(),
        });
        // SAFETY: The signature of `NSObject`'s `init` method is correct.
        unsafe { msg_send![super(this), init] }
    }
}

fn main() {
    let mtm = MainThreadMarker::new().expect("spike-01-nswindow must run on the main thread");

    let app = NSApplication::sharedApplication(mtm);
    let delegate = Delegate::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

    app.run();
}
