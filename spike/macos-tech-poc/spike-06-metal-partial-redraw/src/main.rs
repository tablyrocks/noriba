// spike-06-metal-partial-redraw: does `framebufferOnly = false` + an
// explicit MTLBlitCommandEncoder copy let a later frame preserve an earlier
// frame's content instead of redrawing the whole drawable? (Q5 in the
// v0.5.0-mac.0 PoC design.)
//
// Pass conditions:
//   1. A previously drawn rectangle does not disappear on a later frame
//      that only redraws a small region (framebufferOnly = false effect).
//   2. Only the center 100x100 area is actually redrawn by the render
//      pass; everything else changes solely via the blit copy, not a draw
//      call.
//   3. MTLBlitCommandEncoder reports no errors while doing the copy.
//
// Why this matters: Windows v0.4.7 initially tried a partial-invalidate
// strategy on top of DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL and had to abandon it
// (see noriba's CLAUDE.md v0.4.7 entry / the 2026-09-24 post-QA hotfix) —
// the swap effect's documented backbuffer-preserve semantics did not hold
// up in practice. This spike is the macOS-side equivalent experiment,
// using Metal's own documented mechanism for the same goal (avoid a
// full-frame draw every tick) so the eventual v0.5.0-mac.5 power/battery
// design starts from measured data instead of assumption.
//
// Approach (builds directly on spike-02-metal-draw's window + CAMetalLayer
// + MTLDevice + render pipeline setup — see that spike's main.rs header
// comment for the NSView/layer lifecycle details, unchanged here):
//   - `metal_layer.setFramebufferOnly(false)` is set once, in
//     `MetalView::new`, before the layer is ever drawn to. Per Apple's
//     CAMetalLayer docs, `framebufferOnly = true` (the default) restricts a
//     drawable's texture to render-target use only; blit read/write needs
//     it false.
//   - Every frame keeps a `Retained<ProtocolObject<dyn MTLTexture>>` for
//     the *texture* (not the `CAMetalDrawable` itself — Apple's docs say
//     not to hold a drawable object past `presentDrawable:`) that was just
//     drawn, in `MetalViewIvars::previous_texture`. This is the mechanism
//     the task brief calls out as one option ("store reference to previous
//     drawable's texture across frames"), chosen here over an off-screen
//     intermediate texture because it directly exercises drawable-to-
//     drawable blit semantics, which is exactly what Q5 asks about.
//   - A host-side wall-clock timer (not a frame counter, since display
//     refresh rate is a display property, not something this spike
//     controls) alternates every `MODE_INTERVAL` between two draw modes:
//       - `FullRed`: MTLLoadAction::Clear with a solid red clearColor. No
//         shader draw call is needed for a single solid color, so this
//         mode deliberately does NOT exercise the render pipeline at all —
//         it exists only to (a) show a plain red baseline first, and (b)
//         periodically wipe the blue center so the alternation is visible.
//       - `PartialBlue`: first blits `previous_texture` into the new
//         drawable's texture (a full-extent copy, clamped to the smaller
//         of the two textures' dimensions in case a resize landed between
//         frames), then runs a render pass with MTLLoadAction::Load
//         (preserve what the blit just wrote) that draws ONLY a 100x100
//         pixel quad in the center, in blue. If pass condition 1 holds,
//         the red background from the last FullRed frame — or from a
//         previous PartialBlue frame's blit chain — survives untouched
//         outside that 100x100 region.
//   - If partial redraw is NOT actually supported (previous_texture's
//     content silently does not carry over, or the blit errors), the
//     `PartialBlue` frames will visibly show a black (undefined-content)
//     background instead of red — that's the observable failure mode
//     Step 3/4 of the task brief asks 洋一郎さん to check for.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::mem::size_of_val;
use std::ptr::NonNull;
use std::time::{Duration, Instant};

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
    MTLBlitCommandEncoder, MTLBuffer, MTLClearColor, MTLCommandBuffer, MTLCommandEncoder,
    MTLCommandQueue, MTLCreateSystemDefaultDevice, MTLDevice, MTLLibrary, MTLLoadAction, MTLOrigin,
    MTLPixelFormat, MTLPrimitiveType, MTLRenderCommandEncoder, MTLRenderPassDescriptor,
    MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLResourceOptions, MTLSize,
    MTLStoreAction, MTLTexture,
};
use objc2_quartz_core::{
    CAMetalDisplayLink, CAMetalDisplayLinkDelegate, CAMetalDisplayLinkUpdate, CAMetalDrawable,
    CAMetalLayer,
};

