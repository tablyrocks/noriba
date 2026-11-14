//! `NoribaBrowserView`: the browser's `WKWebView` subclass (#169). It
//! decides who may give the page the keyboard (spec §4 [focus]) and trims
//! the context menu (spec §4 [context menu]).
//!
//! Focus: the page becomes first responder only for a press of the user
//! inside it (a one-shot mark set by `mouseDown:` and its siblings) or for
//! the host's own request (`apply`, the App declared `focus`). Anything
//! else (a page script's `focus()`, a load, the key view loop) is refused.

use std::cell::Cell;

use objc2::rc::{Retained, Weak};
use objc2::{ClassType, DefinedClass, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{NSEvent, NSMenu, NSResponder, NSUserInterfaceItemIdentification, NSView};
use objc2_foundation::{MainThreadMarker, NSObjectProtocol, NSRect};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration};

use crate::browser::event::BrowserEvent;
use crate::browser::focus::{BrowserGotFocus, browser_got_focus};
use crate::platform::macos::event_loop::TerminalView;
use crate::platform::macos::webview_common::responder_in;
use crate::state::ids::TerminalId;

/// The context menu items that stay (spec §4): copy, paste, copy link,
/// copy image, back, forward, reload. These are the identifiers WebKit
/// gives its items, read from real menus (macOS 27.0 / WebKit 22625,
/// `browser_guards::a_real_context_menu_keeps_only_the_allowed_items`).
///
/// Not listed, on purpose: WebKit has no "Select All" item, and its "Cut"
/// item has no identifier of its own (it reports the generic
/// `forwardContextMenuAction:` every unnamed item shares), so neither can
/// be told apart safely. Cmd+X and Cmd+A still work (`webview_common::edit`).
pub const MAC_ALLOWED_MENU_TAGS: &[&str] = &[
    "WKMenuItemIdentifierCopy",
    "WKMenuItemIdentifierPaste",
    "WKMenuItemIdentifierCopyLink",
    "WKMenuItemIdentifierCopyImage",
    "WKMenuItemIdentifierGoBack",
    "WKMenuItemIdentifierGoForward",
    "WKMenuItemIdentifierReload",
];

/// Whether a context menu item with `identifier` is kept.
pub(crate) fn mac_menu_item_allowed(identifier: &str) -> bool {
    MAC_ALLOWED_MENU_TAGS.contains(&identifier)
}

/// What stays of a menu whose items have these identifiers (`None`: a
/// separator): the allowed items, with no separator first, last or doubled.
/// Returns the indexes to keep. An item without an identifier is dropped.
pub(crate) fn menu_items_kept(items: &[Option<String>]) -> Vec<usize> {
    let mut kept: Vec<usize> = Vec::new();
    let mut separator: Option<usize> = None;
    for (i, item) in items.iter().enumerate() {
        match item {
            None => {
                if !kept.is_empty() {
                    separator = Some(i);
                }
            }
            Some(id) if mac_menu_item_allowed(id) => {
                kept.extend(separator.take());
                kept.push(i);
            }
            Some(_) => {}
        }
    }
    kept
}

thread_local! {
    /// Test-only: the identifiers of every context menu opened while a test
    /// probes (`None`: off), before and after the trim; a probed menu is
    /// cancelled at once so no test waits in menu tracking.
    static MENU_PROBE: std::cell::RefCell<Option<Vec<MenuSeen>>> =
        const { std::cell::RefCell::new(None) };
}

/// What a probed context menu held (`None`: a separator).
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuSeen {
    pub before: Vec<Option<String>>,
    pub after: Vec<Option<String>>,
}

/// Test-only: start (`true`) or stop probing context menus.
pub(super) fn probe_menus(on: bool) {
    MENU_PROBE.with(|p| *p.borrow_mut() = on.then(Vec::new));
}

/// Test-only: the menus probed since the last take.
pub(super) fn take_probed_menus() -> Vec<MenuSeen> {
    MENU_PROBE.with(|p| {
        p.borrow_mut()
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    })
}

/// The identifiers of `menu`'s items in order (`None`: a separator; an item
/// without an identifier reads as an empty one).
fn identifiers(menu: &NSMenu) -> Vec<Option<String>> {
    menu.itemArray()
        .iter()
        .map(|item| {
            (!item.isSeparatorItem())
                .then(|| item.identifier().map(|s| s.to_string()).unwrap_or_default())
        })
        .collect()
}

/// Remove every item of `menu` that is not allowed (see [`menu_items_kept`]).
pub(super) fn trim_menu(menu: &NSMenu) {
    let before = identifiers(menu);
    let kept = menu_items_kept(&before);
    let items = menu.itemArray();
    for (i, item) in items.iter().enumerate() {
        if !kept.contains(&i) {
            menu.removeItem(&item);
        }
    }
    let probing = MENU_PROBE.with(|p| {
        let mut p = p.borrow_mut();
        if let Some(seen) = p.as_mut() {
            seen.push(MenuSeen {
                before,
                after: identifiers(menu),
            });
        }
        p.is_some()
    });
    if probing {
        cancel_tracking_soon(menu);
    }
}

