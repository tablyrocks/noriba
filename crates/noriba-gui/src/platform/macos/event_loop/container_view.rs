//! `ContainerView` (v0.5.0 spec §5.2): the main window's content view. It
//! holds the terminal (and later the viewer page),
//! draws nothing, and is where key equivalents ask the router: AppKit asks
//! it before any of its subviews, so a chord is decided once whichever of
//! them has focus. While a sheet is attached the sheet's `ModalView` asks
//! instead (v0.4.20).

use std::cell::Cell;

use objc2::rc::{Retained, Weak};
use objc2::runtime::Sel;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSEvent, NSEventType, NSResponder, NSView};
use objc2_foundation::{MainThreadMarker, NSRect};

use crate::app::key_mods_from_bits;
use crate::platform::macos::browser::{edit_target, responder_in_browser};
use crate::platform::macos::os_state;
use crate::platform::macos::viewer::responder_in_page;
use crate::platform::macos::webview_common::edit::{key_edit_selector, send_edit_action};
use crate::shortcut::ShortcutScheme;
use crate::viewer::keys::page_owns_key;

use super::{TerminalView, key_down_input};

/// Instance variables for `ContainerView`.
pub struct ContainerViewIvars {
    /// The terminal subview. Weak: the window's view hierarchy (and
    /// `MainWindow`) own it.
    terminal: Weak<TerminalView>,
    /// #169: the edit chord last left to the focused browser page (its
    /// event's timestamp and key code), to know it again when WebKit sends
    /// it back unused (`browser_edit_pass`).
    page_chord: Cell<Option<(f64, u16)>>,
}

define_class!(
    // SAFETY:
    // - NSView has no subclassing requirements beyond what is overridden
    //   here.
    // - `ContainerView` does not implement `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaContainerView"]
    #[ivars = ContainerViewIvars]
    pub struct ContainerView;

    impl ContainerView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        /// Command chords, before any subview and the menu bar see them
        /// (mac.4 spec §1-3: the router is the only decision point).
        /// Consumed → `YES`, so a menu item with the same key equivalent
        /// does not fire; otherwise `super` (the subviews, then AppKit tries
        /// the main menu: ⌘H / ⌘M / ⌘Q …). While a modal sheet is attached
        /// the sheet's `ModalView` has already asked the router, so this
        /// view does not ask again (v0.4.20 spec §4.1).
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            // No early `return`: `define_class!` converts only the tail
            // expression to the selector's `Bool`.
            self.key_equivalent(event)
        }
    }
);

