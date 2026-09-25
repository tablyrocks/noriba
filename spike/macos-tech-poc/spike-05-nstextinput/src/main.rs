// spike-05-nstextinput: NSTextInputClient implementation for Japanese IME
// (marked/preedit text, commit text, and candidate-window caret tracking).
//
// Pass conditions (see plan Task 4 / notes.md):
//   1. Marked text displayed when typing "にほん" (underlined)
//   2. Space key shows conversion candidates (macOS OS candidate window)
//   3. Enter commits "日本" to received text
//   4. firstRectForCharacterRange: makes candidate window follow caret
//
// Builds directly on spike-01-nswindow's verified objc2 0.6.4 lifecycle
// pattern (single combined delegate class, `OnceCell<Retained<_>>` ivars,
// `MainThreadMarker` threaded through every Cocoa call, `.expect("<msg>")`
// everywhere, no `.unwrap()`) and spike-02-metal-draw's `NSView` subclass
// pattern (`#[unsafe(super(NSView))]`, `initWithFrame:` via `msg_send!`).
//
// NSTextInputClient method bodies are adapted from winit's macOS backend
// (fetched 2026-09-25 from
// https://raw.githubusercontent.com/rust-windowing/winit/master/winit-appkit/src/view.rs,
// objc2 0.6-generation API — same shape as the objc2-app-kit 0.3.2 this
// spike depends on), simplified down from winit's full `Ime` event enum /
// surrounding-text / touch-bar / cursor-management machinery to just the
// state this spike needs to prove out the protocol: a marked-text string,
// a committed-text buffer, and a caret position. See notes.md for the full
// diff against winit's implementation.
//
// KEY FINDING (not obvious from Apple's NSTextInputClient docs, and not
// mentioned in the plan's skeleton): conforming to NSTextInputClient does
// NOT by itself make AppKit call any of these methods. The view must also
// override `keyDown:` and forward the event to `-interpretKeyEvents:` — see
// `InputView::key_down` below. That call is what actually drives AppKit's
// input-method machinery to invoke `setMarkedText:selectedRange:
// replacementRange:`, `insertText:replacementRange:`, and
// `doCommandBySelector:` on this object. Skipping it means a Japanese IME's
// candidate window may still float on screen once `hasMarkedText`/
// `markedRange` return something plausible, but composition/commit
// round-tripping through this view will not happen at all.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{ClassType, DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSBackingStoreType,
    NSBezierPath, NSColor, NSEvent, NSFont, NSFontAttributeName, NSStringDrawing,
    NSTextInputClient, NSUnderlineStyleAttributeName, NSView, NSWindow, NSWindowDelegate,
    NSWindowStyleMask,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSAttributedString, NSAttributedStringKey, NSDictionary, NSNotFound,
    NSNotification, NSNumber, NSObject, NSObjectProtocol, NSPoint, NSRange, NSRect, NSSize,
    NSString, NSUInteger, ns_string,
};

/// Extracts the plain-text contents of the `string` argument that
/// `NSTextInputClient` methods receive. Per Apple's documentation, this is
/// guaranteed to be either an `NSString` or an `NSAttributedString` — never
/// any other type. This function must not panic: it is called synchronously
/// from `setMarkedText:`/`insertText:` during live IME composition, and a
/// panic there would crash the IME session rather than just this spike.
fn ns_object_to_string(string: &AnyObject) -> String {
    if let Some(attributed) = string.downcast_ref::<NSAttributedString>() {
        return attributed.string().to_string();
    }
    if let Some(plain) = string.downcast_ref::<NSString>() {
        return plain.to_string();
    }
    // Defensive: Apple docs guarantee NSString or NSAttributedString, but a
    // hard panic in an IME callback would crash the IME session. Log and
    // return empty so composition can continue.
    eprintln!(
        "[spike-05] WARN: NSTextInputClient string argument was neither NSString nor NSAttributedString (class: {:?}); returning empty",
        string.class().name()
    );
    String::new()
}

// ---------------------------------------------------------------------------
// InputView: an NSView subclass implementing NSTextInputClient.
// ---------------------------------------------------------------------------

#[derive(Debug)]
struct Ivars {
    /// Text committed via `insertText:replacementRange:` (確定文字列),
    /// accumulated across the whole session.
    committed_text: RefCell<String>,
    /// Text currently being composed via `setMarkedText:selectedRange:
    /// replacementRange:` (未確定/変換中). Empty means "no marked text",
    /// mirroring the `hasMarkedText` contract.
    marked_text: RefCell<String>,
    /// Caret position in view-space (points, top-left origin since
    /// `isFlipped` returns true). Drives both the on-screen caret marker
    /// and the rect returned from `firstRectForCharacterRange:actualRange:`.
    caret_origin: Cell<NSPoint>,
}

