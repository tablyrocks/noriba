//! `TerminalView`: the layer-hosting `NSView` that owns the `MacHost` and
//! adapts AppKit callbacks into `PendingInput`s (borrow rules: module doc
//! of `event_loop`).

use std::cell::{Cell, RefCell, RefMut};
use std::collections::VecDeque;

use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{AnyThread, ClassType, DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSDragOperation, NSDraggingDestination, NSDraggingInfo, NSEvent,
    NSEventModifierFlags, NSEventType, NSMarkedClauseSegmentAttributeName, NSTextInputClient,
    NSTrackingArea, NSTrackingAreaOptions, NSUnderlineStyleAttributeName, NSView, NSWindow,
    NSWindowDelegate,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSAttributedString, NSAttributedStringKey, NSNotFound,
    NSNotification, NSObjectProtocol, NSPoint, NSRange, NSRect, NSSize, NSUInteger,
};
use objc2_quartz_core::CAMetalLayer;

use noriba_config::Config;
use noriba_config::settings::SettingsState;
use noriba_config::workspace::WorkspaceState;
use noriba_render::RenderBackend;
use noriba_render::metal::MetalBackend;

use crate::app::{App, KeyRouted, MenuCommand, Persistence};
use crate::cli::Cli;
use crate::composition::marked_decoration;
use crate::crash::PreviousCrash;
use crate::platform::macos::dnd::{
    drag_operation, dragging_point_px, file_paths_from_pasteboard, register_drag_types,
};
use crate::platform::macos::geometry::{backing_scale_factor, physical_size, view_point_to_px};
use crate::platform::macos::ime::{marked_segments, ns_object_to_string};
use crate::platform::macos::input::{ns_modifiers_to_mods, pressed_buttons_to_mask};
use crate::platform::macos::power::{
    install_power_observers, query_low_power_mode, query_power_source,
};
use crate::platform::macos::redraw::RedrawScheduler;
use crate::platform::macos::timer::start_tick_threads;
use crate::platform::macos::window::Window;
use crate::shortcut::ShortcutScheme;
use crate::state::shell_choice::ShellChoice;
use crate::window::MouseButton;

use super::{
    ImeSnapshot, KeyDownInput, MacHost, MacInputHost, PendingInput, drain_pending, key_down_input,
};

/// Win32 `VK_CONTROL`: reported on a Control release (Windows parity; the
/// Mac scheme commits a project cycle on Command release instead).
const VK_CONTROL: u32 = 0x11;

/// Everything `main_macos` hands to [`run_app`](super::run_app) (spec §4.7): the loaded
/// config plus `app::boot`'s startup plan (v0.5.0-mac.4 D2).
pub struct BootArgs {
    pub config: Config,
    pub workspace: Option<WorkspaceState>,
    pub cli_shell: Option<ShellChoice>,
    pub settings: SettingsState,
    pub cli: Cli,
    pub previous_crashes: Vec<PreviousCrash>,
    pub persistence: Persistence,
    /// v0.5.0-mac.5a: shell-integration hook dir written by `main` before
    /// the run loop starts (`None` = launch shells without integration).
    pub hook_dir: Option<std::path::PathBuf>,
}

/// Instance variables for `TerminalView`.
pub struct TerminalViewIvars {
    /// `None` until [`TerminalView::boot`] has built the `App`.
    pub(crate) host: RefCell<Option<MacHost>>,
    pub(crate) pending: RefCell<VecDeque<PendingInput>>,
    /// Strong owner of the view's redraw scheduler. Lives on the main
    /// thread with the view; other threads only get its requester.
    redraw: RedrawScheduler,
    /// The hover tracking area installed by `install_tracking_area`.
    tracking_area: RefCell<Option<Retained<NSTrackingArea>>>,
    /// Answers for the `NSTextInputClient` queries (borrow rule 4).
    ime: Cell<ImeSnapshot>,
    /// Whether Control was down at the last `flagsChanged:`, to detect
    /// its release.
    ctrl_down: Cell<bool>,
    /// A clone of the `Window` handed to `App` (set by `boot`), so the
    /// window-delegate callbacks can feed its geometry tracker without
    /// borrowing the host.
    services: RefCell<Option<Window>>,
    /// Whether Command was down at the last `flagsChanged:`, to detect its
    /// release (commits a Cmd+↑/↓ project cycle, spec §1-2).
    cmd_down: Cell<bool>,
}

