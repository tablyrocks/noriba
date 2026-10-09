//! macOS native AppKit + Metal viewer for noriba-gallery.

use std::cell::RefCell;

use anyhow::Result;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{ClassType, DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSAutoresizingMaskOptions,
    NSBackingStoreType, NSEvent, NSEventModifierFlags, NSView, NSWindow, NSWindowDelegate,
    NSWindowStyleMask,
};
use objc2_foundation::{
    MainThreadMarker, NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize,
    ns_string,
};
use objc2_quartz_core::CAMetalLayer;

use noriba_config::{FontConfig, ThemeConfig};
use noriba_render::metal::MetalBackend;
use noriba_render::{Color, GridPainter, RenderBackend, RenderFrame};
use noriba_terminal::Terminal;

use crate::primitives::ElevationShadow;
use crate::tokens::{Elevation, Palette};
use crate::ui_fonts::UiFonts;

/// Internal state holding rendering resources and scroll position.
struct GalleryInner {
    backend: MetalBackend,
    fonts: UiFonts,
    palette: Palette,
    elevation_shadows: [ElevationShadow; 3],
    grid_painter: GridPainter,
    sample: Terminal,
    scroll_y_dip: f32,
    total_height_dip: f32,
}

/// Instance variables for `GalleryView`.
#[derive(Default)]
pub struct GalleryViewIvars {
    inner: RefCell<Option<GalleryInner>>,
}

define_class!(
    // SAFETY:
    // - NSView has no subclassing requirements beyond what's overridden here.
    // - `GalleryView` does not implement `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = GalleryViewIvars]
    pub struct GalleryView;

    unsafe impl NSObjectProtocol for GalleryView {}

    impl GalleryView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty_rect: NSRect) {
            self.render();
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            self.handle_scroll_wheel(event);
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, new_size: NSSize) {
            // SAFETY: Forwarding to NSView's designated method to preserve AppKit layout.
            let _: () = unsafe { msg_send![super(self), setFrameSize: new_size] };
            self.handle_resize(new_size);
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn view_did_change_backing_properties(&self) {
            // SAFETY: Forwarding to NSView hook.
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.handle_resize(self.bounds().size);
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let mods = event.modifierFlags();
            if mods.contains(NSEventModifierFlags::Command)
                && let Some(chars) = event.charactersIgnoringModifiers()
            {
                let s = chars.to_string();
                if s == "q" || s == "w" {
                    let app = NSApplication::sharedApplication(self.mtm());
                    app.terminate(None);
                    return;
                }
            }
            // SAFETY: Forward unhandled key event to NSView's super implementation.
            let _: () = unsafe { msg_send![super(self), keyDown: event] };
        }
    }
);

impl GalleryView {
    /// Creates a new `GalleryView` backed by a layer-hosted `CAMetalLayer`.
    pub fn new(mtm: MainThreadMarker, frame: NSRect) -> Result<Retained<Self>> {
        let this = Self::alloc(mtm).set_ivars(GalleryViewIvars::default());
        // SAFETY: `initWithFrame:` is NSView's designated initializer; `this`
        // is freshly allocated and `frame` is a valid, finite NSRect.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };

        // Install CAMetalLayer before setWantsLayer:YES (layer-hosting pattern)
        let metal_layer = CAMetalLayer::new();
        this.setLayer(Some(&metal_layer));
        this.setWantsLayer(true);

        this.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );

        let scale = 2.0f32;
        metal_layer.setContentsScale(scale as f64);
        let w_px = (frame.size.width as f32 * scale).round().max(1.0) as u32;
        let h_px = (frame.size.height as f32 * scale).round().max(1.0) as u32;

        let mut backend = MetalBackend::new(metal_layer)
            .map_err(|e| anyhow::anyhow!("failed to create MetalBackend: {:?}", e))?;
        backend
            .resize(w_px, h_px)
            .map_err(|e| anyhow::anyhow!("failed to resize MetalBackend: {:?}", e))?;

        let fonts = UiFonts::new(backend.font_loader())
            .map_err(|e| anyhow::anyhow!("failed to create UiFonts: {:?}", e))?;

        let palette = Palette::mint_and_sky_studio_light();
        let elevation_shadows = [
            ElevationShadow::new_baked(&mut backend, Elevation::Level1, 20.0, &palette)
                .map_err(|e| anyhow::anyhow!("failed to bake Level1 shadow: {:?}", e))?,
            ElevationShadow::new_baked(&mut backend, Elevation::Level2, 20.0, &palette)
                .map_err(|e| anyhow::anyhow!("failed to bake Level2 shadow: {:?}", e))?,
            ElevationShadow::new_baked(&mut backend, Elevation::TerminalGlow, 20.0, &palette)
                .map_err(|e| anyhow::anyhow!("failed to bake TerminalGlow shadow: {:?}", e))?,
        ];

        let grid_painter = GridPainter::new(
            backend.font_loader().as_ref(),
            &FontConfig::default(),
            &ThemeConfig::default(),
            scale,
        )
        .map_err(|e| anyhow::anyhow!("failed to create GridPainter: {:?}", e))?;

        let total_height_dip = crate::viewer::sections::calculate_total_height()
            + crate::viewer::widget_sections::calculate_total_height()
            + crate::viewer::modal_sections::calculate_total_height();

        let inner = GalleryInner {
            backend,
            fonts,
            palette,
            elevation_shadows,
            grid_painter,
            sample: crate::sample_terminal::build(60, 18),
            scroll_y_dip: 0.0,
            total_height_dip,
        };

