// spike-02-metal-draw: NSView + CAMetalLayer + Metal red rectangle rendering,
// driven by CAMetalDisplayLink.
//
// Pass conditions:
//   1. Red rectangle draws in the window
//   2. Rectangle scales with window resize (and with Retina scale changes)
//   3. 60 FPS maintained (verified separately via Instruments.app — see notes.md)
//
// Builds directly on spike-01-nswindow's verified objc2 0.6.4 lifecycle
// pattern (single combined delegate class, `OnceCell<Retained<_>>` ivars
// instead of `Box::leak`, `MainThreadMarker` threaded through every Cocoa
// call, `.expect("<message>")` everywhere, no `.unwrap()`). This file adds a
// second `define_class!` type, `MetalView` (an `NSView` subclass), because
// CAMetalLayer integration needs the view to be backed by a `CAMetalLayer`
// instead of AppKit's default `CALayer`. `MetalView::new` pre-creates a
// `CAMetalLayer` and installs it via `-setLayer:` *before* calling
// `-setWantsLayer:YES`: Apple's documented pattern (see
// https://developer.apple.com/documentation/appkit/nsview#3020571 —
// "Providing Your Own Layer") is that when a layer is already attached,
// `-setWantsLayer:YES` uses it as-is instead of asking `-makeBackingLayer`
// (which consults `+layerClass`) to create a default one. This sidesteps a
// runtime failure this spike hit with the more commonly documented
// `+layerClass` class-method override: `#[unsafe(method(layerClass))]` in
// objc2 0.6.4's `define_class!` registers the override as an *instance*
// method regardless of the method having no `&self` receiver, so
// `-makeBackingLayer`'s call to the real Objective-C class method
// `+layerClass` never dispatches to it, and `self.layer()` came back as a
// plain `NSViewBackingLayer` — see notes.md's "Runtime fix" section for the
// full panic and investigation trail.
//
// Adaptation vs. the plan's Step 2/3 skeleton:
//   - The plan's vertex shader skeleton drew a 3-vertex fullscreen triangle;
//     pass condition (1) asks for a rectangle. `shaders/vertex.metal` bakes
//     a 4-vertex triangle strip instead (see that file's comment for why
//     TriangleStrip was chosen over 2 triangles / 6 vertices).
//   - `objc2-metal` / `objc2-quartz-core` resolved to 0.3.2 on crates.io
//     (the plan skeleton's Cargo.toml comment assumed ~0.2).
//   - `MTLDevice::newLibraryWithData_error` takes a `dispatch2::DispatchData`,
//     not a raw byte slice, so `dispatch2` was added as a direct dependency
//     (objc2-metal's "dispatch2" feature is default-on, but constructing the
//     value is our own code's job, not objc2-metal's).
//   - CAMetalDisplayLink's delegate callback is added to the *main* run loop
//     with `NSRunLoopCommonModes` (not `NSDefaultRunLoopMode`), so drawing
//     keeps happening while the user is actively dragging a window-resize
//     handle (`NSEventTrackingRunLoopMode` is one of the "common modes") —
//     required for pass condition (2) to actually be visible, not just
//     technically true between drags.

use std::cell::OnceCell;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, ClassType, DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSAutoresizingMaskOptions,
    NSBackingStoreType, NSView, NSWindow, NSWindowDelegate, NSWindowStyleMask,
};
use objc2_foundation::{
    MainThreadMarker, NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSRunLoop,
    NSRunLoopCommonModes, NSSize, ns_string,
};
use objc2_metal::{
    MTLClearColor, MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue,
    MTLCreateSystemDefaultDevice, MTLDevice, MTLLibrary, MTLLoadAction, MTLPixelFormat,
    MTLPrimitiveType, MTLRenderCommandEncoder, MTLRenderPassDescriptor,
    MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLStoreAction,
};
use objc2_quartz_core::{
    CAMetalDisplayLink, CAMetalDisplayLinkDelegate, CAMetalDisplayLinkUpdate, CAMetalDrawable,
    CAMetalLayer,
};

// The metallib compiled by build.rs (`xcrun -sdk macosx metal` + `metallib`,
// see build.rs) from shaders/{vertex,fragment}.metal. Embedding it means the
// binary has no runtime file dependency on the shader sources or the OUT_DIR
// path they were compiled into.
const METALLIB_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/default.metallib"));

// ---------------------------------------------------------------------------
// MetalView: an NSView subclass whose backing layer is a CAMetalLayer.
// ---------------------------------------------------------------------------