define_class!(
    // SAFETY:
    // - NSView has no subclassing requirements beyond what's overridden here.
    // - `TerminalView` does not implement `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = TerminalViewIvars]
    pub struct TerminalView;

    // SAFETY: NSObjectProtocol has no requirements beyond NSObject's own.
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
            self.handle_mouse_down(event, MouseButton::Left);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.dispatch_mouse_move(event);
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.dispatch_mouse_move(event);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.handle_mouse_up(event, MouseButton::Left);
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.handle_mouse_down(event, MouseButton::Right);
        }

        #[unsafe(method(rightMouseDragged:))]
        fn right_mouse_dragged(&self, event: &NSEvent) {
            self.dispatch_mouse_move(event);
        }

        #[unsafe(method(rightMouseUp:))]
        fn right_mouse_up(&self, event: &NSEvent) {
            self.handle_mouse_up(event, MouseButton::Right);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.dispatch(PendingInput::MouseLeave);
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            self.handle_scroll_wheel(event);
        }

        #[unsafe(method(updateTrackingAreas))]
        fn update_tracking_areas(&self) {
            self.install_tracking_area();
            // SAFETY: Forwarding to the NSView hook.
            let _: () = unsafe { msg_send![super(self), updateTrackingAreas] };
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty_rect: NSRect) {
            self.render_now();
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, new_size: NSSize) {
            // SAFETY: Forwarding to NSView's designated method to preserve AppKit layout.
            let _: () = unsafe { msg_send![super(self), setFrameSize: new_size] };
            self.handle_frame_size_changed();
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn view_did_change_backing_properties(&self) {
            // SAFETY: Forwarding to the NSView hook.
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.handle_backing_properties_changed();
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            self.handle_key_down(event);
        }

        /// Command chords, before the menu bar sees them (spec §1-3, Q10
        /// option 1: the router is the only decision point). Consumed →
        /// `YES`, so a menu item with the same key equivalent does not fire;
        /// otherwise `super` (the view hierarchy, then AppKit tries the main
        /// menu: ⌘H / ⌘M / ⌘Q …).
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            // No early `return`: `define_class!` converts only the tail
            // expression to the selector's `Bool`.
            if self.key_equivalent_consumed(event) {
                true
            } else {
                // SAFETY: forwarding to NSView's performKeyEquivalent: keeps
                // AppKit's key-equivalent search (subviews, then the menu bar).
                unsafe { msg_send![super(self), performKeyEquivalent: event] }
            }
        }

        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            self.handle_flags_changed(event);
            // SAFETY: Forwarding to NSResponder's flagsChanged: keeps the
            // event on the responder chain.
            let _: () = unsafe { msg_send![super(self), flagsChanged: event] };
        }
    }

    // SAFETY: every method below matches the NSTextInputClient selector's
    // signature. The mutating callbacks only queue `PendingInput`s; the
    // queries read `ImeSnapshot` and never borrow the host (spec §2.5
    // rules 2 and 4). Pointer arguments (`actualRange`) are never written.
    unsafe impl NSTextInputClient for TerminalView {
        #[unsafe(method(hasMarkedText))]
        fn has_marked_text(&self) -> bool {
            self.ivars().ime.get().marked_len_utf16.is_some()
        }

        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            match self.ivars().ime.get().marked_len_utf16 {
                Some(len) => NSRange::new(0, len),
                None => NSRange::new(NSNotFound as NSUInteger, 0),
            }
        }

        /// The terminal exposes no document selection to the IME (the
        /// value mac.2 validated on real hardware; winit does the same).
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
            self.handle_set_marked_text(string, selected_range);
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            self.dispatch(PendingInput::ImeUnmark);
        }

        /// Ask the input method for clause segments and underline styles
        /// (spec §5-3); without these AppKit may send a plain string.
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
            self.dispatch(PendingInput::ImeInsert(ns_object_to_string(string)));
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn character_index_for_point(&self, _point: NSPoint) -> NSUInteger {
            // Per Apple's `NSTextInputClient` contract, a client that
            // cannot determine a character index returns `NSNotFound`,
            // not 0 (which would claim the first character).
            NSNotFound as NSUInteger
        }

        /// The candidate-window anchor: `ImeSnapshot::caret_rect_px`
        /// (physical px, top-left origin) → view DIP → window → screen.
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

    // SAFETY: every method below matches the NSWindowDelegate selector's
    // signature; the window holds its delegate weakly and the view outlives
    // it as the window's content view.
    unsafe impl NSWindowDelegate for TerminalView {
        #[unsafe(method(windowShouldClose:))]
        fn window_should_close(&self, _sender: &NSWindow) -> bool {
            // The ExitApp confirmation (or `Window::post_quit` when no
            // terminal is live) decides; AppKit must never close the
            // window itself (spec §4.6).
            self.dispatch(PendingInput::CloseRequest);
            false
        }

        #[unsafe(method(windowDidBecomeKey:))]
        fn window_did_become_key(&self, _notification: &NSNotification) {
            self.dispatch(PendingInput::Focus(true));
        }

        #[unsafe(method(windowDidResignKey:))]
        fn window_did_resign_key(&self, _notification: &NSNotification) {
            self.dispatch(PendingInput::Focus(false));
        }

        #[unsafe(method(windowDidMiniaturize:))]
        fn window_did_miniaturize(&self, _notification: &NSNotification) {
            self.dispatch(PendingInput::Minimized(true));
        }

        #[unsafe(method(windowDidDeminiaturize:))]
        fn window_did_deminiaturize(&self, _notification: &NSNotification) {
            self.dispatch(PendingInput::Minimized(false));
        }

        #[unsafe(method(windowDidChangeOcclusionState:))]
        fn window_did_change_occlusion_state(&self, _notification: &NSNotification) {
            self.occlusion_changed();
        }

        #[unsafe(method(windowDidMove:))]
        fn window_did_move(&self, _notification: &NSNotification) {
            self.dispatch(PendingInput::GeometryChanged);
        }

        #[unsafe(method(windowDidResize:))]
        fn window_did_resize(&self, _notification: &NSNotification) {
            self.dispatch(PendingInput::GeometryChanged);
        }

        #[unsafe(method(windowDidChangeScreen:))]
        fn window_did_change_screen(&self, _notification: &NSNotification) {
            self.window_changed_screen();
        }

        #[unsafe(method(windowShouldZoom:toFrame:))]
        fn window_should_zoom(&self, _window: &NSWindow, _new_frame: NSRect) -> bool {
            // Title-bar double-click, Window ▸ Zoom and the launch-time
            // `zoom:` all pass through here before the frame changes.
            self.with_window_services(Window::note_will_zoom);
            true
        }

        #[unsafe(method(windowWillEnterFullScreen:))]
        fn window_will_enter_full_screen(&self, _notification: &NSNotification) {
            self.with_window_services(Window::note_will_enter_full_screen);
        }

        #[unsafe(method(windowDidExitFullScreen:))]
        fn window_did_exit_full_screen(&self, _notification: &NSNotification) {
            self.with_window_services(Window::note_did_exit_full_screen);
            self.dispatch(PendingInput::GeometryChanged);
        }

        #[unsafe(method(windowDidFailToEnterFullScreen:))]
        fn window_did_fail_to_enter_full_screen(&self, _window: &NSWindow) {
            self.with_window_services(Window::note_did_exit_full_screen);
        }
    }

    // SAFETY: every method below matches the NSDraggingDestination
    // selector's signature. The two feedback queries borrow the host
    // immutably for one side-effect-free `App` call and release it before
    // returning (spec §2.5 rule 1); the drop itself is queued as a
    // `PendingInput` (rule 2) after the pasteboard read, which runs with no
    // borrow held.
    unsafe impl NSDraggingDestination for TerminalView {
        #[unsafe(method(draggingEntered:))]
        fn dragging_entered(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            self.drag_operation_for(sender)
        }

        #[unsafe(method(draggingUpdated:))]
        fn dragging_updated(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            self.drag_operation_for(sender)
        }

        #[unsafe(method(performDragOperation:))]
        fn perform_drag_operation(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            // No early `return`: `define_class!` maps the `bool` result to
            // `objc2::runtime::Bool` only for the body's tail expression.
            self.handle_perform_drag_operation(sender)
        }
    }
);

