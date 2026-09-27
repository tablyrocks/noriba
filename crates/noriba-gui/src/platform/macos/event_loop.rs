//! NSApplication / NSWindow / NSView event loop (v0.5.0-mac.2).
//!
//! Implementation contract (mac.0 spikes 01/02):
//! - Use `NSView` + `CAMetalLayer`, not `MTKView`.
//! - Call `setLayer:` BEFORE `setWantsLayer:YES` (layer-hosting view);
//!   overriding `+layerClass` does not work in objc2 0.6.4 (fix f5a11d2).
//! - `define_class!` ivars live in a separate struct (`#[ivars = X]`),
//!   accessed via `self.ivars()`.
//! - Take `MainThreadMarker` once in `main`; the App owns the
//!   `Retained<NSWindow>` rather than a global `OnceCell`.

use std::cell::RefCell;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{ClassType, DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSAutoresizingMaskOptions,
    NSBackingStoreType, NSEvent, NSEventModifierFlags, NSTextInputClient, NSView, NSWindow,
    NSWindowDelegate, NSWindowStyleMask,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSAttributedString, NSAttributedStringKey, NSNotFound,
    NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRange, NSRect, NSSize, NSString,
    NSUInteger, ns_string,
};
use objc2_quartz_core::CAMetalLayer;

use noriba_config::Config;
use noriba_pty::{NativePty, Pty, PtySpec, WakeFn};
use noriba_render::grid::GridPainter;
use noriba_render::metal::MetalBackend;
use noriba_render::{RenderBackend, RenderFrame};
use noriba_terminal::Terminal;

/// Extracts the plain-text contents of the `string` argument that
/// `NSTextInputClient` methods receive (either `NSString` or `NSAttributedString`).
/// Falls back to an empty string without panicking if an unexpected type is passed.
pub(crate) fn ns_object_to_string(string: &AnyObject) -> String {
    if let Some(attributed) = string.downcast_ref::<NSAttributedString>() {
        return attributed.string().to_string();
    }
    if let Some(plain) = string.downcast_ref::<NSString>() {
        return plain.to_string();
    }
    tracing::warn!(
        "NSTextInputClient string argument was neither NSString nor NSAttributedString (class: {:?})",
        string.class().name()
    );
    String::new()
}

/// Inner terminal state connecting PTY, terminal buffer, and renderer.
struct TerminalInner {
    terminal: Terminal,
    painter: GridPainter,
    backend: MetalBackend,
    pty: NativePty,
}

/// Instance variables for `TerminalView`.
#[derive(Default)]
pub struct TerminalViewIvars {
    inner: RefCell<Option<TerminalInner>>,
    pub(crate) marked_text: RefCell<String>,
}