/// Test-only: end the tracking of `menu` on the next main-queue turn (the
/// queue is served while a menu tracks).
fn cancel_tracking_soon(menu: &NSMenu) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let menu = dispatch2::MainThreadBound::new(menu.retain(), mtm);
    dispatch2::DispatchQueue::main().exec_async(move || {
        if let Some(mtm) = MainThreadMarker::new() {
            menu.get(mtm).cancelTrackingWithoutAnimation();
        }
    });
}

pub struct BrowserViewIvars {
    /// Where focus changes go (weak: the view owns the App, which owns the
    /// window services that own the page).
    terminal: Weak<TerminalView>,
    tid: TerminalId,
    /// The one-shot mark of a press of the user inside the page.
    user_action: Cell<bool>,
    /// The host is asking for focus right now (`focus_for_host`).
    host_request: Cell<bool>,
    /// Test-only: `becomeFirstResponder` calls refused so far.
    refused: Cell<u32>,
}

define_class!(
    // SAFETY:
    // - WKWebView allows subclassing; every override calls `super` and only
    //   adds a decision or a report.
    // - `NoribaBrowserView` does not implement `Drop`.
    #[unsafe(super(WKWebView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaBrowserView"]
    #[ivars = BrowserViewIvars]
    pub struct NoribaBrowserView;

    unsafe impl NSObjectProtocol for NoribaBrowserView {}

    impl NoribaBrowserView {
        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            self.take_focus()
        }

        #[unsafe(method(resignFirstResponder))]
        fn resign_first_responder(&self) -> bool {
            // SAFETY: forwarding to WKWebView's resignFirstResponder.
            let resigned: bool = unsafe { msg_send![super(self), resignFirstResponder] };
            if resigned {
                self.report_focus(false);
            }
            resigned
        }

        /// A key pressed in the page: the user's action (the download flood
        /// gate), then WKWebView's own handling.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            self.user_pressed();
            // SAFETY: forwarding to WKWebView's keyDown:.
            unsafe { msg_send![super(self), keyDown: event] }
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.focus_for_press();
            // SAFETY: forwarding to WKWebView's mouseDown:.
            unsafe { msg_send![super(self), mouseDown: event] }
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.focus_for_press();
            // SAFETY: forwarding to WKWebView's rightMouseDown:.
            unsafe { msg_send![super(self), rightMouseDown: event] }
        }

        #[unsafe(method(otherMouseDown:))]
        fn other_mouse_down(&self, event: &NSEvent) {
            self.focus_for_press();
            // SAFETY: forwarding to WKWebView's otherMouseDown:.
            unsafe { msg_send![super(self), otherMouseDown: event] }
        }

        /// AppKit is about to show the page's context menu: only the
        /// allowed items stay (spec §4 [context menu]).
        #[unsafe(method(willOpenMenu:withEvent:))]
        fn will_open_menu(&self, menu: &NSMenu, event: &NSEvent) {
            // SAFETY: forwarding to WKWebView's willOpenMenu:withEvent:.
            let () = unsafe { msg_send![super(self), willOpenMenu: menu, withEvent: event] };
            trim_menu(menu);
        }
    }
);

impl NoribaBrowserView {
    /// A browser view at `frame` built from `config` for `tid`; `None` when
    /// WebKit's initializer returns nil.
    pub(super) fn new(
        mtm: MainThreadMarker,
        frame: NSRect,
        config: &WKWebViewConfiguration,
        terminal: &TerminalView,
        tid: TerminalId,
    ) -> Option<Retained<Self>> {
        let this = Self::alloc(mtm).set_ivars(BrowserViewIvars {
            terminal: Weak::new(terminal),
            tid,
            user_action: Cell::new(false),
            host_request: Cell::new(false),
            refused: Cell::new(0),
        });
        // SAFETY: `initWithFrame:configuration:` is WKWebView's designated
        // initializer; `config` is a valid configuration and `frame` a
        // finite rect.
        unsafe { msg_send![super(this), initWithFrame: frame, configuration: config] }
    }

    /// The view as a plain `NSView`.
    pub(super) fn as_view(&self) -> &NSView {
        self.as_super().as_super()
    }

    /// The view as a plain `WKWebView`.
    pub(super) fn as_web(&self) -> &WKWebView {
        self.as_super()
    }

    /// Test-only: `becomeFirstResponder` calls refused so far.
    pub(super) fn refused(&self) -> u32 {
        self.ivars().refused.get()
    }

    /// Whether this view (or a view inside it) is `responder`.
    pub(super) fn holds(&self, responder: &NSResponder) -> bool {
        responder_in(self.as_view(), responder)
    }