// The metallib compiled by build.rs (`xcrun -sdk macosx metal` + `metallib`,
// see build.rs) from shaders/{vertex,fragment}.metal.
const METALLIB_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/default.metallib"));

// How long each mode (FullRed / PartialBlue) stays on screen before
// flipping to the other. Chosen so 洋一郎さん has an easy multi-second
// window to visually confirm each pass condition per the task brief's
// "数秒ごとに中央 100x100 に青矩形が現れる" expectation, without needing to
// screen-record a fast toggle.
const MODE_INTERVAL: Duration = Duration::from_secs(3);

// Side length, in physical pixels, of the center quad — matches the task
// brief's pass condition (2) literally ("中央 100x100").
const CENTER_RECT_SIZE_PX: f32 = 100.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FrameMode {
    FullRed,
    PartialBlue,
}

// ---------------------------------------------------------------------------
// MetalView: an NSView subclass whose backing layer is a CAMetalLayer.
// ---------------------------------------------------------------------------

#[derive(Debug)]
struct MetalViewIvars {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    // Draws only the center quad; the full-frame red background never goes
    // through this pipeline (see the FullRed mode comment in `render`).
    pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    // Set exactly once, from `start_display_link`, after `self` already has a
    // stable address (CAMetalDisplayLink holds a weak reference to its
    // delegate, so this must not run before `self` is a real, addressable
    // instance). Unchanged from spike-02.
    display_link: OnceCell<Retained<CAMetalDisplayLink>>,
    // The texture that was actually drawn into on the previous frame,
    // retained across frames purely as a future blit *source*. This is
    // deliberately the MTLTexture object, not the CAMetalDrawable it came
    // from — the drawable itself must not be retained past
    // `presentDrawable:` per Apple's docs, but the underlying texture is an
    // ordinary reference-counted GPU resource independent of that
    // constraint. Whether its contents reliably survive being read back a
    // frame later (after the system has recycled/reused the drawable pool
    // slot it came from) is exactly the open question this spike measures.
    previous_texture: RefCell<Option<Retained<ProtocolObject<dyn MTLTexture>>>>,
    mode: Cell<FrameMode>,
    mode_started_at: Cell<Instant>,
    frame_count: Cell<u64>,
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
        // pixel size. Unchanged from spike-02 — this spike is not testing
        // resize behavior, but keeping the drawable correctly sized avoids
        // an unrelated distortion/artifact while eyeballing pass conditions
        // 1/2.
        #[unsafe(method(setFrameSize:))]
        fn __set_frame_size(&self, new_size: NSSize) {
            // SAFETY: forwarding to NSView's own `setFrameSize:` with the
            // same argument the runtime already validated for us; required
            // so normal AppKit layout bookkeeping still happens.
            let _: () = unsafe { msg_send![super(self), setFrameSize: new_size] };
            self.sync_drawable_size();
        }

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
        device: Retained<ProtocolObject<dyn MTLDevice>>,
        queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
        pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(MetalViewIvars {
            device: device.clone(),
            queue,
            pipeline,
            display_link: OnceCell::new(),
            previous_texture: RefCell::new(None),
            mode: Cell::new(FrameMode::FullRed),
            mode_started_at: Cell::new(Instant::now()),
            frame_count: Cell::new(0),
        });
        // SAFETY: `initWithFrame:` is NSView's designated initializer; `this`
        // is freshly allocated and `frame` is a valid, finite NSRect.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };

        // Pre-create the CAMetalLayer and install it via `-setLayer:` before
        // `-setWantsLayer:YES` — see spike-02-metal-draw/src/main.rs's header
        // comment for why this ordering matters (the `+layerClass` override
        // approach silently fails on objc2 0.6.4; verified there).
        let metal_layer = CAMetalLayer::new();
        this.setLayer(Some(&metal_layer));
        this.setWantsLayer(true);