/// Bodies of the `define_class!` callbacks above (v0.5.0-mac.5a Task 0).
/// The macro keeps only selector plumbing — `super` forwards and the
/// `bool` tail expressions it converts — and delegates here.
impl TerminalView {
    fn handle_mouse_down(&self, event: &NSEvent, button: MouseButton) {
        // AppKit call first, with no host borrow held (borrow rule 1).
        if let Some(window) = self.window() {
            window.makeFirstResponder(Some(self.as_super()));
        }
        let (x, y) = self.event_px(event);
        let mods = ns_modifiers_to_mods(event.modifierFlags());
        self.dispatch(PendingInput::MouseDown { button, x, y, mods });
    }

    fn handle_mouse_up(&self, event: &NSEvent, button: MouseButton) {
        let (x, y) = self.event_px(event);
        self.dispatch(PendingInput::MouseUp { button, x, y });
    }

    fn handle_scroll_wheel(&self, event: &NSEvent) {
        let (x, y) = self.event_px(event);
        let precise = event.hasPreciseScrollingDeltas();
        let delta_y = if precise {
            event.scrollingDeltaY()
        } else {
            event.deltaY()
        };
        let mods = ns_modifiers_to_mods(event.modifierFlags());
        self.dispatch(PendingInput::Wheel {
            delta_y,
            precise,
            x,
            y,
            mods,
        });
    }

