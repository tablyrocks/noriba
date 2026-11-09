//! `run_app`: builds the window, boots the `App` and runs the AppKit loop.

use noriba_config::settings::WindowGeometry;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{ClassType, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSWindow,
    NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, ns_string};

use crate::cli::Cli;
use crate::platform::macos::geometry::{launch_restore_plan, ns_rect};
use crate::platform::macos::menu::{MenuTarget, install_main_menu};
use crate::platform::macos::redraw::RedrawScheduler;
use crate::platform::macos::status_item::StatusItemTarget;

use super::app_delegate::AppDelegate;
use super::offscreen_window::OffscreenWindow;
use super::{AppBoot, BootArgs, ContainerView, PendingInput, TerminalView};

/// Initial content size (DIP) of the main window.
const INITIAL_CONTENT_SIZE: (f64, f64) = (1024.0, 640.0);

/// The warning `run_app` logs for `--seh-test` on macOS (CRASH-009).
pub const SEH_TEST_WARNING: &str = "--seh-test is Windows-only; use --native-crash-test on macOS";

/// Log (and return) the warning for a flag this OS ignores.
pub fn warn_unsupported_flags(cli: &Cli) -> Option<&'static str> {
    if cli.seh_test {
        tracing::warn!("{SEH_TEST_WARNING}");
        return Some(SEH_TEST_WARNING);
    }
    None
}

/// How [`build_main_window`] shows the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShowMode {
    /// The product: `makeKeyAndOrderFront:` (centred when not restored).
    KeyAndFront,
    /// Test only: never ordered on screen.
    Hidden,
    /// Test only: moved to `origin` (a point no screen shows) after init,
    /// then ordered in behind every other window of its level
    /// (`orderBack:`); `center()` is skipped. Ordered in, because mouse and
    /// scroll events only reach an ordered window; at the back, because
    /// leaving Mission Control activates the topmost window's owner
    /// (v0.4.18 spec §9.2 (y)).
    OffscreenBack { origin: NSPoint },
}

/// Which `NSWindow` class [`build_main_window`] instantiates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowClass {
    /// Plain `NSWindow` (the product).
    Plain,
    /// Test only: [`OffscreenWindow`], which AppKit does not pull back on
    /// screen.
    Offscreen,
}

/// Activation policy, show mode and window class.
#[derive(Debug, Clone, Copy)]
pub struct WindowOpts {
    pub activation: NSApplicationActivationPolicy,
    pub show: ShowMode,
    pub window_class: WindowClass,
    /// #144: add the menu bar item; test windows only record what App asks for.
    pub status_item: bool,
}

impl WindowOpts {
    /// What `run_app` uses.
    pub fn product() -> Self {
        Self {
            activation: NSApplicationActivationPolicy::Regular,
            show: ShowMode::KeyAndFront,
            window_class: WindowClass::Plain,
            status_item: true,
        }
    }

    /// What `test_synth::MacHarness` uses: an accessory app whose window
    /// sits at (-20000, -20000), ordered in at the back but on no screen
    /// (spec §9.1, §9.2 (y)).
    #[doc(hidden)]
    pub fn test() -> Self {
        Self {
            activation: NSApplicationActivationPolicy::Accessory,
            show: ShowMode::OffscreenBack {
                origin: NSPoint::new(-20000.0, -20000.0),
            },
            window_class: WindowClass::Offscreen,
            status_item: false,
        }
    }
}

/// Everything `build_main_window` assembled. The product keeps it alive
/// until the process exits (`NSMenuItem` holds its target weakly).
pub struct MainWindow {
    pub app: Retained<NSApplication>,
    pub window: Retained<NSWindow>,
    pub view: Retained<TerminalView>,
    /// The window's content view, holding `view` (v0.5.0).
    pub container: Retained<ContainerView>,
    pub menu_target: Retained<MenuTarget>,
    /// #144: the menu bar item's click target (`None` on test windows);
    /// its button holds it weakly.
    pub status_item: Option<Retained<StatusItemTarget>>,
    /// `NSApp` holds its delegate weakly; this keeps it alive.
    #[doc(hidden)]
    pub delegate: Retained<AppDelegate>,
}

/// Build the window and the `App`, then run the AppKit event loop. Only
/// returns on a boot failure: quitting terminates the process from
/// `Window::post_quit`.
pub fn run_app(args: BootArgs) -> anyhow::Result<()> {
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| anyhow::anyhow!("run_app must run on the main thread"))?;
    let panic_test = args.cli.panic_test;
    let native_crash_test = args.cli.native_crash_test;
    warn_unsupported_flags(&args.cli);
    let saved_geometry = args.settings.window.clone();

    let main = build_main_window(
        mtm,
        WindowOpts::product(),
        saved_geometry.as_ref(),
        AppBoot::Production(Box::new(args)),
    )?;

    #[allow(deprecated)]
    main.app.activateIgnoringOtherApps(true);

    main.view.render_now();

    // v0.5.2 (spec §5.4 / §5.5): the notification delegate is set before
    // `NSApp.run()` (a click on a notification of an exited noriba launches
    // it and arrives right after launch), then the authorization is read
    // and an earlier run's leftovers are removed. Both do nothing without
    // a bundle id. The center holds its delegate weakly: this binding keeps
    // it alive, since `run()` never returns.
    let _notification_delegate =
        crate::platform::macos::os_notify::install_delegate(mtm, &main.view);
    if let Some(window) = main.view.window_services() {
        crate::platform::macos::os_notify::refresh_at_launch(&window);
    }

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

    main.app.run();
    Ok(())
}