    /// `becomeFirstResponder`: accepted for the user's press or the host's
    /// request only (`browser_got_focus`); a press is reported to the App.
    fn take_focus(&self) -> bool {
        let ivars = self.ivars();
        let user = ivars.user_action.replace(false);
        let requested = ivars.host_request.get();
        // On macOS the host's request is synchronous (this call is made
        // inside `focus_for_host`), so "a move is pending" and "it is still
        // wanted" are the same fact.
        let decision = browser_got_focus(user, requested, requested);
        if decision == BrowserGotFocus::HandBack {
            ivars.refused.set(ivars.refused.get().saturating_add(1));
            return false;
        }
        // SAFETY: forwarding to WKWebView's becomeFirstResponder.
        let accepted: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
        if accepted && decision == BrowserGotFocus::Report {
            self.report_focus(true);
        }
        accepted
    }

    /// A press inside the page: the user's action. The page takes the
    /// keyboard for it now (AppKit asks before `mouseDown:` arrives, when no
    /// mark is set yet, and is refused), and the mark never outlives the
    /// press.
    fn focus_for_press(&self) {
        self.user_pressed();
        let Some(window) = self.window() else {
            return;
        };
        let has_focus = window.firstResponder().is_some_and(|r| self.holds(&r));
        if !has_focus {
            self.ivars().user_action.set(true);
            window.makeFirstResponder(Some(self.as_view()));
            self.ivars().user_action.set(false);
        }
    }

    /// The user pressed a mouse button or a key in the page: the host
    /// records it for the page's download flood gate.
    fn user_pressed(&self) {
        if let Some(window) = self
            .ivars()
            .terminal
            .load()
            .and_then(|t| t.window_services_handle())
        {
            window.browser_user_pressed(self.ivars().tid);
        }
    }

    /// The host's own focus request (the App declared `focus`): `true` when
    /// the view is first responder afterwards. Nothing is reported.
    pub(super) fn focus_for_host(&self) -> bool {
        let Some(window) = self.window() else {
            return false;
        };
        self.ivars().host_request.set(true);
        let ok = window.makeFirstResponder(Some(self.as_view()));
        self.ivars().host_request.set(false);
        ok
    }

    /// Record the real focus in the browser host (so `apply` knows it), then
    /// tell the App. Both or neither (`Window::browser_focus_reported`).
    fn report_focus(&self, focused: bool) {
        let tid = self.ivars().tid;
        if let Some(window) = self
            .ivars()
            .terminal
            .load()
            .and_then(|t| t.window_services_handle())
            // Not recorded (the host is busy): not reported either, so the
            // host and the App never disagree about the page's focus.
            && window.browser_focus_reported(tid, focused)
        {
            super::send_event(&window, tid, BrowserEvent::Focus(focused));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(items: &[Option<&str>]) -> Vec<Option<String>> {
        items.iter().map(|i| i.map(str::to_owned)).collect()
    }

    #[test]
    fn only_the_allowed_items_stay_and_separators_are_tidied() {
        let menu = ids(&[
            Some("WKMenuItemIdentifierOpenLinkInNewWindow"),
            Some("WKMenuItemIdentifierDownloadLinkedFile"),
            None,
            Some("WKMenuItemIdentifierCopyLink"),
            None,
            None,
            Some("WKMenuItemIdentifierInspectElement"),
            None,
            Some("WKMenuItemIdentifierReload"),
            None,
            Some(""),
        ]);
        assert_eq!(menu_items_kept(&menu), vec![3, 7, 8]);
        // Nothing allowed: nothing stays, not even a separator.
        assert!(menu_items_kept(&ids(&[Some("WKMenuItemIdentifierShareMenu"), None])).is_empty());
    }

    #[test]
    fn save_print_new_window_and_inspect_are_never_allowed() {
        for id in [
            "WKMenuItemIdentifierDownloadImage",
            "WKMenuItemIdentifierDownloadLinkedFile",
            "WKMenuItemIdentifierDownloadMedia",
            "WKMenuItemIdentifierOpenLinkInNewWindow",
            "WKMenuItemIdentifierOpenImageInNewWindow",
            "WKMenuItemIdentifierOpenFrameInNewWindow",
            "WKMenuItemIdentifierInspectElement",
            "WKMenuItemIdentifierShareMenu",
            "WKMenuItemIdentifierOpenLink",
            "WKMenuItemIdentifierCopyLinkWithHighlight",
            "WKMenuItemIdentifierCopySubject",
            "WKMenuItemIdentifierLookUp",
            "WKMenuItemIdentifierSearchWeb",
            "WKMenuItemIdentifierWritingTools",
            // The generic identifier of an item WebKit did not name (Cut).
            "forwardContextMenuAction:",
            "",
        ] {
            assert!(!mac_menu_item_allowed(id), "{id}");
        }
        for id in MAC_ALLOWED_MENU_TAGS {
            assert!(mac_menu_item_allowed(id), "{id}");
        }
    }
}
