//! #169: the App side of the in-app browser. The web view itself lives in
//! `platform::{windows,macos}`; this module owns what the UI thread decides:
//! which page shows, what the header does, the notices and the focus.
//!
//! Logging: only `WebUrl::redacted()` (scheme and host) is ever written, and
//! a `BrowserEvent` is never logged with `?ev` (it carries URLs and titles).

mod ipc;
mod links;
mod modals;

#[cfg(test)]
pub(in crate::app) use ipc::NO_PAGE;

use std::time::Instant;

use noriba_viewer::link::ExternalKind;
use noriba_viewer::protocol::Slot;
use noriba_viewer::web::WebUrl;

use super::{App, DeadlineKind};
use crate::browser::event::{BrowserCommand, BrowserEvent};
use crate::browser::pane::PaneFront;
use crate::browser::state::NoticeAction;
use crate::browser::surface::BrowserSurfaceSpec;
use crate::state::ids::TerminalId;
use crate::state::modal::DialogRequest;
use crate::widget_tree::build::browser::PAGE_CRASHED;

/// The title of the OS notification for a clear that did not happen.
pub const CLEAR_FAILED_TITLE: &str = "Couldn't clear browser data";

/// The reply of `view goto` / `find` / `outline` while a page is in front.
pub const WEB_NO_PLACE: &str = "not available for a web page (the web pane is in front)";

/// What the tests read of a page (`App::test_browser_page`).
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq)]
pub struct BrowserPageView {
    pub url: String,
    pub title: String,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub loading: bool,
    pub document_seq: u64,
    pub notice: Option<String>,
}

impl App {
    /// Shows `url` in `tid`'s web slot (a new page replaces the old one) and
    /// brings the web pane forward. Never moves the keyboard focus, the
    /// active terminal or the window (`invariants.md` §7 Focus Policy).
    pub fn open_url_in_browser(&mut self, tid: TerminalId, url: WebUrl) {
        tracing::debug!(url = %url.redacted(), "browser: open");
        // A page that is replaced answers (and so unblocks) its dialogs.
        self.drop_browser_modals(tid);
        // Text typed for the page that held the keyboard must not land in the
        // page that replaces it: the keyboard goes back to the terminal.
        if self.state.active_terminal == Some(tid) && self.state.browser.get(tid).is_some() {
            self.set_browser_focused(false);
        }
        self.state.open_web(tid, url);
        self.mark_dirty();
        self.invalidate();
    }

    /// Test-only: where a clicked link goes (the setting `link_route` reads).
    #[doc(hidden)]
    pub fn test_set_open_links_in(&mut self, to: noriba_config::browser::OpenLinksIn) {
        self.settings.browser.open_links_in = to;
    }

    /// Closes one pane of `tid`: the named slot, or (`None`) the front pane.
    /// `true` when there was something to close. A slot never touches the
    /// other one.
    pub fn close_pane(&mut self, tid: TerminalId, slot: Option<Slot>) -> bool {
        let which = match slot {
            Some(Slot::File) => PaneFront::File,
            Some(Slot::Web) => PaneFront::Web,
            None => match self.state.effective_front(tid) {
                Some(front) => front,
                None => return false,
            },
        };
        match which {
            PaneFront::File => self.close_viewer(tid),
            PaneFront::Web => self.close_browser(tid),
        }
    }

    /// Closes `tid`'s web slot: the page is torn down (its history goes with
    /// it) and a file still open comes forward.
    pub(crate) fn close_browser(&mut self, tid: TerminalId) -> bool {
        if self.state.browser.get(tid).is_none() {
            return false;
        }
        // Its modals are answered, then the view is closed.
        self.release_browser(tid);
        self.state.close_web(tid);
        if self.state.active_terminal == Some(tid) {
            self.set_browser_focused(false);
        }
        self.mark_dirty();
        self.invalidate();
        true
    }

    /// An event from `tid`'s web view of `generation`. Events of a page that
    /// is gone or replaced are dropped by the hub.
    pub fn on_browser_event(&mut self, tid: TerminalId, generation: u64, ev: BrowserEvent) {
        self.on_browser_event_at(tid, generation, ev, Instant::now());
    }

