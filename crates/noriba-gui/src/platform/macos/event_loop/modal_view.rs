//! `ModalView` (v0.4.20 spec §4): the content view of one modal sheet. It
//! owns the sheet's `CAMetalLayer` and redraw scheduler and interprets no
//! input: keys, key equivalents, IME callbacks and mouse events are handed
//! to the main `TerminalView`, whose `MacHost` owns `App` (borrow rules:
//! module doc of `event_loop`), so the router decides exactly as for the
//! main view. Only `interpretKeyEvents:` runs on this view, since the
//! input context is the first responder's. As the sheet window's delegate
//! it reports key changes (spec §3.4); it follows backing-scale changes
//! (spec §5.4). No drag types are registered (spec §4.3).

use std::cell::{Cell, RefCell};

use dispatch2::{DispatchQueue, MainThreadBound};
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, Sel};
use objc2::{AnyThread, ClassType, DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSEvent, NSTextInputClient, NSTrackingArea, NSTrackingAreaOptions,
    NSView, NSWindowDelegate,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSAttributedString, NSAttributedStringKey, NSNotFound,
    NSNotification, NSObjectProtocol, NSPoint, NSRange, NSRect, NSSize, NSUInteger,
};
use objc2_quartz_core::CAMetalLayer;

use crate::platform::macos::geometry::{backing_scale_factor, view_point_to_px};
use crate::platform::macos::ime::ns_object_to_string;
use crate::platform::macos::input::{ns_modifiers_to_mods, pressed_buttons_to_mask};
use crate::platform::macos::modal::{KeyNotice, focus_report};
use crate::platform::macos::os_state;
use crate::platform::macos::redraw::RedrawScheduler;
use crate::window::MouseButton;

use super::view::marked_text_attribute_keys;
use super::{ImeSnapshot, PendingInput, TerminalView};

/// Instance variables for `ModalView`.
pub struct ModalViewIvars {
    /// The view hosting `App`. Weak: the main view outlives its sheets.
    pub(crate) main: Weak<TerminalView>,
    /// Stack position of this sheet's modal (`App::render_modal_surface`).
    pub(crate) index: Cell<usize>,
    /// Strong owner of this sheet's scheduler (main thread only).
    pub(crate) redraw: RedrawScheduler,
    /// The hover tracking area installed by `install_tracking_area`.
    tracking_area: RefCell<Option<Retained<NSTrackingArea>>>,
    /// Set when `App` no longer declares this sheet's modal (v0.4.20 final
    /// review F1): the sheet is still attached until `endSheet:` runs on a
    /// later main-queue turn and drops all input meanwhile, since the
    /// router would apply it to the wrong (or no) modal.
    retired: Cell<bool>,
}