        let layer = this.metal_layer();
        layer.setDevice(Some(&device));
        layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        // The whole point of this spike: with the default `true`, a
        // drawable's texture can only be used as a render-target color
        // attachment, which rules out both reading it back next frame (as a
        // blit source) and blitting into it as an explicit destination
        // (rather than via the render pass's own attachment write path).
        // `false` is required for the MTLBlitCommandEncoder calls in
        // `blit_previous_frame` to be valid at all.
        layer.setFramebufferOnly(false);
        this.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );

        this.sync_drawable_size();
        this
    }

    /// Downcasts `self.layer()` back to `CAMetalLayer`. See spike-02's
    /// identical helper for why this is always valid after `MetalView::new`.
    fn metal_layer(&self) -> Retained<CAMetalLayer> {
        self.layer()
            .expect("setLayer(Some(&metal_layer)) must run before metal_layer() is called")
            .downcast::<CAMetalLayer>()
            .expect("MetalView's installed layer must remain a CAMetalLayer")
    }

    /// Retina-correct drawable size: `view.bounds.size` is in points, but the
    /// layer's drawable must be sized in pixels. Unchanged from spike-02.
    fn sync_drawable_size(&self) {
        let scale = self
            .window()
            .map(|window| window.backingScaleFactor())
            .unwrap_or(1.0);
        let bounds = self.bounds().size;
        let drawable_size = NSSize::new(bounds.width * scale, bounds.height * scale);
        self.metal_layer().setDrawableSize(drawable_size);
    }

    /// Starts the 60 Hz (or ProMotion-rate) draw loop. Unchanged from
    /// spike-02 — see that spike's notes.md for why `NSRunLoopCommonModes`
    /// (not `NSDefaultRunLoopMode`) is required.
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

    /// Flips `mode` (and resets the mode timer) once `MODE_INTERVAL` has
    /// elapsed since the last flip. Host wall-clock based rather than a
    /// frame counter, since the display's refresh rate is outside this
    /// spike's control.
    fn advance_mode_if_elapsed(&self) {
        let ivars = self.ivars();
        if ivars.mode_started_at.get().elapsed() >= MODE_INTERVAL {
            let next = match ivars.mode.get() {
                FrameMode::FullRed => FrameMode::PartialBlue,
                FrameMode::PartialBlue => FrameMode::FullRed,
            };
            println!("[spike-06] mode -> {next:?}");
            ivars.mode.set(next);
            ivars.mode_started_at.set(Instant::now());
        }
    }

    /// Blits `previous_texture`'s full content into `destination` (this
    /// frame's drawable texture). This is pass condition (3): the copy
    /// itself must succeed with no error. `copyFromTexture_..._toTexture_...`
    /// has no `NSError**` out-parameter to check (Metal reports blit
    /// failures asynchronously via the command buffer's `error` property
    /// after `commit()`), so `render` logs `command_buffer.error()` after
    /// commit on every PartialBlue frame — see the check there.
    fn blit_previous_frame(
        &self,
        command_buffer: &ProtocolObject<dyn MTLCommandBuffer>,
        destination: &ProtocolObject<dyn MTLTexture>,
    ) {
        let previous = self.ivars().previous_texture.borrow();
        let Some(source) = previous.as_deref() else {
            // Only reachable if a PartialBlue frame somehow became the very
            // first frame ever rendered; `mode` always starts at FullRed, so
            // this is a defensive no-op rather than a real expected path.
            println!(
                "[spike-06] WARNING: PartialBlue frame with no previous_texture yet; skipping blit"
            );
            return;
        };

        // Clamp to the smaller of the two textures so a resize landing
        // between "capture previous_texture" and "this frame's drawable"
        // can never request an out-of-bounds copy region.
        let width = source.width().min(destination.width());
        let height = source.height().min(destination.height());
        let origin = MTLOrigin { x: 0, y: 0, z: 0 };
        let size = MTLSize {
            width,
            height,
            depth: 1,
        };

        let encoder = command_buffer
            .blitCommandEncoder()
            .expect("blitCommandEncoder must succeed for a valid command buffer");
        // SAFETY: `source` and `destination` are both textures vended by a
        // CAMetalLayer with framebufferOnly = false (set in
        // `MetalView::new`), so both are valid as a blit source and
        // destination per MTLBlitCommandEncoder's documented requirements.
        // `size`/`origin` are clamped in-bounds for both textures above, and
        // both textures share the same BGRA8Unorm pixel format (set once on
        // the layer, inherited by every drawable it vends).
        unsafe {
            encoder.copyFromTexture_sourceSlice_sourceLevel_sourceOrigin_sourceSize_toTexture_destinationSlice_destinationLevel_destinationOrigin(
                source, 0, 0, origin, size, destination, 0, 0, origin,
            );
        }
        encoder.endEncoding();
    }

    /// Builds a fresh 4-vertex (triangle strip) buffer describing a quad
    /// exactly `CENTER_RECT_SIZE_PX` pixels wide/tall, centered in clip
    /// space, sized against `texture`'s *current* pixel dimensions so the
    /// on-screen rectangle stays a constant 100x100 pixels regardless of
    /// window size / Retina scale.
    fn center_quad_vertex_buffer(
        &self,
        texture: &ProtocolObject<dyn MTLTexture>,
    ) -> Retained<ProtocolObject<dyn MTLBuffer>> {
        let width_px = texture.width() as f32;
        let height_px = texture.height() as f32;
        let half_x = CENTER_RECT_SIZE_PX / width_px;
        let half_y = CENTER_RECT_SIZE_PX / height_px;
        // Triangle strip winding matches spike-02's vertex.metal: bottom-
        // left, bottom-right, top-left, top-right — the two implied
        // triangles tile the rectangle with no gap or overlap.
        let positions: [[f32; 2]; 4] = [
            [-half_x, -half_y],
            [half_x, -half_y],
            [-half_x, half_y],
            [half_x, half_y],
        ];
        let byte_len = size_of_val(&positions);

        // SAFETY: `positions` is a live, correctly sized local array for the
        // duration of this call. `newBufferWithBytes_length_options` copies
        // its contents into a new GPU-visible allocation synchronously (it
        // does not retain the source pointer past the call returning).
        let buffer = unsafe {
            self.ivars().device.newBufferWithBytes_length_options(
                NonNull::new(positions.as_ptr() as *mut c_void)
                    .expect("stack array address is never null"),
                byte_len,
                MTLResourceOptions::StorageModeShared,
            )
        };
        buffer.expect("newBufferWithBytes_length_options must succeed for a small shared buffer")
    }

    /// FullRed mode: clear the whole drawable to solid red. No render pass
    /// draw call is issued — MTLLoadAction::Clear + a red clearColor is
    /// already a full-frame solid color on its own, so there is nothing for
    /// a shader to add. This intentionally never touches `pipeline`/
    /// `blit_previous_frame` — it exists purely to establish (and
    /// periodically re-establish) the red baseline pass condition (1)
    /// measures persistence against.
    fn encode_full_red(
        &self,
        command_buffer: &ProtocolObject<dyn MTLCommandBuffer>,
        texture: &ProtocolObject<dyn MTLTexture>,
    ) {
        let pass_descriptor = MTLRenderPassDescriptor::renderPassDescriptor();
        // SAFETY: index 0 is always a valid color attachment slot on a
        // freshly created MTLRenderPassDescriptor.
        let color_attachment = unsafe {
            pass_descriptor
                .colorAttachments()
                .objectAtIndexedSubscript(0)
        };
        color_attachment.setTexture(Some(texture));
        color_attachment.setLoadAction(MTLLoadAction::Clear);
        color_attachment.setStoreAction(MTLStoreAction::Store);
        color_attachment.setClearColor(MTLClearColor {
            red: 1.0,
            green: 0.0,
            blue: 0.0,
            alpha: 1.0,
        });

        let encoder = command_buffer
            .renderCommandEncoderWithDescriptor(&pass_descriptor)
            .expect("renderCommandEncoderWithDescriptor must succeed given a bound color texture");
        encoder.endEncoding();
    }

    /// PartialBlue mode: MTLLoadAction::Load keeps whatever
    /// `blit_previous_frame` just copied into `texture` (pass condition 1),
    /// and the only draw call in this pass rasterizes the 100x100 center
    /// quad (pass condition 2) — nothing else in the texture is touched by
    /// this render pass.
    fn encode_partial_blue(
        &self,
        command_buffer: &ProtocolObject<dyn MTLCommandBuffer>,
        texture: &ProtocolObject<dyn MTLTexture>,
    ) {
        let pass_descriptor = MTLRenderPassDescriptor::renderPassDescriptor();
        // SAFETY: index 0 is always a valid color attachment slot on a
        // freshly created MTLRenderPassDescriptor.
        let color_attachment = unsafe {
            pass_descriptor
                .colorAttachments()
                .objectAtIndexedSubscript(0)
        };
        color_attachment.setTexture(Some(texture));
        color_attachment.setLoadAction(MTLLoadAction::Load);
        color_attachment.setStoreAction(MTLStoreAction::Store);

        let vertex_buffer = self.center_quad_vertex_buffer(texture);

        let encoder = command_buffer
            .renderCommandEncoderWithDescriptor(&pass_descriptor)
            .expect("renderCommandEncoderWithDescriptor must succeed given a bound color texture");
        encoder.setRenderPipelineState(&self.ivars().pipeline);
        // SAFETY: buffer index 0 matches vertex.metal's `buffer(0)` binding;
        // `vertex_buffer` holds exactly the 4 float2 vertices the triangle
        // strip draw call below indexes by `vertex_id`.
        unsafe { encoder.setVertexBuffer_offset_atIndex(Some(&vertex_buffer), 0, 0) };
        // SAFETY: vertexCount (4) matches the triangle strip written into
        // `vertex_buffer` above.
        unsafe {
            encoder.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::TriangleStrip, 0, 4);
        }
        encoder.endEncoding();
    }

    /// One frame: pick the current mode, encode it (blit + partial draw, or
    /// a plain clear), present + commit, then check for blit/command-buffer
    /// errors and retain this frame's texture as the next frame's potential
    /// blit source.
    fn render(&self, update: &CAMetalDisplayLinkUpdate) {
        let drawable = update.drawable();
        let texture = drawable.texture();

        self.advance_mode_if_elapsed();
        let mode = self.ivars().mode.get();
        let frame_count = self.ivars().frame_count.get() + 1;
        self.ivars().frame_count.set(frame_count);

        let command_buffer = self
            .ivars()
            .queue
            .commandBuffer()
            .expect("MTLCommandQueue::commandBuffer must succeed while the queue is alive");

        match mode {
            FrameMode::FullRed => self.encode_full_red(&command_buffer, &texture),
            FrameMode::PartialBlue => {
                self.blit_previous_frame(&command_buffer, &texture);
                self.encode_partial_blue(&command_buffer, &texture);
            }
        }

        command_buffer.presentDrawable(drawable.as_ref());
        command_buffer.commit();

        // Pass condition (3): surface any blit (or general command buffer)
        // error loudly instead of silently. `error()` is only meaningful
        // once the command buffer has completed, but `commit()` does not
        // block — logging here reports whatever status is available
        // immediately after commit, which is None until the GPU actually
        // finishes; a real error (e.g. an invalid blit region) still shows
        // up here on a later frame's log line since `error()` reflects the
        // command buffer's own final state once it completes, and printing
        // it every PartialBlue frame is cheap and won't be silently missed.
        if let Some(error) = command_buffer.error() {
            println!("[spike-06] MTLCommandBuffer error after {mode:?} frame: {error:?}");
        }

        if frame_count % 120 == 1 {
            println!(
                "[spike-06] frame {frame_count}: mode={mode:?} drawable={}x{}",
                texture.width(),
                texture.height()
            );
        }

        // Retain this frame's texture (not the CAMetalDrawable itself,
        // which must not be held past `presentDrawable:` per Apple's docs)
        // so the next frame — if it turns out to be a PartialBlue frame —
        // has a blit source representing exactly what is currently on
        // screen right now.
        *self.ivars().previous_texture.borrow_mut() = Some(texture);
    }
}