    pub(crate) fn on_browser_event_at(
        &mut self,
        tid: TerminalId,
        generation: u64,
        ev: BrowserEvent,
        now: Instant,
    ) {
        if !self.state.browser.apply(tid, generation, &ev, now) {
            return;
        }
        match ev {
            BrowserEvent::Created => self.state.browser.platform_error = None,
            BrowserEvent::Unavailable(msg) => {
                self.state.browser.platform_error = Some(msg);
                self.set_browser_focused(false);
            }
            BrowserEvent::Focus(focused) => self.on_browser_platform_focus(tid, focused),
            // A new document committed: a dialog of the old one is stale.
            BrowserEvent::NavigationStarting => self.answer_stale_dialogs(tid),
            BrowserEvent::BrowserProcessExited => {
                if self.state.active_terminal == Some(tid) {
                    self.set_browser_focused(false);
                }
            }
            // The first crash reloads once; a second one soon after gave up
            // in the hub (the body shows `Page crashed` and a Reload button).
            BrowserEvent::Crashed => {
                if self.state.browser.get(tid).is_some_and(|s| s.crashed) {
                    // Gave up: a crashed body has no page to type into. The
                    // keyboard belongs to the active terminal's page only.
                    if self.state.active_terminal == Some(tid) {
                        self.set_browser_focused(false);
                    }
                } else {
                    self.window()
                        .browser_command(tid, BrowserCommand::ReloadAfterCrash);
                }
            }
            BrowserEvent::Dialog {
                request,
                kind,
                domain,
                message,
                default_text,
            } => self.on_browser_dialog(
                tid,
                &DialogRequest {
                    generation,
                    request,
                    kind,
                    domain: &domain,
                    message: &message,
                    default_text: &default_text,
                },
                now,
            ),
            BrowserEvent::DownloadConfirm { request, file_name } => {
                self.on_browser_download_confirm(tid, generation, request, &file_name);
            }
            // The notice or highlight the hub made, a navigation: header only.
            _ => {}
        }
        self.arm_browser_expiry();
        self.invalidate();
    }

    /// Phase A: tell the user about a clear that failed, drop the notices and
    /// highlights that ended.
    pub(crate) fn sync_browser_events(&mut self) {
        self.sync_browser_events_at(Instant::now());
    }

    pub(crate) fn sync_browser_events_at(&mut self, now: Instant) {
        if let Some(reason) = self.window().take_browser_clear_failure() {
            self.notify_clear_failed(&reason);
        }
        if self.state.browser.expire(now) {
            self.invalidate();
        }
        self.arm_browser_expiry();
    }

    /// "Clear browser data" could not be done: say so through the OS
    /// notification (the user just confirmed being signed out of every site,
    /// so a silent failure would be a false assurance). Shown whether or not
    /// the window is active; only the OS refusing notifications (or the user
    /// switching them off for noriba there) leaves the log alone.
    fn notify_clear_failed(&mut self, reason: &str) {
        tracing::warn!(reason, "browser data could not be cleared");
        if self.window().os_notify_availability()
            != crate::os_notify::OsNotifyAvailability::Available
        {
            return;
        }
        self.window()
            .apply_os_notifications(vec![crate::os_notify::OsNotifyCommand::Post {
                key: crate::os_notify::NotifyKey::Terminal(crate::os_notify::BROWSER_DATA_TID),
                title: CLEAR_FAILED_TITLE.to_owned(),
                body: reason.to_owned(),
                group: "browser_data".to_owned(),
            }]);
    }

    /// Ask for a frame when the next notice or highlight ends.
    fn arm_browser_expiry(&mut self) {
        if let Some(at) = self.state.browser.next_expiry() {
            self.arm_frame_deadline(DeadlineKind::BrowserNotice, at);
        }
    }

    /// The body of the browser card as the last frame laid it out (below the
    /// notice strip, if one shows): where the web view goes. Read from the
    /// widget tree, so an inline modal that sends the card's hit targets
    /// elsewhere changes nothing.
    fn browser_body_rect(&self, tid: TerminalId) -> Option<noriba_render::Rect> {
        self.last_tree.as_ref()?.nodes.iter().find_map(|n| match n {
            crate::widget_tree::WidgetNode::BrowserContainer {
                rect, tid: t, view, ..
            } if *t == tid => Some(crate::widget_tree::draw::browser_body_rect(*rect, view)),
            _ => None,
        })
    }

    /// What the platform web view should show for the active terminal this
    /// frame: `None` unless its web pane is in front and the last frame drew
    /// the card.
    pub fn browser_surface(&self) -> Option<BrowserSurfaceSpec> {
        let tid = self.state.active_terminal?;
        if self.state.effective_front(tid) != Some(PaneFront::Web) {
            return None;
        }
        let s = self.state.browser.get(tid)?;
        let body = self.browser_body_rect(tid)?;
        let bg = self.palette.terminal_bg;
        Some(BrowserSurfaceSpec {
            terminal: tid,
            generation: s.generation,
            url: s.navigation_url().clone(),
            body_rect_dip: body,
            scale: self.present_scale(),
            visible: !self.inline_modal_shown(),
            focus: self.state.browser.focused && self.browser_focusable(),
            background: (bg.r, bg.g, bg.b),
            status_text: self
                .state
                .browser
                .platform_error
                .clone()
                .or_else(|| s.crashed.then(|| PAGE_CRASHED.to_owned())),
        })
    }