impl ContainerView {
    /// A flipped, autoresizing container for `terminal`, which the caller
    /// adds as a subview.
    pub(crate) fn new(
        mtm: MainThreadMarker,
        frame: NSRect,
        terminal: &TerminalView,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ContainerViewIvars {
            terminal: Weak::new(terminal),
            page_chord: Cell::new(None),
        });
        // SAFETY: `initWithFrame:` is NSView's designated initializer; `this`
        // is freshly allocated and `frame` is a valid, finite NSRect.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        this
    }

    /// The terminal view, while it is alive.
    pub(crate) fn terminal(&self) -> Option<Retained<TerminalView>> {
        self.ivars().terminal.load()
    }

    /// Whether a page has focus and `event` is one of its edit
    /// chords (Cmd+C / V / A / X / Z), which the page handles itself (spec
    /// §4.4); every other chord still reaches the router before the page.
    /// Side-effect free: WebKit re-sends the key equivalents the page did
    /// not use, so the same event may be asked about twice (spike M2 (e)).
    fn page_owns(&self, event: &NSEvent) -> bool {
        if event.r#type() != NSEventType::KeyDown || !self.page_has_focus() {
            return false;
        }
        let flags = event.modifierFlags();
        let chars = event.charactersIgnoringModifiers().map(|s| s.to_string());
        key_down_input(event.keyCode(), chars.as_deref(), flags).is_some_and(|input| {
            input.vk.is_some_and(|vk| {
                page_owns_key(vk, key_mods_from_bits(input.mods), ShortcutScheme::Mac)
            })
        })
    }

    /// `performKeyEquivalent:` (see the method's comment).
    fn key_equivalent(&self, event: &NSEvent) -> bool {
        if let Some((first, sel)) = self.browser_edit_chord(event) {
            return self.browser_edit_pass(event, &first, sel);
        }
        let consumed = self.asks_router(event)
            && self
                .terminal()
                .is_some_and(|t| t.key_equivalent_consumed(event));
        consumed || self.super_key_equivalent(event)
    }

    /// NSView's `performKeyEquivalent:`: AppKit's key-equivalent search
    /// goes on (the subviews, then the menu bar).
    fn super_key_equivalent(&self, event: &NSEvent) -> bool {
        // SAFETY: forwarding to NSView's performKeyEquivalent:.
        unsafe { msg_send![super(self), performKeyEquivalent: event] }
    }

    /// #169: while a browser page has focus, Cmd+X / Cmd+A / Cmd+Z /
    /// Shift+Cmd+Z have no menu item to carry them, so the matching edit
    /// action is sent down the page's responder chain from here: the first
    /// responder and the action when `event` is such a chord. Never for the
    /// viewer page, which handles its own keys, and never while a modal is
    /// in front of the page (`browser::edit_target`). Side-effect free.
    fn browser_edit_chord(&self, event: &NSEvent) -> Option<(Retained<NSResponder>, Sel)> {
        if event.r#type() != NSEventType::KeyDown {
            return None;
        }
        let first = self.terminal().and_then(|t| edit_target(&t))?;
        let flags = event.modifierFlags();
        let chars = event.charactersIgnoringModifiers().map(|s| s.to_string());
        let input = key_down_input(event.keyCode(), chars.as_deref(), flags)?;
        let sel = key_edit_selector(input.vk?, key_mods_from_bits(input.mods))?;
        Some((first, sel))
    }

    /// One pass of an edit chord of the focused browser page. The page's
    /// own script comes first: WKWebView hands a Command chord to the page
    /// as a `keydown` and sends the same event again only when the page did
    /// not use it. So the first pass only remembers the event and leaves it
    /// to the page; the native action is sent on WebKit's second pass (the
    /// same timestamp and key code), or at once when WebKit did not take
    /// the chord for the page at all. The router is never asked for it.
    fn browser_edit_pass(&self, event: &NSEvent, first: &NSResponder, sel: Sel) -> bool {
        let chord = (event.timestamp(), event.keyCode());
        if self.ivars().page_chord.take() == Some(chord) {
            // Back from the page unused.
            return send_edit_action(first, sel) || self.super_key_equivalent(event);
        }
        self.ivars().page_chord.set(Some(chord));
        if self.super_key_equivalent(event) {
            return true;
        }
        // Nobody took it, so nothing comes back: act now.
        self.ivars().page_chord.set(None);
        send_edit_action(first, sel)
    }

    /// Whether a page (the viewer's or a browser's, or a view inside one)
    /// is the window's first responder.
    pub fn page_has_focus(&self) -> bool {
        self.viewer_page_has_focus() || self.browser_page_has_focus()
    }

    /// Whether the viewer page (or a view inside it) is the window's first
    /// responder.
    pub fn viewer_page_has_focus(&self) -> bool {
        self.window()
            .and_then(|w| w.firstResponder())
            .is_some_and(|r| responder_in_page(self, &r))
    }

    /// Whether a browser page (or a view inside it) is the window's first
    /// responder (#169).
    pub fn browser_page_has_focus(&self) -> bool {
        self.window()
            .and_then(|w| w.firstResponder())
            .is_some_and(|r| responder_in_browser(self, &r))
    }

    /// Whether `performKeyEquivalent:` asks the router for `event`: not
    /// while a sheet is attached (its `ModalView` asks) nor for the page's
    /// own edit chords. Side-effect free.
    fn asks_router(&self, event: &NSEvent) -> bool {
        let sheet_up = self
            .window()
            .is_some_and(|w| os_state::has_attached_sheet(&w));
        !sheet_up && !self.page_owns(event)
    }

    /// Test-only: [`Self::asks_router`] (without asking the router or
    /// calling `super`).
    #[doc(hidden)]
    pub fn test_would_ask_router(&self, event: &NSEvent) -> bool {
        self.asks_router(event)
    }
}