define_class!(
    // SAFETY:
    // - NSView has no subclassing requirements beyond what's overridden here.
    // - `TerminalView` does not implement `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = TerminalViewIvars]
    pub struct TerminalView;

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
            // SAFETY: Forwarding to NSView's mouseDown.
            let _: () = unsafe { msg_send![super(self), mouseDown: event] };
            if let Some(window) = self.window() {
                window.makeFirstResponder(Some(self.as_super()));
            }
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty_rect: NSRect) {
            self.render();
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
            if mods.contains(NSEventModifierFlags::Command) {
                // Pass Cmd key combinations (e.g. Cmd+Q, Cmd+W) up the responder chain
                let _: () = unsafe { msg_send![super(self), keyDown: event] };
                return;
            }

            let has_marked = !self.ivars().marked_text.borrow().is_empty();
            if has_marked {
                // Route all keys to Cocoa IME interpreter when marked text is present
                let events = NSArray::from_slice(&[event]);
                self.interpretKeyEvents(&events);
                return;
            }

            let key_code = event.keyCode();
            let is_ctrl = mods.contains(NSEventModifierFlags::Control);

            let bytes: Option<Vec<u8>> = match key_code {
                36 => Some(b"\r".to_vec()),     // Enter (kVK_Return)
                51 => Some(b"\x7f".to_vec()),   // Backspace (kVK_Delete)
                48 => Some(b"\t".to_vec()),     // Tab (kVK_Tab)
                53 => Some(b"\x1b".to_vec()),   // Esc (kVK_Escape)
                126 => Some(b"\x1b[A".to_vec()), // Up arrow
                125 => Some(b"\x1b[B".to_vec()), // Down arrow
                124 => Some(b"\x1b[C".to_vec()), // Right arrow
                123 => Some(b"\x1b[D".to_vec()), // Left arrow
                115 => Some(b"\x1b[H".to_vec()), // Home
                119 => Some(b"\x1b[F".to_vec()), // End
                116 => Some(b"\x1b[5~".to_vec()), // PageUp
                121 => Some(b"\x1b[6~".to_vec()), // PageDown
                117 => Some(b"\x1b[3~".to_vec()), // ForwardDelete
                _ => {
                    if is_ctrl {
                        if let Some(chars) = event.charactersIgnoringModifiers() {
                            let s = chars.to_string();
                            if let Some(ch) = s.chars().next() {
                                if ch.is_ascii() {
                                    Some(vec![(ch as u8) & 0x1f])
                                } else {
                                    None
                                }
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
            };

            if let Some(bytes) = bytes {
                if let Ok(mut inner_guard) = self.ivars().inner.try_borrow_mut()
                    && let Some(inner) = inner_guard.as_mut()
                {
                    let _ = inner.pty.write(&bytes);
                }
                self.render();
                self.setNeedsDisplay(true);
                return;
            }

            // Cocoa key event interpretation chain maintenance (spike-05 contract)
            let events = NSArray::from_slice(&[event]);
            self.interpretKeyEvents(&events);
        }
    }

    unsafe impl NSTextInputClient for TerminalView {
        #[unsafe(method(hasMarkedText))]
        fn has_marked_text(&self) -> bool {
            !self.ivars().marked_text.borrow().is_empty()
        }

        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            let utf16_len = self.ivars().marked_text.borrow().encode_utf16().count();
            if utf16_len > 0 {
                NSRange::new(0, utf16_len)
            } else {
                NSRange::new(NSNotFound as NSUInteger, 0)
            }
        }

        #[unsafe(method(selectedRange))]
        fn selected_range(&self) -> NSRange {
            NSRange::new(NSNotFound as NSUInteger, 0)
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn set_marked_text(
            &self,
            string: &AnyObject,
            _selected_range: NSRange,
            _replacement_range: NSRange,
        ) {
            let text = ns_object_to_string(string);
            *self.ivars().marked_text.borrow_mut() = text;
            self.render();
            self.setNeedsDisplay(true);
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            self.ivars().marked_text.borrow_mut().clear();
            self.render();
            self.setNeedsDisplay(true);
        }

        #[unsafe(method_id(validAttributesForMarkedText))]
        fn valid_attributes_for_marked_text(&self) -> Retained<NSArray<NSAttributedStringKey>> {
            NSArray::from_slice(&[])
        }

        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        fn attributed_substring_for_proposed_range(
            &self,
            _range: NSRange,
            _actual_range: *mut NSRange,
        ) -> Option<Retained<NSAttributedString>> {
            None
        }

        #[unsafe(method(insertText:replacementRange:))]
        fn insert_text(&self, string: &AnyObject, _replacement_range: NSRange) {
            let text = ns_object_to_string(string);
            let bytes = text.into_bytes();
            if let Ok(mut inner_guard) = self.ivars().inner.try_borrow_mut()
                && let Some(inner) = inner_guard.as_mut()
            {
                let _ = inner.pty.write(&bytes);
            }
            self.ivars().marked_text.borrow_mut().clear();
            self.render();
            self.setNeedsDisplay(true);
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn character_index_for_point(&self, _point: NSPoint) -> NSUInteger {
            0
        }

        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn first_rect_for_character_range(
            &self,
            _range: NSRange,
            _actual_range: *mut NSRange,
        ) -> NSRect {
            let (col, row) = if let Ok(inner_guard) = self.ivars().inner.try_borrow()
                && let Some(inner) = inner_guard.as_ref()
            {
                inner.terminal.viewport_cursor().unwrap_or((0, 0))
            } else {
                (0, 0)
            };
            let (cell_w, cell_h) = if let Ok(inner_guard) = self.ivars().inner.try_borrow()
                && let Some(inner) = inner_guard.as_ref()
            {
                inner.painter.cell_size()
            } else {
                (10.0, 20.0)
            };
            let caret_x = col as f64 * cell_w as f64;
            let caret_y = row as f64 * cell_h as f64;
            let view_rect = NSRect::new(
                NSPoint::new(caret_x, caret_y),
                NSSize::new(cell_w as f64, cell_h as f64),
            );
            let window_rect = self.convertRect_toView(view_rect, None);
            if let Some(window) = self.window() {
                window.convertRectToScreen(window_rect)
            } else {
                window_rect
            }
        }

        #[unsafe(method(doCommandBySelector:))]
        fn do_command_by_selector(&self, _command: Sel) {
            // Drop unhandled commands to prevent system alert beeps
        }
    }
);

impl TerminalView {
    /// Creates a new `TerminalView` hosted by a `CAMetalLayer` and initializes
    /// `TerminalInner` (Terminal, GridPainter, MetalBackend, NativePty).
    pub fn new(
        mtm: MainThreadMarker,
        frame: NSRect,
        config: &Config,
    ) -> Result<Retained<Self>, anyhow::Error> {
        let this = Self::alloc(mtm).set_ivars(TerminalViewIvars::default());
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

        let scale = 2.0f32;
        metal_layer.setContentsScale(scale as f64);
        let w_px = (frame.size.width as f32 * scale).round().max(1.0) as u32;
        let h_px = (frame.size.height as f32 * scale).round().max(1.0) as u32;

        let mut backend = MetalBackend::new(metal_layer)
            .map_err(|e| anyhow::anyhow!("failed to create MetalBackend: {:?}", e))?;
        backend
            .resize(w_px, h_px)
            .map_err(|e| anyhow::anyhow!("failed to resize MetalBackend: {:?}", e))?;

        let painter = GridPainter::new(
            backend.font_loader().as_ref(),
            &config.font,
            &config.theme,
            scale,
        )
        .map_err(|e| anyhow::anyhow!("failed to create GridPainter: {:?}", e))?;

        let (cw, ch) = painter.cell_size();
        let cols = ((frame.size.width as f32) / cw).floor().max(1.0) as u16;
        let rows = ((frame.size.height as f32) / ch).floor().max(1.0) as u16;

        let view_ptr = Retained::as_ptr(&this) as usize;
        let render_pending = Arc::new(AtomicBool::new(false));
        let render_pending_wake = render_pending.clone();
        let wake: WakeFn = Arc::new(move || {
            // Coalesce wake calls: if a render block is already pending on the
            // main queue, skip this dispatch. The pending render will drain all
            // accumulated PTY data anyway, so no output is lost. Without this
            // gate, `ls -R` floods the GCD main queue with hundreds of render
            // blocks per second, starving AppKit event dispatch (keyboard,
            // Ctrl+C) and freezing the app.
            if render_pending_wake
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                let flag = render_pending_wake.clone();
                dispatch2::DispatchQueue::main().exec_async(move || {
                    // Clear BEFORE rendering so a wake that fires during or
                    // after render() will schedule one more pass to pick up
                    // any data that arrived in the meantime.
                    flag.store(false, Ordering::SeqCst);
                    let _mtm =
                        MainThreadMarker::new().expect("must be on main thread in GCD callback");
                    // SAFETY: `this` is retained by the window as its contentView.
                    let view = unsafe { &*(view_ptr as *const TerminalView) };
                    view.render();
                    view.setNeedsDisplay(true);
                });
            }
        });

        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".to_string());
        let spec = PtySpec {
            exe: PathBuf::from(&shell),
            args: vec![OsString::from("-l")],
            cols,
            rows,
            cwd: None,
        };

        let pty = NativePty::spawn_with_wake(spec, Some(wake))
            .map_err(|e| anyhow::anyhow!("failed to spawn NativePty: {:?}", e))?;

        let terminal = Terminal::new(cols, rows);

        *this.ivars().inner.borrow_mut() = Some(TerminalInner {
            terminal,
            painter,
            backend,
            pty,
        });

        Ok(this)
    }

    /// Downcasts `self.layer()` back to `CAMetalLayer`.
    pub fn metal_layer(&self) -> Retained<CAMetalLayer> {
        self.layer()
            .expect("setLayer(Some(&metal_layer)) must run before metal_layer() is called")
            .downcast::<CAMetalLayer>()
            .expect("TerminalView's installed layer must remain a CAMetalLayer")
    }

    /// Handles view resizing, updating terminal, PTY, and Metal backend dimensions.
    pub fn handle_resize(&self, new_size: NSSize) {
        let scale = self.window().map(|w| w.backingScaleFactor()).unwrap_or(2.0) as f32;
        self.metal_layer().setContentsScale(scale as f64);
        let w_px = (new_size.width as f32 * scale).round().max(1.0) as u32;
        let h_px = (new_size.height as f32 * scale).round().max(1.0) as u32;

        if let Ok(mut inner_guard) = self.ivars().inner.try_borrow_mut()
            && let Some(inner) = inner_guard.as_mut()
        {
            inner.painter.set_dpi(scale);
            let (cw, ch) = inner.painter.cell_size();
            let new_cols = ((new_size.width as f32) / cw).floor().max(1.0) as u16;
            let new_rows = ((new_size.height as f32) / ch).floor().max(1.0) as u16;

            inner.terminal.resize(new_cols, new_rows);
            let _ = inner.pty.resize(new_cols, new_rows);
            let _ = inner.backend.resize(w_px, h_px);
        }
        self.render();
        self.setNeedsDisplay(true);
    }

    /// Drains pending PTY output into terminal buffer and renders the frame.
    pub fn render(&self) {
        if let Ok(mut inner_guard) = self.ivars().inner.try_borrow_mut()
            && let Some(inner) = inner_guard.as_mut()
        {
            // 1. Drain pending bytes from PTY into the terminal parser.
            let mut buf = [0u8; 8192];
            loop {
                match inner.pty.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => inner.terminal.feed(&buf[..n]),
                    Err(_) => break,
                }
            }

            // 1b. Flush any host-response bytes the terminal queued while
            // parsing (DSR/CPR replies, XTVERSION, etc.) back into the PTY.
            // Without this, zsh hangs after every prompt because its PROMPT_SP
            // sends ESC[6n and never receives the cursor position report.
            // Mirrors the Windows path in app/render.rs.
            let response = inner.terminal.drain_out();
            if !response.is_empty() {
                let _ = inner.pty.write(&response);
            }

            // 2. Check shell process liveness (QA-05 clean exit)
            if !inner.pty.is_alive() {
                let app = NSApplication::sharedApplication(self.mtm());
                app.terminate(None);
                return;
            }

            // 3. Render grid via MetalBackend
            let scale = self.window().map(|w| w.backingScaleFactor()).unwrap_or(2.0) as f32;

            let lines = inner.terminal.viewport_rows();
            let rows: Vec<&noriba_terminal::Row> = (0..lines)
                .filter_map(|r| inner.terminal.visible_row(r))
                .collect();
            let cols = inner.terminal.cols();
            let focused = self.window().map(|w| w.isKeyWindow()).unwrap_or(true);
            let cursor = if inner.terminal.cursor_visible() {
                inner
                    .terminal
                    .viewport_cursor()
                    .map(|(col, row)| (col, row, inner.terminal.cursor_style()))
            } else {
                None
            };

            let marked_text = self.ivars().marked_text.borrow().clone();
            let composition = if !marked_text.is_empty() {
                let (col, row) = inner.terminal.viewport_cursor().unwrap_or((0, 0));
                let cursor_char_pos = marked_text.chars().count();
                Some((marked_text.as_str(), &[][..], cursor_char_pos, col, row))
            } else {
                None
            };

            if let Ok(mut frame) = inner.backend.begin_frame(scale) {
                inner.painter.paint(
                    frame.canvas(),
                    (0.0, 0.0),
                    &rows,
                    cols,
                    lines,
                    cursor,
                    focused,
                    &[],
                    composition,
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

    unsafe impl NSApplicationDelegate for AppDelegate {
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate_after_last_window_closed(&self, _app: &NSApplication) -> bool {
            true
        }
    }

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

/// Run the AppKit event loop with the given configuration; returns process exit code.
pub fn run_app(config: &Config) -> i32 {
    let mtm = MainThreadMarker::new().expect("run_app must run on the main thread");

    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);

    let delegate = AppDelegate::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1024.0, 640.0));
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
    window.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

    let view = TerminalView::new(mtm, frame, config).expect("failed to initialize TerminalView");
    window.setContentView(Some(view.as_super()));
    window.makeFirstResponder(Some(view.as_super()));

    window.center();
    window.makeKeyAndOrderFront(None);

    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);

    view.handle_resize(frame.size);
    view.render();

    app.run();

    0
}