#[derive(Debug)]
struct MetalViewIvars {
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    // Set exactly once, from `start_display_link`, after `self` already has a
    // stable address (CAMetalDisplayLink holds a weak reference to its
    // delegate, so this must not run before `self` is a real, addressable
    // instance).
    display_link: OnceCell<Retained<CAMetalDisplayLink>>,
}

define_class!(
    // SAFETY:
    // - NSView has no subclassing requirements beyond what's overridden here.
    // - `MetalView` does not implement `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = MetalViewIvars]
    #[derive(Debug)]
    struct MetalView;

    unsafe impl NSObjectProtocol for MetalView {}

    impl MetalView {
        // Fires on every live-resize tick (not just at drag end), which is
        // exactly the hook needed to keep `drawableSize` tracking the view's
        // pixel size for pass condition (2).
        #[unsafe(method(setFrameSize:))]
        fn __set_frame_size(&self, new_size: NSSize) {
            // SAFETY: forwarding to NSView's own `setFrameSize:` with the
            // same argument the runtime already validated for us; required
            // so normal AppKit layout bookkeeping still happens.
            let _: () = unsafe { msg_send![super(self), setFrameSize: new_size] };
            self.sync_drawable_size();
        }

        // Fires when the view moves to a screen with a different
        // `backingScaleFactor` (e.g. dragged between a Retina and a
        // non-Retina display) without necessarily changing its point size —
        // `setFrameSize:` alone would miss this case.
        #[unsafe(method(viewDidChangeBackingProperties))]
        fn __view_did_change_backing_properties(&self) {
            // SAFETY: no-argument override forwarding to NSView's own hook.
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.sync_drawable_size();
        }
    }

    unsafe impl CAMetalDisplayLinkDelegate for MetalView {
        #[unsafe(method(metalDisplayLink:needsUpdate:))]
        fn metal_display_link_needs_update(
            &self,
            _link: &CAMetalDisplayLink,
            update: &CAMetalDisplayLinkUpdate,
        ) {
            self.render(update);
        }
    }
);

impl MetalView {
    fn new(
        mtm: MainThreadMarker,
        frame: NSRect,
        device: &ProtocolObject<dyn MTLDevice>,
        queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
        pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(MetalViewIvars {
            queue,
            pipeline,
            display_link: OnceCell::new(),
        });
        // SAFETY: `initWithFrame:` is NSView's designated initializer; `this`
        // is freshly allocated and `frame` is a valid, finite NSRect.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };

        // Pre-create the CAMetalLayer and install it via `-setLayer:` before
        // `-setWantsLayer:YES` (see the header comment above for why this
        // ordering matters). `setLayer:` takes `&CALayer`; `CAMetalLayer`
        // derefs to its superclass, so `&metal_layer` coerces automatically.
        let metal_layer = CAMetalLayer::new();
        this.setLayer(Some(&metal_layer));
        this.setWantsLayer(true);

        let layer = this.metal_layer();
        layer.setDevice(Some(device));
        layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        // The view never draws through AppKit's own compositing path (only
        // through the Metal render pass below), so framebufferOnly can stay
        // at its default `true` — this is also required for
        // `presentDrawable:` to be efficient.
        layer.setFramebufferOnly(true);
        this.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );

