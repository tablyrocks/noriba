//! `ContainerView` (v0.5.0 spec §5.2): the main window's content view. It
//! holds the terminal (and later the viewer page and the toast overlay),
//! draws nothing, and is where key equivalents ask the router: AppKit asks
//! it before any of its subviews, so a chord is decided once whichever of
//! them has focus. While a sheet is attached the sheet's `ModalView` asks
//! instead (v0.4.20).

use objc2::rc::{Retained, Weak};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSEvent, NSView};
use objc2_foundation::{MainThreadMarker, NSRect};

use crate::platform::macos::os_state;

use super::TerminalView;

/// Instance variables for `ContainerView`.
pub struct ContainerViewIvars {
    /// The terminal subview. Weak: the window's view hierarchy (and
    /// `MainWindow`) own it.
    terminal: Weak<TerminalView>,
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
            let sheet_up = self
                .window()
                .is_some_and(|w| os_state::has_attached_sheet(&w));
            let consumed = !sheet_up
                && !self.page_owns(event)
                && self
                    .terminal()
                    .is_some_and(|t| t.key_equivalent_consumed(event));
            if consumed {
                true
            } else {
                // SAFETY: forwarding to NSView's performKeyEquivalent: keeps
                // AppKit's key-equivalent search (subviews, then the menu bar).
                unsafe { msg_send![super(self), performKeyEquivalent: event] }
            }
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

    /// Whether the viewer page has focus and `event` is one of its edit
    /// chords, which the page handles itself. No page exists yet, so never.
    fn page_owns(&self, _event: &NSEvent) -> bool {
        false
    }
}