/// The window assembly shared by `run_app` and the test harness (v0.4.18
/// spec §3.2 C1): application setup, main menu, delegate, restore plan,
/// window, view, boot, first responder, show, zoom re-apply, geometry
/// re-snapshot — in exactly the order `run_app` always used.
pub fn build_main_window(
    mtm: MainThreadMarker,
    opts: WindowOpts,
    saved_geometry: Option<&WindowGeometry>,
    boot: AppBoot,
) -> anyhow::Result<MainWindow> {
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(opts.activation);
    // Kept alive by the caller: NSMenuItem holds its target weakly
    // (spec §2-1).
    let menu_target = install_main_menu(mtm, &app);

    let delegate = AppDelegate::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

    // v0.5.0-mac.4 D2 (spec §3-3): decide the launch frame from the saved
    // `[window]` before the NSWindow exists.
    let restore = launch_restore_plan(mtm, saved_geometry);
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
    let window: Retained<NSWindow> = match opts.window_class {
        WindowClass::Plain => unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                frame,
                style,
                NSBackingStoreType::Buffered,
                false,
            )
        },
        WindowClass::Offscreen => {
            // SAFETY: same contract as above, for the NSWindow subclass.
            unsafe { OffscreenWindow::new_with(mtm, frame, style, NSBackingStoreType::Buffered) }
                .into_super()
        }
    };
    // SAFETY: disable auto-release-on-close since window lifetime is managed
    // without an NSWindowController.
    unsafe { window.setReleasedWhenClosed(false) };
    // The off-screen test window never animates: each ordering / close
    // animation of a window that is never on screen left one GCD worker
    // blocked in `-[NSAnimation _runBlocking]` for good, so after ~64
    // harnesses the pool was exhausted and WebKit's async navigation
    // check (AppSSO) never ran ("page ready" timed out in a full run).
    if matches!(opts.window_class, WindowClass::Offscreen) {
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);
    }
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
    // v0.5.0: the content view is a container holding the terminal (and
    // later the viewer page); it is where key equivalents ask the router.
    let container = ContainerView::new(mtm, frame, &view);
    container.addSubview(&view);
    view.setFrame(container.bounds());
    menu_target.attach_view(&view);
    delegate.attach_view(&view);
    window.setContentView(Some(container.as_super()));
    window.setDelegate(Some(ProtocolObject::from_ref(&*view)));
    // v0.5.3: a dark theme must never show a light frame, so the saved theme
    // sets the appearance before the window is ordered on screen. No `App`
    // borrow exists yet; test boots keep the system appearance.
    if let AppBoot::Production(args) = &boot {
        let dark = args
            .settings
            .appearance
            .app_theme()
            .mode
            .resolve(crate::platform::os_apps_use_dark())
            == noriba_config::ConcreteThemeMode::Dark;
        crate::platform::macos::window::set_ns_appearance(&window, dark);
    }
    view.boot_with(mtm, boot)?;
    // #144: the product's menu bar item, shown on a later main-queue turn.
    let status_item = opts.status_item.then(|| {
        let target = StatusItemTarget::new(mtm, &view);
        if let Some(window) = view.window_services() {
            window.enable_status_item(target.clone());
        }
        target
    });

    window.makeFirstResponder(Some(view.as_super()));
    // Centre a window that has no restored frame (the first-run default
    // and the off-screen fallback), before it is ordered. One call for
    // the product and the hidden test window, so the geometry tests
    // exercise the product's centring; the off-screen test window is
    // moved to its origin below instead.
    if restore.frame.is_none() && !matches!(opts.show, ShowMode::OffscreenBack { .. }) {
        window.center();
    }
    match opts.show {
        ShowMode::KeyAndFront => window.makeKeyAndOrderFront(None),
        ShowMode::Hidden => window.makeKeyWindow(),
        ShowMode::OffscreenBack { origin } => {
            // Init would have constrained the frame onto a screen, so move
            // it only now (the subclass keeps it there). Never above another
            // app's window: the Dock activates the topmost window's owner
            // when Mission Control closes without a pick (spec §9.2 (y)).
            window.setFrameOrigin(origin);
            window.orderBack(None);
            window.makeKeyWindow();
        }
    }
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

    Ok(MainWindow {
        app,
        window,
        view,
        container,
        menu_target,
        status_item,
        delegate,
    })
}