define_class!(
    // SAFETY:
    // - NSView has no subclassing requirements beyond what is overridden
    //   here.
    // - `ModalView` does not implement `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaModalView"]
    #[ivars = ModalViewIvars]
    pub struct ModalView;

    // SAFETY: NSObjectProtocol has no requirements beyond NSObject's own.
    unsafe impl NSObjectProtocol for ModalView {}

    // SAFETY: the sheet window's delegate. Both methods match the
    // `NSWindowDelegate` selectors and only queue `PendingInput`s on the
    // main view (borrow rules: module doc of `event_loop`).
    unsafe impl NSWindowDelegate for ModalView {
        /// Spec §3.4: the sheet taking key is focus.
        #[unsafe(method(windowDidBecomeKey:))]
        fn window_did_become_key(&self, _notification: &NSNotification) {
            // #169: a sheet that AppKit kept waiting behind another sheet
            // (the file panel, say) is in front of the user only from now:
            // the App restarts what counts from "shown" (the Save guard).
            self.forward(PendingInput::ModalSurfacesChanged);
            if let Some(focused) = focus_report(KeyNotice::SheetBecameKey, true, true) {
                self.forward(PendingInput::Focus(focused));
            }
        }

        /// Spec §3.4: decided on the next main-queue turn, once AppKit has
        /// set the new key window.
        #[unsafe(method(windowDidResignKey:))]
        fn window_did_resign_key(&self, _notification: &NSNotification) {
            self.defer_resign_key_decision();
        }
    }

    impl ModalView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        /// Spec §3.2: a composition the main view started before this
        /// sheet existed is dropped once the sheet takes the keys.
        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            self.drop_main_view_composition();
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        /// Intentional no-op (v0.5.0), as on `TerminalView`: with a sheet's
        /// view first responder, Edit > Select All stays enabled and Cmd+A
        /// does nothing instead of beeping.
        #[unsafe(method(selectAll:))]
        fn select_all(&self, _sender: Option<&AnyObject>) {}

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            if !self.is_retired()
                && let Some(main) = self.main_view()
            {
                main.key_down_for(event, self.as_super());
            }
        }

        /// Command chords: the main view's router decides (the main
        /// window's `ContainerView` does not ask while this sheet is
        /// attached); otherwise
        /// `super` (AppKit's key-equivalent search, then the menu bar).
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            // No early `return`: `define_class!` converts only the tail
            // expression to the selector's `Bool`.
            if self.is_retired()
                || self
                    .main_view()
                    .is_some_and(|main| main.key_equivalent_consumed(event))
            {
                // A retired sheet swallows chords (nothing reaches the
                // router or the menu bar while it is on its way out).
                true
            } else {
                // SAFETY: forwarding to NSView's performKeyEquivalent:.
                unsafe { msg_send![super(self), performKeyEquivalent: event] }
            }
        }

        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            if !self.is_retired()
                && let Some(main) = self.main_view()
            {
                main.handle_flags_changed(event);
            }
            // SAFETY: forwarding to NSResponder's flagsChanged: keeps the
            // event on the responder chain.
            let _: () = unsafe { msg_send![super(self), flagsChanged: event] };
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.forward_mouse_down(event, MouseButton::Left);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.forward_mouse_move(event);
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.forward_mouse_move(event);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.forward_mouse_up(event, MouseButton::Left);
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.forward_mouse_down(event, MouseButton::Right);
        }

        #[unsafe(method(rightMouseDragged:))]
        fn right_mouse_dragged(&self, event: &NSEvent) {
            self.forward_mouse_move(event);
        }

        #[unsafe(method(rightMouseUp:))]
        fn right_mouse_up(&self, event: &NSEvent) {
            self.forward_mouse_up(event, MouseButton::Right);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.forward_live(PendingInput::MouseLeave);
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            self.forward_scroll(event);
        }

        /// Spec §5.4: follow a backing-scale change (another screen).
        #[unsafe(method(viewDidChangeBackingProperties))]
        fn view_did_change_backing_properties(&self) {
            // SAFETY: Forwarding to the NSView hook first.
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.handle_backing_changed();
        }

        #[unsafe(method(updateTrackingAreas))]
        fn update_tracking_areas(&self) {
            self.install_tracking_area();
            // SAFETY: Forwarding to the NSView hook.
            let _: () = unsafe { msg_send![super(self), updateTrackingAreas] };
        }
    }

    // SAFETY: every method below matches the NSTextInputClient selector's
    // signature. The mutating callbacks only queue `PendingInput`s on the
    // main view; the queries read the main view's `ImeSnapshot` copy and
    // never borrow the host (borrow rules 2 and 4). Pointer arguments
    // (`actualRange`) are never written.
    unsafe impl NSTextInputClient for ModalView {
        #[unsafe(method(hasMarkedText))]
        fn has_marked_text(&self) -> bool {
            self.ime().marked_len_utf16.is_some()
        }

        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            match self.ime().marked_len_utf16 {
                Some(len) => NSRange::new(0, len),
                None => NSRange::new(NSNotFound as NSUInteger, 0),
            }
        }

        /// No document selection is exposed to the IME (as the main view).
        #[unsafe(method(selectedRange))]
        fn selected_range(&self) -> NSRange {
            NSRange::new(NSNotFound as NSUInteger, 0)
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn set_marked_text(
            &self,
            string: &AnyObject,
            selected_range: NSRange,
            _replacement_range: NSRange,
        ) {
            if !self.is_retired()
                && let Some(main) = self.main_view()
            {
                main.handle_set_marked_text(string, selected_range);
            }
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            self.forward_live(PendingInput::ImeUnmark);
        }

        #[unsafe(method_id(validAttributesForMarkedText))]
        fn valid_attributes_for_marked_text(&self) -> Retained<NSArray<NSAttributedStringKey>> {
            marked_text_attribute_keys()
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
            self.forward_live(PendingInput::ImeInsert(ns_object_to_string(string)));
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn character_index_for_point(&self, _point: NSPoint) -> NSUInteger {
            NSNotFound as NSUInteger
        }

        /// The candidate-window anchor: the text field caret
        /// (`ImeSnapshot::caret_rect_px`, physical px in this sheet) →
        /// this view's DIP → its window → screen.
        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn first_rect_for_character_range(
            &self,
            _range: NSRange,
            _actual_range: *mut NSRange,
        ) -> NSRect {
            self.ime_first_rect()
        }

        /// Intentional no-op: special keys were already routed by
        /// `keyDown:`, and an unhandled selector must not `NSBeep`.
        #[unsafe(method(doCommandBySelector:))]
        fn do_command_by_selector(&self, _command: Sel) {}

    }
);