        *this.ivars().inner.borrow_mut() = Some(inner);

        Ok(this)
    }

    /// Access the underlying `CAMetalLayer`.
    pub fn metal_layer(&self) -> Retained<CAMetalLayer> {
        self.layer()
            .expect("setLayer(Some(&metal_layer)) must run before metal_layer() is called")
            .downcast::<CAMetalLayer>()
            .expect("GalleryView's installed layer must remain a CAMetalLayer")
    }

    /// Handles view resize and DPI change.
    pub fn handle_resize(&self, new_size: NSSize) {
        let scale = self.window().map(|w| w.backingScaleFactor()).unwrap_or(2.0) as f32;
        self.metal_layer().setContentsScale(scale as f64);
        let w_px = (new_size.width as f32 * scale).round().max(1.0) as u32;
        let h_px = (new_size.height as f32 * scale).round().max(1.0) as u32;

        if let Ok(mut inner_guard) = self.ivars().inner.try_borrow_mut()
            && let Some(inner) = inner_guard.as_mut()
        {
            let bounds_h = new_size.height as f32;
            let max_scroll = (inner.total_height_dip - bounds_h).max(0.0);
            inner.scroll_y_dip = inner.scroll_y_dip.clamp(0.0, max_scroll);
            inner.grid_painter.set_dpi(scale);
            let _ = inner.backend.resize(w_px, h_px);
        }
        self.render();
        self.setNeedsDisplay(true);
    }

    /// Handles scroll wheel and trackpad scroll gestures.
    fn handle_scroll_wheel(&self, event: &NSEvent) {
        let raw_delta = event.scrollingDeltaY() as f32;
        let delta = if event.hasPreciseScrollingDeltas() {
            raw_delta
        } else if raw_delta != 0.0 {
            raw_delta * 20.0
        } else {
            event.deltaY() as f32 * 20.0
        };

        if let Ok(mut inner_guard) = self.ivars().inner.try_borrow_mut()
            && let Some(inner) = inner_guard.as_mut()
        {
            inner.scroll_y_dip -= delta;
            let bounds_h = self.bounds().size.height as f32;
            let max_scroll = (inner.total_height_dip - bounds_h).max(0.0);
            inner.scroll_y_dip = inner.scroll_y_dip.clamp(0.0, max_scroll);
        }
        self.render();
        self.setNeedsDisplay(true);
    }

    /// Renders all sections of the gallery on the Metal canvas.
    pub fn render(&self) {
        if let Ok(mut inner_guard) = self.ivars().inner.try_borrow_mut()
            && let Some(inner) = inner_guard.as_mut()
        {
            let scale = self.window().map(|w| w.backingScaleFactor()).unwrap_or(2.0) as f32;
            let bounds = self.bounds();
            let cw = bounds.size.width as f32;
            let top_y = -inner.scroll_y_dip;

            if let Ok(mut frame) = inner.backend.begin_frame(scale) {
                let canvas = frame.canvas();
                let [r, g, b, a] = inner.palette.canvas.to_rgba_f32(1.0);
                canvas.clear(Color { r, g, b, a });

                crate::viewer::sections::draw_primitives_page(
                    canvas,
                    &inner.fonts,
                    &inner.palette,
                    &inner.elevation_shadows,
                    cw,
                    top_y,
                );

                crate::viewer::widget_sections::draw_widgets_page(
                    canvas,
                    &inner.fonts,
                    &inner.palette,
                    &inner.elevation_shadows,
                    &mut inner.grid_painter,
                    &inner.sample,
                    cw,
                    top_y + crate::viewer::sections::calculate_total_height(),
                );

                crate::viewer::modal_sections::draw_modal_page(
                    canvas,
                    &inner.fonts,
                    &inner.palette,
                    &inner.elevation_shadows,
                    cw,
                    top_y
                        + crate::viewer::sections::calculate_total_height()
                        + crate::viewer::widget_sections::calculate_total_height(),
                );

                let _ = frame.end_frame();
            }
        }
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

    unsafe impl NSObjectProtocol for AppDelegate {}

    // SAFETY: the method below matches the NSApplicationDelegate selector's
    // signature.
    unsafe impl NSApplicationDelegate for AppDelegate {
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate_after_last_window_closed(&self, _app: &NSApplication) -> bool {
            true
        }
    }

    // SAFETY: the method below matches the NSWindowDelegate selector's
    // signature; the window holds its delegate weakly and `AppDelegate`
    // outlives it for the lifetime of the process.
    unsafe impl NSWindowDelegate for AppDelegate {
        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _notification: &NSNotification) {
            let app = NSApplication::sharedApplication(self.mtm());
            app.terminate(None);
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

/// Run the macOS native gallery viewer with AppKit and Metal.
pub fn run() -> Result<()> {
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| anyhow::anyhow!("noriba-gallery run must run on the main thread"))?;

    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);

    let delegate = AppDelegate::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1200.0, 800.0));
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

    window.setTitle(ns_string!("noriba gallery"));
    window.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

    let view = GalleryView::new(mtm, frame)?;
    window.setContentView(Some(view.as_super()));
    window.makeFirstResponder(Some(view.as_super()));

    window.center();
    window.makeKeyAndOrderFront(None);

    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);

    let content_size = window
        .contentView()
        .map(|v| v.bounds().size)
        .unwrap_or(frame.size);
    view.handle_resize(content_size);
    view.render();

    app.run();

    Ok(())
}