    /// Whether the browser may take keyboard focus: the active terminal's
    /// web pane is in front, the platform can show it and the last frame
    /// declared it visible. A page that is not on screen never holds keys.
    pub(crate) fn browser_focusable(&self) -> bool {
        self.state.browser.platform_error.is_none()
            && self.state.active_terminal.is_some_and(|t| {
                self.browser_declared == Some(t)
                    && self.state.browser.get(t).is_some_and(|s| !s.crashed)
                    && self.state.effective_front(t) == Some(PaneFront::Web)
            })
    }

    /// Whether the active terminal's page currently has the keyboard.
    pub(in crate::app) fn browser_has_focus(&self) -> bool {
        self.state.browser.focused
            && self.state.active_terminal.is_some_and(|t| {
                self.state.browser.get(t).is_some()
                    && self.state.effective_front(t) == Some(PaneFront::Web)
            })
    }

    #[doc(hidden)]
    pub fn test_browser_focused(&self) -> bool {
        self.state.browser.focused
    }

    pub fn set_browser_focused(&mut self, focused: bool) {
        if self.state.browser.focused != focused {
            self.state.browser.focused = focused;
            self.invalidate();
        }
    }

    /// The page gained or lost real focus. Gaining it counts only for the
    /// active terminal's page while it is shown (a late `GotFocus` must not
    /// focus a page that is no longer on screen).
    fn on_browser_platform_focus(&mut self, tid: TerminalId, focused: bool) {
        if focused && !(self.state.active_terminal == Some(tid) && self.browser_focusable()) {
            // Render once more: the next declaration (focus: false) is what
            // lets the platform take real focus back from the page.
            self.invalidate();
            return;
        }
        self.set_browser_focused(focused);
    }

    /// Phase B, before drawing: drop the page's focus when the frame about
    /// to be drawn cannot show it (no card in `tree`, an inline modal over
    /// it, or a platform error), so the declaration that follows carries
    /// `focus: false` and the cursor is drawn solid at once.
    pub(super) fn drop_browser_focus_if_hidden(&mut self, tree_shows_browser: bool) {
        let shown = tree_shows_browser
            && !self.inline_modal_shown()
            && self.state.browser.platform_error.is_none()
            && self.browser_has_focus();
        if !shown {
            self.set_browser_focused(false);
        }
    }

    /// Record what the frame just presented declared (see `browser_focusable`).
    pub(super) fn note_browser_declared(&mut self, surface: Option<&BrowserSurfaceSpec>) {
        self.browser_declared = surface.filter(|s| s.visible).map(|s| s.terminal);
    }

    pub(super) fn browser_back(&mut self, tid: TerminalId) {
        if self.state.browser.get(tid).is_some_and(|s| s.can_go_back) {
            self.window().browser_command(tid, BrowserCommand::Back);
        }
    }

    pub(super) fn browser_forward(&mut self, tid: TerminalId) {
        if self
            .state
            .browser
            .get(tid)
            .is_some_and(|s| s.can_go_forward)
        {
            self.window().browser_command(tid, BrowserCommand::Forward);
        }
    }

    pub(super) fn browser_reload_or_stop(&mut self, tid: TerminalId) {
        if let Some(s) = self.state.browser.get(tid) {
            let cmd = if s.loading {
                BrowserCommand::Stop
            } else {
                BrowserCommand::Reload
            };
            self.window().browser_command(tid, cmd);
        }
    }

    /// The `Reload` button of a crashed page: try the page again.
    pub(super) fn browser_reload_crashed(&mut self, tid: TerminalId) {
        if let Some(s) = self.state.browser.get_mut(tid) {
            s.crashed = false;
            s.reloaded_after_crash_at = None;
            self.window().browser_command(tid, BrowserCommand::Reload);
            self.invalidate();
        }
    }

    pub(super) fn browser_open_external(&mut self, tid: TerminalId) {
        if let Some(s) = self.state.browser.get(tid) {
            // Percent-encoded where the launcher gate would refuse it, so the
            // confirmed open never silently fails.
            let target = crate::viewer::url::encode_for_launcher(s.url.as_str());
            self.push_open_external(ExternalKind::Url, target);
        }
    }

    /// The header's close button: only the web slot closes.
    pub(super) fn browser_close_button(&mut self, tid: TerminalId) {
        self.close_pane(tid, Some(Slot::Web));
    }

    /// A click on the page area takes the keyboard, while the page is shown.
    pub(super) fn browser_focus_body(&mut self) {
        if self.browser_focusable() {
            self.set_browser_focused(true);
        }
    }

    pub(super) fn browser_dismiss_notice(&mut self, tid: TerminalId) {
        if self.state.browser.dismiss_notice(tid) {
            self.invalidate();
        }
    }