impl ModalView {
    /// A layer-hosting view for the sheet at stack `index`, drawing through
    /// `redraw` (whose callback `install_render_callback` installs).
    pub(crate) fn new(
        mtm: MainThreadMarker,
        frame: NSRect,
        main: &TerminalView,
        index: usize,
        redraw: RedrawScheduler,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ModalViewIvars {
            main: Weak::new(main),
            index: Cell::new(index),
            redraw,
            tracking_area: RefCell::new(None),
            retired: Cell::new(false),
        });
        // SAFETY: `initWithFrame:` is NSView's designated initializer; `this`
        // is freshly allocated and `frame` is a valid, finite NSRect.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        // `setLayer:` before `setWantsLayer:` (mac.0 spike-02, as
        // TerminalView): the pre-installed layer is used as is.
        let layer = CAMetalLayer::new();
        this.setLayer(Some(&layer));
        this.setWantsLayer(true);
        this.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        // Hover must work before AppKit's first `updateTrackingAreas`.
        this.install_tracking_area();
        this
    }

    /// Downcasts `self.layer()` back to the `CAMetalLayer` `new` installed.
    pub(crate) fn metal_layer(&self) -> Retained<CAMetalLayer> {
        self.layer()
            .expect("ModalView installs its layer in new()")
            .downcast::<CAMetalLayer>()
            .expect("ModalView's layer is a CAMetalLayer")
    }

    /// The main `TerminalView`, while it is alive.
    pub(crate) fn main_view(&self) -> Option<Retained<TerminalView>> {
        self.ivars().main.load()
    }

    /// Point this sheet's scheduler at the main view's modal render. The
    /// closure holds this view weakly, so the scheduler (owned by the view)
    /// does not keep it alive.
    pub(crate) fn install_render_callback(&self, mtm: MainThreadMarker) {
        let view = Weak::new(self);
        self.ivars().redraw.set_render_callback(
            mtm,
            Box::new(move || {
                if let Some(view) = view.load()
                    && let Some(main) = view.main_view()
                {
                    main.render_modal_now(view.ivars().index.get(), &view.ivars().redraw);
                }
            }),
        );
    }

    /// Drop the render callback; a queued frame becomes a no-op.
    pub(crate) fn clear_render_callback(&self, mtm: MainThreadMarker) {
        self.ivars().redraw.clear_render_callback(mtm);
    }

    /// Queue one coalesced frame of this sheet.
    pub(crate) fn request_redraw(&self) {
        self.ivars().redraw.request();
    }
}

/// Input forwarding (spec §4.1): coordinates are converted with this view
/// and its sheet's backing scale, then queued on the main view.
impl ModalView {
    /// The main view's `NSTextInputClient` answers (a copy; default while
    /// the main view is gone).
    fn ime(&self) -> ImeSnapshot {
        self.main_view()
            .map(|main| main.ime_snapshot())
            .unwrap_or_default()
    }

    /// The sheet's `windowDidResignKey:`: on the next main-queue turn, a
    /// key window outside noriba (not the main window, not a sheet) is a
    /// focus loss. Holds the main view weakly, so the decision still runs
    /// when this sheet was closed in the meantime.
    fn defer_resign_key_decision(&self) {
        let Some(main) = self.main_view() else {
            return;
        };
        let mtm = MainThreadMarker::from(self);
        let main = MainThreadBound::new(Weak::new(&*main), mtm);
        DispatchQueue::main().exec_async(move || {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let Some(main) = main.get(mtm).load() else {
                return;
            };
            let ours = main
                .window_services_handle()
                .is_some_and(|w| w.key_window_is_ours());
            if let Some(focused) = focus_report(KeyNotice::SheetResignedKey, true, ours) {
                main.dispatch(PendingInput::Focus(focused));
            }
        });
    }

    /// `viewDidChangeBackingProperties` after the `super` forward: update
    /// the sheet's scale and drawable, tell `App` (input scale, IME
    /// anchor) and repaint through this sheet's scheduler.
    fn handle_backing_changed(&self) {
        if let Some(window) = self.main_view().and_then(|m| m.window_services_handle()) {
            window.on_sheet_backing_changed(self.ivars().index.get());
        }
        self.forward(PendingInput::ModalSurfacesChanged);
        self.request_redraw();
    }

    /// Whether this sheet's modal is no longer declared (see `retired`).
    fn is_retired(&self) -> bool {
        self.ivars().retired.get()
    }