    /// `setFrameSize:` after the `super` forward.
    fn handle_frame_size_changed(&self) {
        self.dispatch(PendingInput::Resize);
        self.render_now();
    }

    /// `viewDidChangeBackingProperties` after the `super` forward.
    fn handle_backing_properties_changed(&self) {
        let scale = backing_scale_factor(self);
        self.metal_layer().setContentsScale(scale);
        self.dispatch(PendingInput::BackingChanged(scale));
        self.render_now();
    }

    /// `keyDown:` (spec §4.2 steps 0-4).
    fn handle_key_down(&self, event: &NSEvent) {
        let flags = event.modifierFlags();
        // Step 0: a Command chord only gets here when neither the router
        // (`performKeyEquivalent:`) nor a menu item took it; it never
        // reaches the PTY or `interpretKeyEvents:` (spec §1-3).
        if flags.contains(NSEventModifierFlags::Command) {
            return;
        }
        // Step 2: while the IME has marked text every key is its.
        if self.ivars().ime.get().marked_len_utf16.is_none() {
            let chars = event.charactersIgnoringModifiers().map(|s| s.to_string());
            // Steps 1 + 3.
            if let Some(input) = key_down_input(event.keyCode(), chars.as_deref(), flags)
                && self.route_key_down(input) == KeyRouted::Consumed
            {
                return;
            }
        }
        // Step 4, with no borrow held: AppKit re-enters `insertText:` /
        // `setMarkedText:` / `doCommandBySelector:` from in here
        // (mac.0 spike-05: without this forward no NSTextInputClient
        // callback fires).
        self.interpretKeyEvents(&NSArray::from_slice(&[event]));
    }

