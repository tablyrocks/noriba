//! The browser's `Window` API on macOS (#169): what the App declares and
//! queues, applied by `browser::apply` on its own main-queue turn. A
//! headless window (tests off the main thread) has no host: it only keeps
//! the record (`BrowserSlot`), so the App side is testable on its own.

use dispatch2::DispatchQueue;
use objc2_foundation::MainThreadMarker;

use super::{BrowserHost, apply};
use crate::browser::event::BrowserCommand;
use crate::browser::surface::BrowserSurfaceSpec;
use crate::platform::macos::event_loop::ContainerView;
use crate::platform::macos::window::{Inner, Window};
use crate::state::ids::TerminalId;

impl Window {
    /// Run `f` on the browser host (`None` headless or off the main
    /// thread). The borrow ends when `f` returns: never call AppKit in it.
    pub(super) fn with_browser_host<R>(&self, f: impl FnOnce(&mut BrowserHost) -> R) -> Option<R> {
        let Inner::AppKit { browser_host, .. } = self.inner() else {
            return None;
        };
        let mtm = MainThreadMarker::new()?;
        Some(f(&mut browser_host.get(mtm).borrow_mut()))
    }

    /// Queue one `apply` turn on the main queue, unless one is queued.
    fn request_browser_turn(&self) {
        let queue = self
            .with_browser_host(|h| !std::mem::replace(&mut h.queued, true))
            .unwrap_or(false);
        if queue {
            let window = self.clone();
            DispatchQueue::main().exec_async(move || window.apply_browser());
        }
    }

    /// The queued turn: the terminal view's superview is the
    /// `ContainerView` the pages live in.
    fn apply_browser(&self) {
        let terminal = self.terminal_view();
        let container = terminal
            .as_ref()
            // SAFETY: AppKit does not retain a superview for its subview;
            // the terminal's superview is the window's content view, which
            // the window keeps alive, and it is retained here before any
            // other call.
            .and_then(|t| unsafe { t.superview() })
            .and_then(|v| v.downcast::<ContainerView>().ok());
        match (terminal, container) {
            (Some(terminal), Some(container)) => apply(self, &container, &terminal),
            _ => {
                self.with_browser_host(|h| h.queued = false);
            }
        }
    }

    /// Declare the browser page for this frame (`None`: no page in front).
    /// The declaration is remembered; when it changed, one `apply` turn is
    /// queued, so no WKWebView is created or moved while `App` is borrowed.
    pub fn set_browser_surface(&self, spec: Option<BrowserSurfaceSpec>) {
        let changed = self
            .with_browser_host(|h| {
                // This declaration was made after the App saw any focus a
                // page reported: a turn may now act on `focus: false`.
                let settled = h.settle_focus();
                h.declared != spec || settled
            })
            .unwrap_or(false);
        self.browser.set(spec);
        if changed {
            self.request_browser_turn();
        }
    }

    /// Queue a command for `tid`'s web view, applied outside any `App` borrow.
    pub fn browser_command(&self, tid: TerminalId, cmd: BrowserCommand) {
        self.browser.push_command(tid, cmd);
        self.request_browser_turn();
    }

    /// "Clear browser data" was confirmed: the host removes everything in
    /// the browser's data store (no terminal or page needed).
    pub fn request_clear_browser_data(&self) {
        self.browser.request_clear_data();
        self.request_browser_turn();
    }

    /// The reason a confirmed clear could not be done, once (the App tells
    /// the user).
    pub fn take_browser_clear_failure(&self) -> Option<String> {
        self.browser.take_clear_failure()
    }

    /// `windowDidMiniaturize:` (`true`) / `windowDidDeminiaturize:`: the
    /// pages are hidden while minimized (the App renders nothing then, so
    /// no declaration would hide them).
    pub(crate) fn set_browser_minimized(&self, minimized: bool) {
        let changed = self
            .with_browser_host(|h| std::mem::replace(&mut h.minimized, minimized) != minimized)
            .unwrap_or(false);
        if changed {
            self.request_browser_turn();
        }
    }

    /// The user pressed a mouse button or a key in `tid`'s page (its view
    /// says so): one later download of the page may run for it, or the
    /// document it brings lets the page start over.
    pub(crate) fn browser_user_pressed(&self, tid: TerminalId) {
        let now = std::time::Instant::now();
        self.with_browser_host(|h| {
            if let Some(p) = h.pages.get_mut(&tid) {
                p.flood.user_pressed(now);
            }
        });
    }

    /// Whether `point` (the container's flipped points) is over the shown
    /// browser page. Reads only what was last applied.
    pub(crate) fn browser_body_contains(&self, (x, y): (f64, f64)) -> bool {
        self.with_browser_host(|h| {
            h.pages.values().any(|p| {
                p.hidden == Some(false)
                    && p.frame.is_some_and(|f| {
                        x >= f.origin.x
                            && x < f.origin.x + f.size.width
                            && y >= f.origin.y
                            && y < f.origin.y + f.size.height
                    })
            })
        })
        .unwrap_or(false)
    }

    /// A page gained or lost real focus by itself (its view's responder
    /// overrides), recorded so the next `apply` turn knows the real focus.
    /// `false` (with a debug line) when it could not be recorded because
    /// the host is somehow borrowed: AppKit can call the responder methods
    /// from inside other AppKit calls. The caller then reports nothing to
    /// the App either (`send_event` borrows the host too).
    pub(super) fn browser_focus_reported(&self, tid: TerminalId, focused: bool) -> bool {
        let Inner::AppKit { browser_host, .. } = self.inner() else {
            return false;
        };
        let Some(mtm) = MainThreadMarker::new() else {
            return false;
        };
        match browser_host.get(mtm).try_borrow_mut() {
            Ok(mut h) => {
                if let Some(p) = h.pages.get_mut(&tid) {
                    p.focus_applied = Some(focused);
                    if focused {
                        p.focus_settled = false;
                    }
                }
                true
            }
            Err(_) => {
                tracing::debug!(focused, "browser host busy; page focus not recorded");
                false
            }
        }
    }
}
