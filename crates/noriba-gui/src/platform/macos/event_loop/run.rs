//! `run_app`: builds the window, boots the `App` and runs the AppKit loop.

use objc2::runtime::ProtocolObject;
use objc2::{ClassType, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSWindow,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, ns_string};

use crate::platform::macos::geometry::{launch_restore_plan, ns_rect};
use crate::platform::macos::menu::install_main_menu;
use crate::platform::macos::redraw::RedrawScheduler;

use super::app_delegate::AppDelegate;
use super::{BootArgs, PendingInput, TerminalView};

/// Initial content size (DIP) of the main window.
const INITIAL_CONTENT_SIZE: (f64, f64) = (1024.0, 640.0);

/// Build the window and the `App`, then run the AppKit event loop. Only
/// returns on a boot failure: quitting terminates the process from
/// `Window::post_quit`.
pub fn run_app(args: BootArgs) -> anyhow::Result<()> {
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| anyhow::anyhow!("run_app must run on the main thread"))?;
    let panic_test = args.cli.panic_test;
    let native_crash_test = args.cli.native_crash_test;
    if args.cli.seh_test {
        tracing::warn!("--seh-test is Windows-only; use --native-crash-test on macOS");
    }

    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    // Kept alive until the process exits: NSMenuItem holds its target
    // weakly (spec §2-1).
    let menu_target = install_main_menu(mtm, &app);

    let delegate = AppDelegate::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

    // v0.5.0-mac.4 D2 (spec §3-3): decide the launch frame from the saved
    // `[window]` before the NSWindow exists.
    let saved_geometry = args.settings.window.clone();
    let restore = launch_restore_plan(mtm, saved_geometry.as_ref());
    if saved_geometry.is_some() && restore.frame.is_none() {
        tracing::info!(
            "saved window geometry is off-screen or invalid; falling back to the centered default"
        );
    }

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
    // Apply the saved frame before the content view is installed, so the
    // view — and the Metal backend `boot` sizes from its bounds — starts
    // at the restored size. The delegate is not set yet, so this fires no
    // geometry callback.
    if let Some(saved) = restore.frame {
        window.setFrame_display(ns_rect(saved), false);
    }
    // The View ▸ Enter Full Screen item and the green button enter native
    // full screen.
    window.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenPrimary);

    let view = TerminalView::new(mtm, frame, RedrawScheduler::new());
    menu_target.attach_view(&view);
    delegate.attach_view(&view);
    window.setContentView(Some(view.as_super()));
    window.setDelegate(Some(ProtocolObject::from_ref(&*view)));
    view.boot(mtm, args)?;

    window.makeFirstResponder(Some(view.as_super()));
    if restore.frame.is_none() {
        window.center();
    }
    window.makeKeyAndOrderFront(None);
    // Maximized is re-applied once the window is on screen, since `zoom:`
    // computes the standard frame for the screen the window is on;
    // `windowShouldZoom:toFrame:` records the restored frame as the
    // pre-zoom (normal) frame first.
    if restore.zoom && !window.isZoomed() {
        window.zoom(None);
    }
    // `boot` already snapshotted the `[window]` geometry at the initial
    // (0, 0) origin (first resize / first terminal); re-snapshot the final
    // on-screen frame, since `-center` is not documented to post
    // `windowDidMove:` (final review I2).
    view.dispatch(PendingInput::GeometryChanged);

    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);

    view.render_now();

    // Fires after boot so the crash writer sees the real `App` state hook,
    // mirroring the Windows ordering (v0.4.8 final review, I1).
    if panic_test {
        panic!("Manual QA panic test triggered by --panic-test flag");
    }

    // Same null write as Windows' `--seh-test`: SIGSEGV -> signal handler
    // -> JSON report, then the OS default action (`.ips`). Fires after boot
    // for the same CrashConfig reasons as `--panic-test`. `write_volatile`
    // keeps the optimizer from deleting the store (v0.4.8 QA-2 hotfix).
    if native_crash_test {
        unsafe {
            std::ptr::write_volatile(std::ptr::null_mut::<u32>(), 42u32);
        }
    }

    app.run();
    Ok(())
}