    /// Mark this sheet retired. Only sets a `Cell`: safe under the sheet
    /// host's borrow (no AppKit call).
    pub(crate) fn retire(&self) {
        self.ivars().retired.set(true);
    }

    /// `forward` unless the sheet is retired.
    fn forward_live(&self, input: PendingInput) {
        if !self.is_retired() {
            self.forward(input);
        }
    }

    /// Queue `input` on the main view (and apply it if the host is free).
    fn forward(&self, input: PendingInput) {
        if let Some(main) = self.main_view() {
            main.dispatch(input);
        }
    }

    /// End a composition the main view's input context still holds. App's
    /// composition is cancelled first (an empty marked string), so a
    /// re-entrant `unmarkText` from `discardMarkedText` has nothing left to
    /// commit into the text field.
    fn drop_main_view_composition(&self) {
        let Some(main) = self.main_view() else {
            return;
        };
        if main.ime_snapshot().marked_len_utf16.is_none() {
            return;
        }
        // An empty marked string is AppKit's "remove the marked text".
        main.dispatch(PendingInput::ImeSetMarked {
            text: String::new(),
            selected: (0, 0),
        });
        if let Some(context) = main.inputContext() {
            context.discardMarkedText();
        }
    }

    /// `firstRectForCharacterRange:actualRange:`'s screen rect.
    fn ime_first_rect(&self) -> NSRect {
        let (x, y, w, h) = self.ime().caret_rect_px;
        let scale = backing_scale_factor(self);
        let view_rect = NSRect::new(
            NSPoint::new(f64::from(x) / scale, f64::from(y) / scale),
            NSSize::new(f64::from(w) / scale, f64::from(h) / scale),
        );
        let window_rect = self.convertRect_toView(view_rect, None);
        match self.window() {
            Some(window) => window.convertRectToScreen(window_rect),
            None => window_rect,
        }
    }

    /// The event's location in this view as physical px, top-left origin
    /// (the view is flipped).
    fn event_px(&self, event: &NSEvent) -> (i32, i32) {
        let p = self.convertPoint_fromView(event.locationInWindow(), None);
        view_point_to_px(p.x, p.y, backing_scale_factor(self))
    }

    fn forward_mouse_down(&self, event: &NSEvent, button: MouseButton) {
        if self.is_retired() {
            return;
        }
        // AppKit call first, with no host borrow held (borrow rule 1).
        if let Some(window) = self.window() {
            window.makeFirstResponder(Some(self.as_super()));
        }
        let (x, y) = self.event_px(event);
        let mods = ns_modifiers_to_mods(event.modifierFlags());
        self.forward(PendingInput::MouseDown { button, x, y, mods });
    }

    fn forward_mouse_up(&self, event: &NSEvent, button: MouseButton) {
        if self.is_retired() {
            return;
        }
        let (x, y) = self.event_px(event);
        self.forward(PendingInput::MouseUp { button, x, y });
    }

    fn forward_mouse_move(&self, event: &NSEvent) {
        if self.is_retired() {
            return;
        }
        let (x, y) = self.event_px(event);
        let buttons = pressed_buttons_to_mask(os_state::pressed_mouse_buttons());
        let mods = ns_modifiers_to_mods(event.modifierFlags());
        self.forward(PendingInput::MouseMove {
            x,
            y,
            buttons,
            mods,
        });
    }

    fn forward_scroll(&self, event: &NSEvent) {
        if self.is_retired() {
            return;
        }
        let (x, y) = self.event_px(event);
        let precise = event.hasPreciseScrollingDeltas();
        let delta_y = if precise {
            event.scrollingDeltaY()
        } else {
            event.deltaY()
        };
        let mods = ns_modifiers_to_mods(event.modifierFlags());
        self.forward(PendingInput::Wheel {
            delta_y,
            precise,
            x,
            y,
            mods,
        });
    }

    /// Replace this view's hover tracking area (as `TerminalView`'s; with
    /// `InVisibleRect` AppKit keeps the rect in sync). No `RefCell` borrow
    /// is held across the AppKit calls.
    fn install_tracking_area(&self) {
        let old = self.ivars().tracking_area.borrow_mut().take();
        if let Some(old) = old {
            self.removeTrackingArea(&old);
        }
        let options = NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::ActiveInKeyWindow
            | NSTrackingAreaOptions::InVisibleRect;
        // SAFETY: the owner is this view, which implements the
        // `mouseMoved:` / `mouseExited:` messages the options request; the
        // tracking area does not retain its owner, and the view removes the
        // area before replacing it. No user info is passed.
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                options,
                Some(self),
                None,
            )
        };
        self.addTrackingArea(&area);
        *self.ivars().tracking_area.borrow_mut() = Some(area);
    }
}