        this.sync_drawable_size();
        this
    }

    /// Downcasts `self.layer()` back to `CAMetalLayer`. Valid to call any
    /// time after `MetalView::new` has run, because `new` installs a
    /// `CAMetalLayer` via `-setLayer:` before `-setWantsLayer:YES`, so
    /// AppKit never needs to fall back to `-makeBackingLayer`. The
    /// downcast `.expect()` is kept as a defensive assertion in case some
    /// future change (e.g. AppKit replacing the layer on a theme /
    /// screen change) ever violates that invariant.
    fn metal_layer(&self) -> Retained<CAMetalLayer> {
        self.layer()
            .expect("setLayer(Some(&metal_layer)) must run before metal_layer() is called")
            .downcast::<CAMetalLayer>()
            .expect("MetalView's installed layer must remain a CAMetalLayer")
    }

    /// Retina-correct drawable size: `view.bounds.size` is in points, but the
    /// layer's drawable (and the render target it backs) must be sized in
    /// pixels, i.e. multiplied by `NSWindow.backingScaleFactor`.
    fn sync_drawable_size(&self) {
        let scale = self
            .window()
            .map(|window| window.backingScaleFactor())
            .unwrap_or(1.0);
        let bounds = self.bounds().size;
        let drawable_size = NSSize::new(bounds.width * scale, bounds.height * scale);
        self.metal_layer().setDrawableSize(drawable_size);
    }

    /// Starts the 60 Hz (or ProMotion-rate) draw loop. Must be called after
    /// `self` has its final address (i.e. after `MetalView::new` returns),
    /// since `CAMetalDisplayLink` stores its delegate as a weak reference.
    fn start_display_link(&self) {
        let layer = self.metal_layer();
        // SAFETY: `CAMetalDisplayLink::alloc()` has no main-thread
        // requirement of its own (the type is plain `AnyThread`); calling it
        // here (on the main thread, inside `applicationDidFinishLaunching:`)
        // is safe regardless.
        let link = CAMetalDisplayLink::initWithMetalLayer(CAMetalDisplayLink::alloc(), &layer);
        link.setDelegate(Some(ProtocolObject::from_ref(self)));
        let run_loop = NSRunLoop::mainRunLoop();
        // SAFETY: `run_loop` is the main run loop (valid for the process's
        // entire lifetime) and `NSRunLoopCommonModes` is a valid, static
        // mode constant; this is the documented way to register a
        // display-link-style callback source.
        unsafe { link.addToRunLoop_forMode(&run_loop, NSRunLoopCommonModes) };
        self.ivars()
            .display_link
            .set(link)
            .expect("start_display_link must only be called once per MetalView");
    }

    /// One frame: acquire the display-link-synced drawable, build a render
    /// pass that clears to the background color and draws the red rectangle
    /// via the compiled pipeline, then present + commit.
    fn render(&self, update: &CAMetalDisplayLinkUpdate) {
        let drawable = update.drawable();
        let texture = drawable.texture();

        let pass_descriptor = MTLRenderPassDescriptor::renderPassDescriptor();
        // SAFETY: index 0 is always a valid color attachment slot on a
        // freshly created MTLRenderPassDescriptor (it supports up to 8).
        let color_attachment = unsafe {
            pass_descriptor
                .colorAttachments()
                .objectAtIndexedSubscript(0)
        };
        color_attachment.setTexture(Some(&texture));
        color_attachment.setLoadAction(MTLLoadAction::Clear);
        color_attachment.setStoreAction(MTLStoreAction::Store);
        color_attachment.setClearColor(MTLClearColor {
            red: 0.05,
            green: 0.05,
            blue: 0.08,
            alpha: 1.0,
        });

        let command_buffer = self
            .ivars()
            .queue
            .commandBuffer()
            .expect("MTLCommandQueue::commandBuffer must succeed while the queue is alive");
        let encoder = command_buffer
            .renderCommandEncoderWithDescriptor(&pass_descriptor)
            .expect("renderCommandEncoderWithDescriptor must succeed given a bound color texture");
        encoder.setRenderPipelineState(&self.ivars().pipeline);
        // SAFETY: vertexCount (4) matches the fixed-size position array
        // baked into vertex.metal's `vertex_main`; no vertex buffer is bound
        // since the shader only indexes by `vertex_id`.
        unsafe {
            encoder.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::TriangleStrip, 0, 4);
        }
        encoder.endEncoding();

        command_buffer.presentDrawable(drawable.as_ref());
        command_buffer.commit();
    }
}

// ---------------------------------------------------------------------------
// AppDelegate: NSApplicationDelegate + NSWindowDelegate (spike-01 pattern).
// ---------------------------------------------------------------------------

struct AppDelegateIvars {
    window: OnceCell<Retained<NSWindow>>,
    metal_view: OnceCell<Retained<MetalView>>,
}