define_class!(
    // SAFETY:
    // - NSView has no subclassing requirements beyond what's overridden here.
    // - `InputView` does not implement `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    #[name = "SpikeInputView"]
    #[derive(Debug)]
    struct InputView;

    unsafe impl NSObjectProtocol for InputView {}

    impl InputView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            // Top-left origin makes the top-down draw math below (and the
            // caret-advances-rightward-and-down layout) read naturally.
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            // Required so keyDown:/IME events route to this view at all.
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty_rect: NSRect) {
            self.render();
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            // See the module doc comment's "KEY FINDING": this is what
            // actually drives setMarkedText:/insertText:/doCommandBySelector:.
            let events = NSArray::from_slice(&[event]);
            self.interpretKeyEvents(&events);
        }
    }

    unsafe impl NSTextInputClient for InputView {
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
                // Documented to return {NSNotFound, 0} when there is no marked range.
                NSRange::new(NSNotFound as NSUInteger, 0)
            }
        }

        #[unsafe(method(selectedRange))]
        fn selected_range(&self) -> NSRange {
            // This spike does not model a text-buffer selection distinct
            // from the caret; documented to return {NSNotFound, 0} when
            // there is no selection.
            NSRange::new(NSNotFound as NSUInteger, 0)
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn set_marked_text(
            &self,
            string: &AnyObject,
            selected_range: NSRange,
            replacement_range: NSRange,
        ) {
            let text = ns_object_to_string(string);
            println!(
                "[spike-05] setMarkedText: '{text}' selected={selected_range:?} replacement={replacement_range:?}"
            );
            *self.ivars().marked_text.borrow_mut() = text;
            self.update_caret_and_redraw();
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            println!("[spike-05] unmarkText");
            self.ivars().marked_text.borrow_mut().clear();
            self.update_caret_and_redraw();
        }

        #[unsafe(method_id(validAttributesForMarkedText))]
        fn valid_attributes_for_marked_text(&self) -> Retained<NSArray<NSAttributedStringKey>> {
            // No custom attributes supported for a spike.
            NSArray::from_slice(&[])
        }

        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        fn attributed_substring_for_proposed_range(
            &self,
            range: NSRange,
            _actual_range: *mut NSRange,
        ) -> Option<Retained<NSAttributedString>> {
            println!("[spike-05] attributedSubstringForProposedRange: {range:?}");
            None
        }

        #[unsafe(method(insertText:replacementRange:))]
        fn insert_text(&self, string: &AnyObject, replacement_range: NSRange) {
            let text = ns_object_to_string(string);
            println!("[spike-05] insertText: '{text}' replacement={replacement_range:?}");
            self.ivars().committed_text.borrow_mut().push_str(&text);
            self.ivars().marked_text.borrow_mut().clear();
            self.update_caret_and_redraw();
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn character_index_for_point(&self, _point: NSPoint) -> NSUInteger {
            // Simplified for spike: this view has no real text-layout model
            // to hit-test against.
            0
        }

        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn first_rect_for_character_range(
            &self,
            _range: NSRange,
            _actual_range: *mut NSRange,
        ) -> NSRect {
            // Guard against calls arriving while the view is not (yet, or no
            // longer) attached to a window.
            let Some(window) = self.window() else {
                return NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
            };

            // The return value is documented to be in screen coordinates, so
            // convert: view-space -> window-space (`convertRect:toView:`
            // with a nil target view means "convert to this view's own
            // window's coordinate space") -> screen-space
            // (`NSWindow.convertRectToScreen:`).
            let caret = self.ivars().caret_origin.get();
            let view_rect = NSRect::new(caret, NSSize::new(4.0, 22.0));
            let window_rect = self.convertRect_toView(view_rect, None);
            window.convertRectToScreen(window_rect)
        }

        #[unsafe(method(doCommandBySelector:))]
        fn do_command_by_selector(&self, command: Sel) {
            // Sent for keys that don't produce "human readable" text (Enter
            // when there's no marked text, Tab, arrow keys, Ctrl+C, ...).
            // Logged only; this spike has no editing commands to run.
            println!(
                "[spike-05] doCommandBySelector: {}",
                command.name().to_string_lossy()
            );
        }
    }
);