    /// `performKeyEquivalent:`'s decision: a Command keydown the router
    /// consumed.
    fn key_equivalent_consumed(&self, event: &NSEvent) -> bool {
        let flags = event.modifierFlags();
        event.r#type() == NSEventType::KeyDown && flags.contains(NSEventModifierFlags::Command) && {
            let chars = event.charactersIgnoringModifiers().map(|s| s.to_string());
            key_down_input(event.keyCode(), chars.as_deref(), flags)
                .is_some_and(|input| self.route_key_equivalent(input) == KeyRouted::Consumed)
        }
    }

    /// `flagsChanged:` before the `super` forward: report Control and
    /// Command releases.
    fn handle_flags_changed(&self, event: &NSEvent) {
        let flags = event.modifierFlags();
        let ctrl = flags.contains(NSEventModifierFlags::Control);
        if self.ivars().ctrl_down.replace(ctrl) && !ctrl {
            // Kept for parity with Windows' WM_KEYUP(VK_CONTROL); the Mac
            // scheme does not commit on it.
            self.dispatch(PendingInput::KeyUp(VK_CONTROL));
        }
        let cmd = flags.contains(NSEventModifierFlags::Command);
        if self.ivars().cmd_down.replace(cmd) && !cmd {
            // Releasing Command commits a Cmd+↑/↓ project cycle.
            self.dispatch(PendingInput::KeyUp(
                ShortcutScheme::Mac.primary_release_vk(),
            ));
        }
    }

    /// `setMarkedText:selectedRange:replacementRange:`.
    fn handle_set_marked_text(&self, string: &AnyObject, selected_range: NSRange) {
        let text = ns_object_to_string(string);
        let selected = (selected_range.location, selected_range.length);
        // Attributes are read here, inside the callback, because the
        // AppKit object does not outlive it; no host borrow is held.
        let decoration = string
            .downcast_ref::<NSAttributedString>()
            .map(|attributed| {
                marked_decoration(text.encode_utf16().count(), &marked_segments(attributed))
            });
        match decoration {
            Some(decoration) => self.dispatch(PendingInput::ImeSetMarkedDecorated {
                text,
                selected,
                decoration,
            }),
            None => self.dispatch(PendingInput::ImeSetMarked { text, selected }),
        }
    }

    /// `firstRectForCharacterRange:actualRange:`'s screen rect.
    fn ime_first_rect(&self) -> NSRect {
        let (x, y, w, h) = self.ivars().ime.get().caret_rect_px;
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

    /// Run `f` on the `Window` services clone, if `boot` has set it.
    fn with_window_services(&self, f: impl FnOnce(&Window)) {
        if let Some(services) = self.window_services() {
            f(&services);
        }
    }

    /// `performDragOperation:`: queue the Finder drop if the gate allows
    /// it and the pasteboard carries file URLs.
    fn handle_perform_drag_operation(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
        let (x, y) = dragging_point_px(self, sender);
        let paths = if self.drop_accepts(x, y) == Some(false) {
            Vec::new()
        } else {
            file_paths_from_pasteboard(&sender.draggingPasteboard())
        };
        let accepted = !paths.is_empty();
        if accepted {
            self.dispatch(PendingInput::DropFiles { paths, x, y });
        }
        accepted
    }
}

/// `validAttributesForMarkedText`: ask the input method for clause
/// segments and underline styles (spec §5-3).
fn marked_text_attribute_keys() -> Retained<NSArray<NSAttributedStringKey>> {
    // SAFETY: AppKit's exported attribute-name statics, valid for
    // the life of the process.
    let keys = unsafe {
        [
            NSMarkedClauseSegmentAttributeName,
            NSUnderlineStyleAttributeName,
        ]
    };
    NSArray::from_slice(&keys)
}

