//! #169: the browser's `Window` API on macOS. The WKWebViews come later;
//! until then the window records the declaration and the queued commands
//! (the same record the headless test windows keep), so the App side is
//! testable on its own. The record is `Window::browser` (`window.rs`).

use super::window::Window;
use crate::browser::event::BrowserCommand;
use crate::browser::surface::BrowserSurfaceSpec;
use crate::state::ids::TerminalId;

impl Window {
    /// Declare the browser page for this frame (`None`: no page in front).
    pub fn set_browser_surface(&self, spec: Option<BrowserSurfaceSpec>) {
        self.browser.set(spec);
    }

    /// Queue a command for `tid`'s web view, applied outside any `App` borrow.
    pub fn browser_command(&self, tid: TerminalId, cmd: BrowserCommand) {
        self.browser.push_command(tid, cmd);
    }

    /// "Clear browser data" was confirmed: the host deletes the shared
    /// profile folder (no terminal or page needed).
    pub fn request_clear_browser_data(&self) {
        self.browser.request_clear_data();
    }

    /// The reason a confirmed clear could not be done, once (the App tells
    /// the user).
    pub fn take_browser_clear_failure(&self) -> Option<String> {
        self.browser.take_clear_failure()
    }

    /// Test-only: the host reports that clearing failed.
    #[doc(hidden)]
    pub fn test_browser_report_clear_failure(&self, reason: &str) {
        self.browser.fail_clear(reason.to_owned());
    }

    /// Test-only: the clear-data requests not yet taken by the host.
    #[doc(hidden)]
    pub fn test_browser_clear_data_requests(&self) -> u32 {
        self.browser.clear_data_requests()
    }

    /// Test-only: the last declared browser surface.
    #[doc(hidden)]
    pub fn test_browser_surface(&self) -> Option<BrowserSurfaceSpec> {
        self.browser.last()
    }

    /// Test-only: every command queued so far.
    #[doc(hidden)]
    pub fn test_browser_commands(&self) -> Vec<(TerminalId, BrowserCommand)> {
        self.browser.commands()
    }
}