impl InputView {
    fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars {
            committed_text: RefCell::new(String::new()),
            marked_text: RefCell::new(String::new()),
            caret_origin: Cell::new(NSPoint::new(20.0, 40.0)),
        });
        // SAFETY: `initWithFrame:` is NSView's designated initializer;
        // `this` is freshly allocated and `frame` is a valid, finite NSRect.
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }

    /// Recomputes the caret's on-screen position from the currently "active"
    /// text (marked text while composing, otherwise the committed buffer)
    /// and requests a redraw. The advance is a crude fixed-width estimate,
    /// not real glyph metrics — sufficient for this spike's goal of proving
    /// the candidate window visibly *tracks* the caret as composition
    /// progresses, not for pixel-accurate text layout.
    fn update_caret_and_redraw(&self) {
        let active_len = if self.hasMarkedText() {
            self.ivars().marked_text.borrow().chars().count()
        } else {
            self.ivars().committed_text.borrow().chars().count()
        };
        const FIXED_ADVANCE_PT: f64 = 14.0;
        const BASE_X: f64 = 20.0;
        const MARKED_LINE_Y: f64 = 70.0;
        let x = BASE_X + (active_len as f64) * FIXED_ADVANCE_PT;
        self.ivars()
            .caret_origin
            .set(NSPoint::new(x, MARKED_LINE_Y));
        self.setNeedsDisplay(true);
    }

    /// Minimal in-view rendering: fills the background, then draws the
    /// committed-text buffer as plain text and (if present) the marked
    /// (preedit) text underlined beneath it. This is deliberately not a
    /// real text layout — see notes.md's "rendering approach" section.
    fn render(&self) {
        let bounds = self.bounds();

        // `-set` (a safe fn in objc2-app-kit 0.3.2) is only valid while a
        // current graphics context exists, which AppKit guarantees is the
        // case for the whole extent of a `drawRect:` call.
        NSColor::whiteColor().set();
        NSBezierPath::bezierPathWithRect(bounds).fill();

        let font = NSFont::systemFontOfSize(18.0);
        // SAFETY: reading Apple's documented AppKit attribute-name constant
        // statics (`NSFontAttributeName`, `NSUnderlineStyleAttributeName`);
        // AppKit initializes these before any of our code can run.
        let font_key: &NSAttributedStringKey = unsafe { NSFontAttributeName };
        let font_obj: &AnyObject = &font;

        let committed = self.ivars().committed_text.borrow().clone();
        let committed_label = NSString::from_str(&format!("Committed: {committed}"));
        let committed_attrs: Retained<NSDictionary<NSAttributedStringKey, AnyObject>> =
            NSDictionary::from_slices(&[font_key], &[font_obj]);
        // SAFETY: `attrs` is a dictionary of the documented
        // NSAttributedStringKey -> AnyObject shape (a font under
        // NSFontAttributeName).
        unsafe {
            committed_label
                .drawAtPoint_withAttributes(NSPoint::new(20.0, 20.0), Some(&committed_attrs));
        }

        let marked = self.ivars().marked_text.borrow().clone();
        if !marked.is_empty() {
            let marked_label = NSString::from_str(&format!("Marked (preedit): {marked}"));
            // SAFETY: reading Apple's documented AppKit attribute-name
            // constant static (`NSUnderlineStyleAttributeName`); AppKit
            // initializes it before any of our code can run.
            let underline_key: &NSAttributedStringKey = unsafe { NSUnderlineStyleAttributeName };
            let underline_value = NSNumber::numberWithInteger(1); // NSUnderlineStyleSingle
            let underline_obj: &AnyObject = &underline_value;
            let marked_attrs: Retained<NSDictionary<NSAttributedStringKey, AnyObject>> =
                NSDictionary::from_slices(&[font_key, underline_key], &[font_obj, underline_obj]);
            // SAFETY: same shape as above, plus an NSNumber under
            // NSUnderlineStyleAttributeName (the documented value type for
            // that attribute).
            unsafe {
                marked_label
                    .drawAtPoint_withAttributes(NSPoint::new(20.0, 60.0), Some(&marked_attrs));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// AppDelegate: NSApplicationDelegate + NSWindowDelegate (spike-01 pattern).
// ---------------------------------------------------------------------------

struct AppDelegateIvars {
    window: std::cell::OnceCell<Retained<NSWindow>>,
    input_view: std::cell::OnceCell<Retained<InputView>>,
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
            println!("[spike-05] applicationDidFinishLaunching");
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

            window.setTitle(ns_string!("spike-05 NSTextInputClient IME"));
            window.center();
            window.setDelegate(Some(ProtocolObject::from_ref(self)));

            let input_view = InputView::new(mtm, NSRect::new(NSPoint::new(0.0, 0.0), frame.size));
            window.setContentView(Some(input_view.as_super()));
            window.makeKeyAndOrderFront(None);
            // Without an explicit first-responder assignment, some launch
            // paths (in particular `cargo run`'s unbundled activation) leave
            // the window key but not first responder, so keyDown:/IME
            // events would silently go nowhere.
            window.makeFirstResponder(Some(input_view.as_super()));

            self.ivars()
                .window
                .set(window)
                .expect("applicationDidFinishLaunching must fire exactly once");
            self.ivars()
                .input_view
                .set(input_view)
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
            println!("[spike-05] windowWillClose -> NSApp.terminate:");
            let app = NSApplication::sharedApplication(self.mtm());
            app.terminate(None);
        }
    }
);

impl AppDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(AppDelegateIvars {
            window: std::cell::OnceCell::new(),
            input_view: std::cell::OnceCell::new(),
        });
        // SAFETY: the signature of `NSObject`'s `init` method is correct.
        unsafe { msg_send![super(this), init] }
    }
}

fn main() {
    let mtm = MainThreadMarker::new().expect("spike-05-nstextinput must run on the main thread");

    let app = NSApplication::sharedApplication(mtm);
    let delegate = AppDelegate::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

    app.run();
}