impl TerminalView {
    /// Creates a `TerminalView` hosted by a `CAMetalLayer`. The `App` is
    /// built later by [`TerminalView::boot`], once the view is in its
    /// window (so the real backing scale factor is known).
    pub(super) fn new(
        mtm: MainThreadMarker,
        frame: NSRect,
        redraw: RedrawScheduler,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TerminalViewIvars {
            host: RefCell::new(None),
            pending: RefCell::new(VecDeque::new()),
            redraw,
            tracking_area: RefCell::new(None),
            ime: Cell::new(ImeSnapshot::default()),
            ctrl_down: Cell::new(false),
            services: RefCell::new(None),
            cmd_down: Cell::new(false),
        });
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
        // Hover must work before AppKit's first `updateTrackingAreas`.
        this.install_tracking_area();
        // Finder file drops (spec §4-1). No host exists yet; nothing borrowed.
        register_drag_types(&this);
        this
    }

    /// Replace this view's hover tracking area (spec §4.1). With
    /// `InVisibleRect` AppKit keeps the rect in sync itself, so the rect
    /// passed here is ignored.
    fn install_tracking_area(&self) {
        // Each `borrow_mut()` below is short-lived and dropped before the
        // AppKit call that follows it — holding the `RefCell` borrow across
        // `removeTrackingArea:` / `addTrackingArea:` would violate the "never
        // hold a borrow across an AppKit call" rule (spec §2.5) since those
        // calls can re-enter this view (e.g. via a delegate callback).
        let old = self.ivars().tracking_area.borrow_mut().take();
        if let Some(old) = old {
            self.removeTrackingArea(&old);
        }
        let options = NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::ActiveInKeyWindow
            | NSTrackingAreaOptions::InVisibleRect;
        // SAFETY: the owner is this view, which implements the
        // `mouseMoved:` / `mouseExited:` messages the options request;
        // the tracking area does not retain its owner, and the view
        // removes the area before replacing it. No user info is passed.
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

    /// The event's location in this view as physical px, top-left origin
    /// (the view is flipped, so no Y flip; spec §4.1).
    fn event_px(&self, event: &NSEvent) -> (i32, i32) {
        let p = self.convertPoint_fromView(event.locationInWindow(), None);
        view_point_to_px(p.x, p.y, backing_scale_factor(self))
    }

    fn dispatch_mouse_move(&self, event: &NSEvent) {
        let (x, y) = self.event_px(event);
        let buttons = pressed_buttons_to_mask(NSEvent::pressedMouseButtons());
        let mods = ns_modifiers_to_mods(event.modifierFlags());
        self.dispatch(PendingInput::MouseMove {
            x,
            y,
            buttons,
            mods,
        });
    }

    /// The `Window` services clone; the `RefCell` borrow ends before the
    /// caller makes any AppKit call.
    fn window_services(&self) -> Option<Window> {
        self.ivars().services.borrow().clone()
    }

    /// Downcasts `self.layer()` back to `CAMetalLayer`.
    pub(super) fn metal_layer(&self) -> Retained<CAMetalLayer> {
        self.layer()
            .expect("setLayer(Some(&metal_layer)) must run before metal_layer() is called")
            .downcast::<CAMetalLayer>()
            .expect("TerminalView's installed layer must remain a CAMetalLayer")
    }

    /// Build the Metal backend, `Window` and `App`, install the host, then
    /// wire the render callback and tick timers (spec §4.7). Call after
    /// the view is its window's content view.
    pub(super) fn boot(&self, mtm: MainThreadMarker, args: BootArgs) -> anyhow::Result<()> {
        let scale = backing_scale_factor(self);
        let layer = self.metal_layer();
        layer.setContentsScale(scale);
        let size = self.bounds().size;
        let (w_px, h_px) = physical_size(size.width, size.height, scale);

        let mut backend = MetalBackend::new(layer)
            .map_err(|e| anyhow::anyhow!("failed to create MetalBackend: {e:?}"))?;
        backend
            .resize(w_px, h_px)
            .map_err(|e| anyhow::anyhow!("failed to size MetalBackend: {e:?}"))?;

        let redraw = self.ivars().redraw.clone();
        let window = Window::new(mtm, self, redraw.clone());
        *self.ivars().services.borrow_mut() = Some(window.clone());
        let wake = window.make_wake_fn();
        let app = App::new_macos(
            backend,
            window,
            wake,
            &args.config,
            scale as f32,
            args.workspace,
            args.cli_shell,
            args.settings,
            args.cli,
            args.previous_crashes,
            args.persistence,
            args.hook_dir,
        )?;

        *self.ivars().host.borrow_mut() = Some(MacHost::new(app, MacInputHost::new(redraw, scale)));
        self.install_callbacks(mtm);
        // Apply anything AppKit delivered while the host did not exist yet
        // (the `setContentView:` resize, early focus).
        self.drain_pending_inputs();
        Ok(())
    }

    /// Point the redraw scheduler and the tick threads at this view. The
    /// closures hold a weak reference so the view's own scheduler does not
    /// keep it alive.
    fn install_callbacks(&self, mtm: MainThreadMarker) {
        let view = Weak::new(self);
        self.ivars().redraw.set_render_callback(
            mtm,
            Box::new(move || {
                if let Some(view) = view.load() {
                    view.render_now();
                }
            }),
        );
        let anim_view = Weak::new(self);
        let blink_view = Weak::new(self);
        start_tick_threads(
            mtm,
            Box::new(move || {
                if let Some(view) = anim_view.load() {
                    view.dispatch(PendingInput::AnimTick);
                }
            }),
            Box::new(move || {
                if let Some(view) = blink_view.load() {
                    view.dispatch(PendingInput::BlinkTick);
                }
            }),
        );
        // v0.5.0-mac.5a spec §2-1 / §2-2: re-probe on every OS power
        // notification and apply through the pending queue.
        let power_view = Weak::new(self);
        let low_power_view = Weak::new(self);
        install_power_observers(
            mtm,
            Box::new(move || {
                if let Some(view) = power_view.load() {
                    view.dispatch(PendingInput::PowerSource(query_power_source()));
                }
            }),
            Box::new(move || {
                if let Some(view) = low_power_view.load() {
                    view.dispatch(PendingInput::LowPowerMode(query_low_power_mode()));
                }
            }),
        );
    }

    /// The single render entry (D11). If the host is already borrowed (a
    /// re-entrant `drawRect:` / `setFrameSize:`), the frame is retried on
    /// the next main-queue turn instead of being skipped for good.
    pub fn render_now(&self) {
        let ivars = self.ivars();
        match ivars.host.try_borrow_mut() {
            Ok(mut guard) => {
                if let Some(host) = guard.as_mut() {
                    host.render();
                }
            }
            Err(_) => {
                ivars.redraw.request();
                return;
            }
        }
        self.drain_pending_inputs();
    }

    /// Queue `input` and apply everything queued if the host is free.
    pub(super) fn dispatch(&self, input: PendingInput) {
        self.ivars().pending.borrow_mut().push_back(input);
        self.drain_pending_inputs();
    }

    /// Queue a main-menu command (borrow rule 2); `menu::MenuTarget`'s
    /// `menuAction:` calls this.
    pub(crate) fn dispatch_menu_command(&self, cmd: MenuCommand) {
        self.dispatch(PendingInput::Menu(cmd));
    }

    /// `validateMenuItem:` answer, via a shared borrow. `false` before
    /// boot. If the host is busy (validation re-entered during an `App`
    /// call) answer `true`: `App::dispatch_menu` re-checks
    /// `menu_item_enabled` before acting, so a stale "enabled" can never
    /// run a disabled command.
    pub(crate) fn menu_item_enabled(&self, cmd: MenuCommand) -> bool {
        match self.ivars().host.try_borrow() {
            Ok(guard) => guard
                .as_ref()
                .is_some_and(|host| host.app.menu_item_enabled(cmd)),
            Err(_) => true,
        }
    }

    fn drain_pending_inputs(&self) {
        let ivars = self.ivars();
        drain_pending(
            &ivars.pending,
            || {
                let guard = ivars.host.try_borrow_mut().ok()?;
                RefMut::filter_map(guard, Option::as_mut).ok()
            },
            |host, input| host.apply(input),
        );
        self.refresh_ime_snapshot();
    }

    /// Route a keydown with a direct borrow, since `keyDown:` needs the
    /// `KeyRouted` answer. If the host is busy (or not booted yet) the key
    /// is queued and reported `Consumed`, so `interpretKeyEvents:` never
    /// runs for it: the queued key is still routed once `drain_pending`
    /// picks it up, but a plain letter typed at that moment would be lost,
    /// since only `interpretKeyEvents:` can turn it into an `insertText:`
    /// call. Practically unreachable: `keyDown:` only ever arrives from
    /// the top-level AppKit run loop, which never re-enters while `host`
    /// is borrowed for the duration of this call.
    fn route_key_down(&self, input: KeyDownInput) -> KeyRouted {
        let ivars = self.ivars();
        let routed = self.try_key_down(input).unwrap_or_else(|| {
            tracing::debug!(?input, "host busy on keyDown:; key queued");
            ivars
                .pending
                .borrow_mut()
                .push_back(PendingInput::Key(input));
            KeyRouted::Consumed
        });
        self.drain_pending_inputs();
        routed
    }

    /// Route a `performKeyEquivalent:` Command chord without queuing it.
    /// Unlike `route_key_down`, a busy (or not yet booted) host reports
    /// `NotConsumed`: queuing it would answer `YES` and keep ⌘H / ⌘M / ⌘Q
    /// from AppKit (spec §1-3). The cost is that a noriba ⌘ shortcut
    /// pressed at that moment is lost (`keyDown:` drops Command chords);
    /// as with `route_key_down`, the top-level run loop never delivers a
    /// key while the host is borrowed, so only a pre-boot key can hit it.
    fn route_key_equivalent(&self, input: KeyDownInput) -> KeyRouted {
        let routed = self.try_key_down(input);
        if routed.is_none() {
            tracing::debug!(?input, "host busy on performKeyEquivalent:; left to AppKit");
        }
        self.drain_pending_inputs();
        routed.unwrap_or(KeyRouted::NotConsumed)
    }

    /// `MacHost::key_down` with a direct borrow, released on return;
    /// `None` while the host is busy or not booted yet.
    fn try_key_down(&self, input: KeyDownInput) -> Option<KeyRouted> {
        let mut guard = self.ivars().host.try_borrow_mut().ok()?;
        guard.as_mut().map(|host| host.key_down(input))
    }

    /// Whether a modal is up, via a shared borrow released on return;
    /// `None` while the host is busy, `Some(false)` before boot.
    pub(super) fn modal_open(&self) -> Option<bool> {
        let guard = self.ivars().host.try_borrow().ok()?;
        Some(
            guard
                .as_ref()
                .is_some_and(|host| !host.app.modal_stack().is_empty()),
        )
    }

    /// Re-read the `NSTextInputClient` answers from the `App` (borrow rule
    /// 4). Skipped while the host is borrowed; the outer frame refreshes
    /// once it releases.
    fn refresh_ime_snapshot(&self) {
        let ivars = self.ivars();
        if let Ok(guard) = ivars.host.try_borrow()
            && let Some(host) = guard.as_ref()
        {
            ivars.ime.set(host.ime_snapshot());
        }
    }

    /// The drop gate at `(x, y)` (physical px) for the drag callbacks that
    /// must answer synchronously. Borrows the host immutably for exactly one
    /// side-effect-free `App` call (borrow rule 1). `None` while the host is
    /// mutably borrowed (AppKit re-entrancy); `Some(false)` before boot.
    fn drop_accepts(&self, x: i32, y: i32) -> Option<bool> {
        let guard = self.ivars().host.try_borrow().ok()?;
        Some(
            guard
                .as_ref()
                .is_some_and(|host| host.app.drop_would_accept(x, y)),
        )
    }

    /// `draggingEntered:` / `draggingUpdated:` feedback: `Copy` over the
    /// main terminal body when a drop would be accepted, `None` (the
    /// forbidden cursor) elsewhere.
    fn drag_operation_for(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
        let (x, y) = dragging_point_px(self, sender);
        drag_operation(self.drop_accepts(x, y))
    }
}