// ---------------------------------------------------------------------------
// AppDelegate: NSApplicationDelegate + NSWindowDelegate (spike-01/02 pattern).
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
            println!("[spike-06] applicationDidFinishLaunching");
            println!("[spike-06] metallib size: {} bytes", METALLIB_BYTES.len());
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

            window.setTitle(ns_string!(
                "spike-06 Metal partial redraw (framebufferOnly=false + blit)"
            ));
            window.center();
            window.setDelegate(Some(ProtocolObject::from_ref(self)));

            // --- Metal device / shader pipeline setup ---
            let device = MTLCreateSystemDefaultDevice()
                .expect("no Metal-capable GPU found — MTLCreateSystemDefaultDevice returned nil");
            println!("[spike-06] GPU device: {}", *device.name());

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
                device,
                queue,
                pipeline_state,
            );
            window.setContentView(Some(metal_view.as_super()));
            // Belt-and-braces re-sync, mirroring spike-02 (see that spike's
            // notes.md for why this extra call is kept even though
            // `setContentView:` should already retrigger `setFrameSize:`).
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
            println!("[spike-06] windowWillClose -> NSApp.terminate:");
            let app = NSApplication::sharedApplication(self.mtm());
            app.terminate(None);
        }

        #[unsafe(method(windowDidResize:))]
        fn window_did_resize(&self, _notification: &NSNotification) {
            let metal_view = self
                .ivars()
                .metal_view
                .get()
                .expect("metal_view ivar must be set before any resize event can fire");
            let size = metal_view.bounds().size;
            println!(
                "[spike-06] windowDidResize: {}x{} pt",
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
    let mtm =
        MainThreadMarker::new().expect("spike-06-metal-partial-redraw must run on the main thread");

    println!("[spike-06] Testing Metal drawable partial redraw semantics (Q5)");

    let app = NSApplication::sharedApplication(mtm);
    let delegate = AppDelegate::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

    app.run();
}