    /// Only a terminal holding both panes has the pane switch.
    pub(super) fn browser_switch_pane(&mut self, tid: TerminalId, front: PaneFront) {
        if self.state.viewer.get(tid).is_some() && self.state.browser.get(tid).is_some() {
            self.state.set_front(tid, front);
            self.mark_dirty();
            self.invalidate();
        }
    }

    /// The URL field was clicked: copy the whole URL and flash the field.
    pub(super) fn browser_copy_url(&mut self, tid: TerminalId) {
        let Some(url) = self
            .state
            .browser
            .get(tid)
            .map(|s| s.url.as_str().to_owned())
        else {
            return;
        };
        if self.window().write_clipboard_text(&url) {
            self.state.browser.highlight_url(tid, Instant::now());
            self.arm_browser_expiry();
            self.invalidate();
        }
    }

    /// The notice strip's action: `Show in folder` reveals the saved file in
    /// its folder (the file is never opened).
    pub(super) fn browser_notice_action(&mut self, tid: TerminalId) {
        let action = self
            .state
            .browser
            .get(tid)
            .and_then(|s| s.notice.as_ref())
            .and_then(|n| n.action.clone());
        match action {
            // The platform reveals (selects) the file; it never opens it.
            Some(NoticeAction::ShowInFolder(path)) => self.window().show_in_folder(&path),
            None => {}
        }
    }

    /// Give the platform browser its profile folder and the window's
    /// composition tree (Windows; WebViews are created lazily on the first
    /// visible declaration). Real app only: tests pass their own temp folder
    /// through `test_enable_browser_webview`.
    #[cfg(target_os = "windows")]
    pub(crate) fn enable_browser_webview(&mut self, data_dir: std::path::PathBuf) {
        let Some(composition) = self.backend.composition() else {
            tracing::warn!("browser: no composition tree, WebView disabled");
            return;
        };
        self.window()
            .configure_browser(crate::window::BrowserHostConfig {
                data_dir,
                composition,
            });
    }

    /// Test-only: enable the browser WebViews with their profile in
    /// `data_dir` (a temp folder; tests never use the real profile).
    #[cfg(target_os = "windows")]
    #[doc(hidden)]
    pub fn test_enable_browser_webview(&mut self, data_dir: &std::path::Path) {
        self.enable_browser_webview(data_dir.to_path_buf());
    }

    /// Test-only: what the hub knows about `tid`'s page.
    #[doc(hidden)]
    pub fn test_browser_page(&self, tid: TerminalId) -> Option<BrowserPageView> {
        let s = self.state.browser.get(tid)?;
        Some(BrowserPageView {
            url: s.url.as_str().to_owned(),
            title: s.title.clone(),
            can_go_back: s.can_go_back,
            can_go_forward: s.can_go_forward,
            loading: s.loading,
            document_seq: s.document_seq,
            notice: s.notice.as_ref().map(|n| n.text.clone()),
        })
    }

    /// Test-only: record a frame's declaration as the platform presenting it
    /// would (`browser_focusable` reads it).
    #[doc(hidden)]
    pub fn note_browser_declared_for_test(&mut self, surface: Option<&BrowserSurfaceSpec>) {
        self.note_browser_declared(surface);
    }

    /// Test-only: drop the notice of `tid`'s page (to see the next one).
    #[doc(hidden)]
    pub fn test_clear_browser_notice(&mut self, tid: TerminalId) {
        if let Some(s) = self.state.browser.get_mut(tid) {
            s.notice = None;
        }
    }

    /// Test-only: the platform error the body shows, if any.
    #[doc(hidden)]
    pub fn test_browser_platform_error(&self) -> Option<String> {
        self.state.browser.platform_error.clone()
    }

    /// Test-only: the header view of the last built widget tree.
    #[doc(hidden)]
    pub fn test_browser_header_view(
        &self,
        tid: TerminalId,
    ) -> Option<crate::widget_tree::node::BrowserHeaderView> {
        self.last_tree.as_ref()?.nodes.iter().find_map(|n| match n {
            crate::widget_tree::WidgetNode::BrowserContainer { tid: t, view, .. } if *t == tid => {
                Some(view.clone())
            }
            _ => None,
        })
    }

    /// Test-only: run Phase A's expiry as of `now`.
    #[doc(hidden)]
    pub fn test_sync_browser_events_at(&mut self, now: Instant) {
        self.sync_browser_events_at(now);
    }

    /// Test-only: `on_browser_event` as of `now`.
    #[doc(hidden)]
    pub fn test_on_browser_event_at(
        &mut self,
        tid: TerminalId,
        generation: u64,
        ev: BrowserEvent,
        now: Instant,
    ) {
        self.on_browser_event_at(tid, generation, ev, now);
    }
}