define_class!(
    // SAFETY:
    // - The superclass NSObject does not have any subclassing requirements.
    // - `AppDelegate` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = AppDelegateIvars]
    struct AppDelegate;

    unsafe impl NSObjectProtocol for AppDelegate {}

    unsafe impl NSApplicationDelegate for AppDelegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _notification: &NSNotification) {
            println!("[spike-02] applicationDidFinishLaunching");
            println!("[spike-02] metallib size: {} bytes", METALLIB_BYTES.len());
            let mtm = self.mtm();

            let frame = NSRect::new(NSPoint::new(100.0, 100.0), NSSize::new(800.0, 600.0));
            let style = NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::Miniaturizable
                | NSWindowStyleMask::Resizable;

            // SAFETY: `initWithContentRect_styleMask_backing_defer` requires
            // a freshly allocated NSWindow and a valid style mask, both of
            // which hold here.
            let window = unsafe {
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    NSWindow::alloc(mtm),
                    frame,
                    style,
                    NSBackingStoreType::Buffered,
                    false,
                )
            };
            // SAFETY: disable auto-release-on-close since the window's
            // lifetime is managed via the `window` ivar (no window
            // controller is used).
            unsafe { window.setReleasedWhenClosed(false) };

            window.setTitle(ns_string!("spike-02 CAMetalLayer + Metal"));
            window.center();
            window.setDelegate(Some(ProtocolObject::from_ref(self)));

            // --- Metal device / shader pipeline setup ---
            let device = MTLCreateSystemDefaultDevice()
                .expect("no Metal-capable GPU found — MTLCreateSystemDefaultDevice returned nil");
            println!("[spike-02] GPU device: {}", *device.name());

            let queue = device
                .newCommandQueue()
                .expect("MTLDevice::newCommandQueue must succeed for a valid device");

            let library_data = dispatch2::DispatchData::from_static_bytes(METALLIB_BYTES);
            let library = device.newLibraryWithData_error(&library_data).expect(
                "embedded default.metallib failed to load — see build.rs shader compile step",
            );

            let vertex_fn = library
                .newFunctionWithName(ns_string!("vertex_main"))
                .expect("vertex_main function missing from compiled metallib");
            let fragment_fn = library
                .newFunctionWithName(ns_string!("fragment_main"))
                .expect("fragment_main function missing from compiled metallib");

            let pipeline_descriptor = MTLRenderPipelineDescriptor::new();
            pipeline_descriptor.setVertexFunction(Some(&vertex_fn));
            pipeline_descriptor.setFragmentFunction(Some(&fragment_fn));
            // SAFETY: index 0 is always a valid color attachment slot on a
            // freshly created MTLRenderPipelineDescriptor.
            let color_attachment = unsafe {
                pipeline_descriptor
                    .colorAttachments()
                    .objectAtIndexedSubscript(0)
            };
            color_attachment.setPixelFormat(MTLPixelFormat::BGRA8Unorm);

            let pipeline_state = device
                .newRenderPipelineStateWithDescriptor_error(&pipeline_descriptor)
                .expect("render pipeline state compilation failed");

            // --- Content view wiring ---
            let metal_view = MetalView::new(
                mtm,
                NSRect::new(NSPoint::new(0.0, 0.0), frame.size),
                &device,
                queue,
                pipeline_state,
            );
            window.setContentView(Some(metal_view.as_super()));
            // `setContentView:` immediately resizes the view to the window's
            // actual content rect, which should already retrigger
            // `setFrameSize:` (and therefore `sync_drawable_size`) — this
            // extra call is a cheap, idempotent belt-and-braces in case that
            // resize is ever a no-op (e.g. content rect == the frame passed
            // to `MetalView::new` above).
            metal_view.sync_drawable_size();
            metal_view.start_display_link();

            window.makeKeyAndOrderFront(None);

            self.ivars()
                .window
                .set(window)
                .expect("applicationDidFinishLaunching must fire exactly once");
            self.ivars()
                .metal_view
                .set(metal_view)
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

    unsafe impl NSWindowDelegate for AppDelegate {
        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _notification: &NSNotification) {
            println!("[spike-02] windowWillClose -> NSApp.terminate:");
            let app = NSApplication::sharedApplication(self.mtm());
            app.terminate(None);
        }

        // Diagnostic only (mirrors spike-01's windowDidResize logging); the
        // actual drawableSize sync happens inside MetalView::setFrameSize:,
        // which AppKit's autoresizing already drives independently of this
        // notification.
        #[unsafe(method(windowDidResize:))]
        fn window_did_resize(&self, _notification: &NSNotification) {
            let metal_view = self
                .ivars()
                .metal_view
                .get()
                .expect("metal_view ivar must be set before any resize event can fire");
            let size = metal_view.bounds().size;
            println!(
                "[spike-02] windowDidResize: {}x{} pt",
                size.width, size.height
            );
        }
    }
);

impl AppDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(AppDelegateIvars {
            window: OnceCell::new(),
            metal_view: OnceCell::new(),
        });
        // SAFETY: the signature of `NSObject`'s `init` method is correct.
        unsafe { msg_send![super(this), init] }
    }
}

fn main() {
    let mtm = MainThreadMarker::new().expect("spike-02-metal-draw must run on the main thread");

    let app = NSApplication::sharedApplication(mtm);
    let delegate = AppDelegate::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

    app.run();
}
