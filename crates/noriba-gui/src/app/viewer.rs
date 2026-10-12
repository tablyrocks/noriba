//! Viewer header operations on `App` (v0.5.0).

use noriba_config::settings::PersistedCopyFormat;
use noriba_viewer::quote::CopyFormat;

use noriba_viewer::protocol::{IpcRequest, IpcResponse, PageMessage};

use super::App;
use crate::messaging::{IncomingMessage, MessagingHost, NetJob};
use crate::state::ids::{ProjectId, TerminalId};
use crate::viewer::state::{DocStatus, ViewMode};
use crate::viewer::surface::{ViewerSurfaceSpec, page_theme_with_font, status_text};
use crate::viewer::watch::{LoadEvent, WatchKey};
use crate::widget_id::WidgetId;

/// The Enter a delivered message ends with when the receiver auto-enters.
#[cfg(windows)]
const MESSAGE_ENTER: &[u8] = b"\r";
#[cfg(not(windows))]
const MESSAGE_ENTER: &[u8] = b"\n";

/// What `App::dispatch_ipc_request` makes of one `noriba-cli` request.
pub(crate) enum IpcStep {
    /// Answered on the UI thread.
    Reply(IpcResponse),
    /// Discovery or delivery for the terminal's project: that project's
    /// messaging worker answers from its thread.
    Network(ProjectId, NetJob),
}

/// The terminal a `noriba-cli` request names, if it still exists.
fn tid_of(s: &str, state: &crate::state::app_state::AppState) -> Option<TerminalId> {
    uuid::Uuid::parse_str(s)
        .ok()
        .map(TerminalId::from_uuid)
        .filter(|t| state.find_terminal(*t).is_some())
}

/// The terminal a `noriba-cli msg` request names and the project it belongs
/// to: messaging is always the terminal's own project, never the active one.
fn tid_and_project_of(
    s: &str,
    state: &crate::state::app_state::AppState,
) -> Option<(TerminalId, ProjectId)> {
    let tid = tid_of(s, state)?;
    Some((tid, state.find_project_of(tid)?))
}

/// A copy / paste chord noriba owns (see `shortcut::is_copy_chord`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardChord {
    Copy,
    Paste,
}

impl App {
    /// Give the platform WebView its data folder and the window's
    /// composition tree (Windows; created lazily on the first viewer).
    #[cfg(target_os = "windows")]
    pub(crate) fn enable_viewer_webview(&mut self, data_dir: std::path::PathBuf) {
        let Some(composition) = self.backend.composition() else {
            tracing::warn!("viewer: no composition tree, WebView disabled");
            return;
        };
        self.window()
            .configure_viewer(crate::window::ViewerHostConfig {
                data_dir,
                composition,
            });
    }

    /// Test-only: enable the WebView with its user data in `data_dir` (a
    /// temp folder; tests never use the real profile).
    #[cfg(target_os = "windows")]
    #[doc(hidden)]
    pub fn test_enable_viewer_webview(&mut self, data_dir: &std::path::Path) {
        self.enable_viewer_webview(data_dir.to_path_buf());
    }

    /// The platform created the WebView: the toast overlay goes above it
    /// (spec §4.7).
    pub fn on_viewer_webview_created(&mut self) {
        self.state.viewer.platform_error = None;
        if self.overlay.is_none() {
            let overlay = self.create_overlay();
            self.set_overlay(overlay);
        }
        self.invalidate();
    }

    /// Test-only: the header status text of the last built widget tree.
    #[doc(hidden)]
    pub fn test_viewer_header_status(&self) -> Option<String> {
        self.last_tree
            .as_ref()?
            .nodes
            .iter()
            .find_map(|n| match n {
                crate::widget_tree::node::WidgetNode::ViewerContainer { view, .. } => {
                    Some(view.status_text.clone())
                }
                _ => None,
            })?
    }

    /// Test-only: the platform's "cannot show" text.
    #[doc(hidden)]
    pub fn test_viewer_platform_error(&self) -> Option<String> {
        self.state.viewer.platform_error.clone()
    }

    /// The platform cannot show the page; the text is drawn in the body.
    /// A page that cannot be shown cannot hold focus either: keys go back
    /// to the terminal (the platform hands real focus back to the window).
    pub fn set_viewer_platform_error(&mut self, msg: Option<String>) {
        if msg.is_some() {
            self.set_viewer_focused(false);
        }
        if self.state.viewer.platform_error != msg {
            self.state.viewer.platform_error = msg;
            self.invalidate();
        }
    }

    pub fn viewer_set_mode(&mut self, tid: TerminalId, mode: ViewMode) {
        if let Some(s) = self.state.viewer.get_mut(tid)
            && s.mode != mode
        {
            s.mode = mode;
            self.mark_dirty();
            self.invalidate();
        }
    }

    pub fn viewer_set_copy_format(&mut self, format: CopyFormat) {
        self.state.viewer.copy_format = format;
        self.settings.viewer.copy_format = match format {
            CopyFormat::Quote => PersistedCopyFormat::Quote,
            CopyFormat::Plain => PersistedCopyFormat::Plain,
        };
        self.mark_settings_dirty();
        self.invalidate();
    }

    /// Phase A: answer every `noriba-cli` request queued since the last frame.
    pub(crate) fn sync_viewer_requests(&mut self) {
        let mut pending = Vec::new();
        if let Some(server) = &self.viewer_ipc {
            while let Some(p) = server.try_recv() {
                pending.push(p);
            }
        }
        for p in pending {
            match self.dispatch_ipc_request(p.request.clone()) {
                IpcStep::Reply(resp) => p.reply(resp),
                IpcStep::Network(pid, job) => match self.messaging.get(&pid) {
                    // The worker answers the CLI from its own thread; the UI
                    // thread never waits on discovery or a TCP connect.
                    Some(host) => host.submit(job, Box::new(move |resp| p.reply(resp))),
                    None => p.reply(IpcResponse::err("no passcode configured for this project")),
                },
            }
        }
    }

    /// Execute one request from `noriba-cli` and wait for its answer. The
    /// Phase A pump uses `dispatch_ipc_request` instead so a network job never
    /// blocks the UI thread; this blocking form serves tests and other
    /// synchronous callers. Never switches the active terminal; a document
    /// opened in the background is marked unseen by `ViewerState::open`.
    pub fn handle_ipc_request(&mut self, req: IpcRequest) -> IpcResponse {
        match self.dispatch_ipc_request(req) {
            IpcStep::Reply(resp) => resp,
            IpcStep::Network(pid, job) => {
                let Some(host) = self.messaging.get(&pid) else {
                    return IpcResponse::err("no passcode configured for this project");
                };
                let (tx, rx) = std::sync::mpsc::channel();
                host.submit(
                    job,
                    Box::new(move |resp| {
                        let _ = tx.send(resp);
                    }),
                );
                rx.recv_timeout(crate::viewer::ipc::REPLY_TIMEOUT)
                    .unwrap_or_else(|_| IpcResponse::err("noriba is not responding"))
            }
        }
    }

    /// Classify one request: answered now, or handed to the messaging worker.
    pub(crate) fn dispatch_ipc_request(&mut self, req: IpcRequest) -> IpcStep {
        match req {
            IpcRequest::MsgList {
                terminal,
                role_filter,
            } => {
                let Some((_, pid)) = tid_and_project_of(&terminal, &self.state) else {
                    return IpcStep::Reply(IpcResponse::err("unknown terminal"));
                };
                if !self.ensure_messaging_host(pid) {
                    return IpcStep::Reply(IpcResponse::err(
                        "no passcode configured for this project",
                    ));
                }
                IpcStep::Network(pid, NetJob::List { role_filter })
            }
            IpcRequest::MsgSend {
                terminal,
                target_id,
                target_role,
                message,
                no_enter,
                all,
                wait_secs,
            } => {
                let Some((_, pid)) = tid_and_project_of(&terminal, &self.state) else {
                    return IpcStep::Reply(IpcResponse::err("unknown terminal"));
                };
                if !self.ensure_messaging_host(pid) {
                    return IpcStep::Reply(IpcResponse::err(
                        "no passcode configured for this project",
                    ));
                }
                IpcStep::Network(
                    pid,
                    NetJob::Send {
                        sender_term: Some(terminal),
                        target_id,
                        target_role,
                        message,
                        no_enter,
                        all,
                        wait_secs,
                    },
                )
            }
            other => IpcStep::Reply(self.answer_ipc_request(other)),
        }
    }

    /// The requests that are answered on the UI thread.
    fn answer_ipc_request(&mut self, req: IpcRequest) -> IpcResponse {
        match req {
            IpcRequest::Open { terminal, path } => {
                let Some(tid) = tid_of(&terminal, &self.state) else {
                    return IpcResponse::err("unknown terminal");
                };
                if !path.is_file() {
                    return IpcResponse::err(format!("no such file: {}", path.display()));
                }
                if !noriba_viewer::resolve::is_markdown(&path) {
                    return IpcResponse::err(format!("not a Markdown file: {}", path.display()));
                }
                self.open_viewer(tid, path);
                IpcResponse::ok()
            }
            IpcRequest::Close { terminal } => {
                let Some(tid) = tid_of(&terminal, &self.state) else {
                    return IpcResponse::err("unknown terminal");
                };
                self.close_viewer(tid);
                IpcResponse::ok()
            }
            IpcRequest::MsgJoin {
                terminal,
                role,
                desc,
                auto_enter,
            } => {
                let Some((tid, pid)) = tid_and_project_of(&terminal, &self.state) else {
                    return IpcResponse::err("unknown terminal");
                };
                if !self.ensure_messaging_host(pid) {
                    return IpcResponse::err("no passcode configured for this project");
                }
                let Some(messaging) = self.messaging.get_mut(&pid) else {
                    return IpcResponse::err("no passcode configured for this project");
                };
                match messaging.join(tid, &role, desc.as_deref(), auto_enter) {
                    Ok(()) => {
                        self.mark_dirty();
                        self.invalidate();
                        IpcResponse::ok()
                    }
                    Err(e) => IpcResponse::err(format!("failed to join messaging: {e}")),
                }
            }
            IpcRequest::MsgLeave { terminal } => {
                let Some((tid, pid)) = tid_and_project_of(&terminal, &self.state) else {
                    return IpcResponse::err("unknown terminal");
                };
                if let Some(messaging) = self.messaging.get_mut(&pid) {
                    let _ = messaging.leave(tid);
                    self.mark_dirty();
                    self.invalidate();
                }
                IpcResponse::ok()
            }
            IpcRequest::MsgStatus { terminal } => {
                let Some((tid, pid)) = tid_and_project_of(&terminal, &self.state) else {
                    return IpcResponse::err("unknown terminal");
                };
                if !self.ensure_messaging_host(pid) {
                    return IpcResponse::err("no passcode configured for this project");
                }
                let Some(messaging) = self.messaging.get(&pid) else {
                    return IpcResponse::err("no passcode configured for this project");
                };
                if let Some(info) = messaging.get_info(tid) {
                    let mut data = format!(
                        "Joined: true\nRole: {}\nAuto-Enter: {}",
                        info.role,
                        if info.auto_enter { "ON" } else { "OFF" }
                    );
                    if let Some(d) = &info.desc {
                        data.push_str(&format!("\nDescription: {}", d));
                    }
                    IpcResponse::ok_with_data(data)
                } else {
                    IpcResponse::ok_with_data("Joined: false\nRole: none")
                }
            }
            IpcRequest::MsgList { .. } | IpcRequest::MsgSend { .. } => {
                unreachable!("network requests are classified by dispatch_ipc_request")
            }
        }
    }

    pub fn close_viewer(&mut self, tid: TerminalId) {
        let generation = self.state.viewer.get(tid).map(|s| s.generation);
        let active = self.state.active_terminal == Some(tid);
        if self.state.viewer.close(tid, active) {
            if let Some(generation) = generation {
                self.viewer_unwatch(tid, generation);
            }
            self.mark_dirty();
            self.invalidate();
        }
    }

    /// Open `path` in `tid`'s viewer and start watching it. A previous
    /// document of the same terminal stops being watched first.
    pub fn open_viewer(&mut self, tid: TerminalId, path: std::path::PathBuf) {
        if let Some(old) = self.state.viewer.get(tid).map(|s| s.generation) {
            self.viewer_unwatch(tid, old);
        }
        let active = self.state.active_terminal == Some(tid);
        self.state.viewer.open(tid, path, active);
        // Watch at once, even in the background, so the document is ready
        // the moment the terminal is activated.
        self.viewer_watch(tid);
        self.mark_dirty();
        self.invalidate();
    }

    fn viewer_loader(&mut self) -> &crate::viewer::watch::Loader {
        if self.viewer_loader.is_none() {
            let wake = self
                .wake_fn
                .clone()
                .unwrap_or_else(|| self.window().make_wake_fn());
            self.viewer_loader = Some(crate::viewer::watch::Loader::spawn(
                wake,
                crate::viewer::page_origin(),
            ));
        }
        self.viewer_loader.as_ref().expect("just set")
    }

    pub(crate) fn viewer_watch(&mut self, tid: TerminalId) {
        if let Some(s) = self.state.viewer.get(tid) {
            let key = WatchKey {
                tid,
                generation: s.generation,
            };
            let path = s.path.clone();
            self.viewer_watched.insert((tid, s.generation));
            self.viewer_loader().watch(key, path);
        }
    }

    pub(crate) fn viewer_unwatch(&mut self, tid: TerminalId, generation: u64) {
        self.viewer_watched.remove(&(tid, generation));
        if let Some(l) = &self.viewer_loader {
            l.unwatch(WatchKey { tid, generation });
        }
    }

    /// Every viewer's current watch key, taken before a state change that
    /// may drop viewers (`AppState::close_terminal` forgets them).
    pub(super) fn viewer_watched_generations(&self) -> Vec<(TerminalId, u64)> {
        self.state
            .viewer
            .iter()
            .map(|(tid, s)| (*tid, s.generation))
            .collect()
    }

    /// Stop watching the viewers of `before` that no longer exist.
    pub(super) fn viewer_unwatch_gone(&mut self, before: &[(TerminalId, u64)]) {
        for (tid, generation) in before {
            if self.state.viewer.get(*tid).is_none() {
                self.viewer_unwatch(*tid, *generation);
            }
        }
    }

    /// Phase A: when the active terminal changes, drop viewer focus (also
    /// when the active terminal was closed); show the active terminal's
    /// viewer as seen (clears the 📄 badge); start watching a restored viewer
    /// the first time its terminal is active.
    pub(crate) fn sync_viewer_activation(&mut self) {
        let active = self.state.active_terminal;
        if active != self.viewer_last_active {
            self.viewer_last_active = active;
            self.set_viewer_focused(false);
        }
        let Some(tid) = active else { return };
        if self.state.viewer.has_unseen(tid) {
            self.state.viewer.mark_seen(tid);
            self.invalidate();
        }
        if let Some(s) = self.state.viewer.get(tid)
            && !self.viewer_watched.contains(&(tid, s.generation))
        {
            self.viewer_watch(tid);
        }
    }

    /// Phase A: apply finished loads from the watch thread.
    pub(crate) fn sync_viewer_documents(&mut self) {
        let Some(loader) = &self.viewer_loader else {
            return;
        };
        let mut events = Vec::new();
        while let Some(e) = loader.try_recv() {
            events.push(e);
        }
        for e in events {
            self.apply_load_event(e);
        }
    }

    pub(crate) fn apply_load_event(&mut self, e: LoadEvent) {
        let key = match &e {
            LoadEvent::Loaded { key, .. }
            | LoadEvent::Missing { key }
            | LoadEvent::TooLarge { key }
            | LoadEvent::Failed { key, .. } => *key,
        };
        let active = self.state.active_terminal == Some(key.tid);
        // Taken before `s` borrows the hub; an unused number is harmless.
        let next_version = self.state.viewer.next_version();
        let Some(s) = self.state.viewer.get_mut(key.tid) else {
            return;
        };
        if s.generation != key.generation {
            return; // Review Focus 3: an older open's result
        }
        let mut flash_started = false;
        match e {
            LoadEvent::Loaded { content, .. } => {
                let had = s.content.is_some();
                s.content = Some(content);
                s.version = next_version;
                s.status = DocStatus::Ready;
                if had && active {
                    s.updated_at = Some(std::time::Instant::now());
                    flash_started = true;
                }
            }
            LoadEvent::Missing { .. } => {
                s.status = if s.content.is_some() {
                    DocStatus::Deleted
                } else {
                    DocStatus::NotFound
                };
            }
            LoadEvent::TooLarge { .. } => s.status = DocStatus::TooLarge,
            LoadEvent::Failed { error, .. } => {
                if s.content.is_none() {
                    s.status = DocStatus::Error(error);
                }
            }
        }
        if flash_started {
            // Start the Updated fade now: keep the anim tick awake.
            self.refresh_anim_tick_awake();
        }
        self.invalidate();
    }

    /// Test-only: the scroll ratio remembered for `tid`'s viewer.
    #[doc(hidden)]
    pub fn test_viewer_scroll(&self, tid: TerminalId) -> Option<f32> {
        self.state.viewer.get(tid).map(|s| s.scroll)
    }

    #[doc(hidden)]
    pub fn test_viewer_is_watched(&self, tid: TerminalId, generation: u64) -> bool {
        self.viewer_watched.contains(&(tid, generation))
    }

    #[doc(hidden)]
    pub fn test_apply_load_event(&mut self, e: LoadEvent) {
        self.apply_load_event(e);
    }

    /// Move keyboard focus to / from the viewer page (the platform layer
    /// calls this when the page gains or loses real focus).
    pub fn set_viewer_focused(&mut self, focused: bool) {
        if self.state.viewer.focused != focused {
            self.state.viewer.focused = focused;
            self.invalidate();
        }
    }

    /// Whether the viewer may take keyboard focus: the active terminal has a
    /// viewer, the platform can show it, and the last frame declared its
    /// surface visible (not hidden by an inline modal, not laid out away).
    /// A page that is not on screen must never hold the keys.
    pub(super) fn viewer_focusable(&self) -> bool {
        self.state.viewer.platform_error.is_none()
            && self.state.active_terminal.is_some_and(|t| {
                self.viewer_declared == Some(t) && self.state.viewer.get(t).is_some()
            })
    }

    /// Phase B, before drawing: drop viewer focus when the frame about to
    /// be drawn cannot show the page (no viewer card in `tree`, an inline
    /// modal over it, or a platform error), so the declaration that follows
    /// carries `focus: false` and the cursor is drawn solid at once.
    pub(super) fn drop_viewer_focus_if_hidden(&mut self, tree_shows_viewer: bool) {
        let shown = tree_shows_viewer
            && !self.inline_modal_shown()
            && self.state.viewer.platform_error.is_none()
            && self
                .state
                .active_terminal
                .is_some_and(|t| self.state.viewer.get(t).is_some());
        if !shown {
            self.set_viewer_focused(false);
        }
    }

    /// The page gained or lost real focus. Gaining it counts only for the
    /// active terminal's viewer while it is shown (switching terminals
    /// clears focus, and a late GotFocus must not focus a viewer that is no
    /// longer shown).
    pub fn on_viewer_platform_focus(&mut self, focused: bool) {
        if focused && !self.viewer_focusable() {
            // Still render once: the next declaration (focus: false) is
            // what lets the platform take real focus back from the page.
            self.invalidate();
            return;
        }
        self.set_viewer_focused(focused);
    }

    pub fn viewer_focused(&self) -> bool {
        self.state.viewer.focused
    }

    /// Whether the terminal cursor is drawn as if its window were focused:
    /// a focused viewer page hollows it (spec D6). Focus reports to the
    /// shell (`attention.rs`) deliberately keep using the window state.
    pub(super) fn grid_window_focused(&self) -> bool {
        self.state.window_state.focused && !self.state.viewer.focused
    }

    /// Whether the active terminal's viewer page currently has focus.
    pub(super) fn viewer_has_focus(&self) -> bool {
        self.state.viewer.focused
            && self
                .state
                .active_terminal
                .is_some_and(|t| self.state.viewer.get(t).is_some())
    }

    /// A message from the viewer page (the platform layer passes the raw
    /// string from the WebView). Malformed messages are ignored.
    pub fn on_viewer_message(&mut self, json: &str) {
        let Ok(msg) = noriba_viewer::protocol::decode_page_message(json) else {
            tracing::debug!(%json, "ignored viewer message");
            return;
        };
        let Some(tid) = self.state.active_terminal else {
            return;
        };
        match msg {
            PageMessage::Ready => self.viewer_page_ready(),
            PageMessage::SelectDone => {
                if self.settings.clipboard.copy_on_select {
                    self.viewer_copy_request += 1;
                    self.invalidate();
                }
            }
            PageMessage::Copy {
                text,
                start_line,
                end_line,
                ..
            } => {
                let Some(s) = self.state.viewer.get(tid) else {
                    return;
                };
                let cwd = self.state.find_terminal(tid).and_then(|t| t.cwd.clone());
                let out = noriba_viewer::quote::format_copy(
                    &noriba_viewer::quote::Selection {
                        text: &text,
                        start_line,
                        end_line,
                    },
                    self.state.viewer.copy_format,
                    &s.path,
                    cwd.as_deref(),
                );
                if !self.window().write_clipboard_text(&out) {
                    tracing::debug!("viewer copy: clipboard write failed");
                }
            }
            PageMessage::Link { href } => self.viewer_follow_link(tid, &href),
            PageMessage::Scroll { ratio, version } => {
                let ratio = crate::viewer::state::sanitize_ratio(ratio, 0.0);
                // Only for the document the page showed: a scroll posted
                // before a terminal switch or a new document (or from the
                // empty loading page, which has no version) is dropped.
                if let Some(s) = self.state.viewer.get_mut(tid)
                    && version == Some(s.version)
                {
                    s.scroll = ratio;
                    self.mark_dirty();
                }
            }
            PageMessage::FocusTerminal => self.set_viewer_focused(false),
        }
    }

    /// Spec §4.5 / §7.3: `http(s)` opens in the browser, a relative Markdown
    /// file inside the document's folder opens in this viewer, everything
    /// else (other schemes, absolute paths, escapes) is ignored.
    fn viewer_follow_link(&mut self, tid: TerminalId, href: &str) {
        let lower = href.to_ascii_lowercase();
        if lower.starts_with("https://") || lower.starts_with("http://") {
            self.window().open_url(href);
            return;
        }
        // Anchors stay in the page; javascript:, data:, file: and absolute
        // paths are refused.
        if href.starts_with('#')
            || href.contains(':')
            || href.starts_with('/')
            || href.starts_with('\\')
        {
            return;
        }
        let Some(s) = self.state.viewer.get(tid) else {
            return;
        };
        let Some(dir) = s.path.parent() else {
            return;
        };
        let raw = href.split(['#', '?']).next().unwrap_or(href);
        // Link destinations arrive percent-encoded (`my%20doc.md`).
        let Some(rel) = noriba_viewer::resolve::percent_decode(raw) else {
            return;
        };
        if rel.is_empty() || rel.contains(char::from(0)) {
            return;
        }
        let target = dir.join(rel);
        let inside = target
            .canonicalize()
            .ok()
            .zip(dir.canonicalize().ok())
            .is_some_and(|(t, d)| t.starts_with(d));
        if inside && noriba_viewer::resolve::is_markdown(&target) && target.is_file() {
            self.open_viewer(tid, target);
        }
    }

    /// A noriba copy / paste chord while the viewer page may have focus.
    /// Returns whether the chord was consumed.
    pub fn handle_clipboard_chord(&mut self, chord: ClipboardChord) -> bool {
        match (chord, self.viewer_has_focus()) {
            (ClipboardChord::Copy, true) => {
                self.viewer_copy_request += 1;
                self.invalidate();
                true
            }
            // The page is read-only: nothing is pasted anywhere.
            (ClipboardChord::Paste, true) => true,
            (ClipboardChord::Copy, false) => {
                self.copy_selection_to_clipboard();
                true
            }
            (ClipboardChord::Paste, false) => self.paste_clipboard(),
        }
    }

    /// Test-only: set a terminal's cwd as the shell would report it.
    #[doc(hidden)]
    pub fn test_set_terminal_cwd(&mut self, tid: TerminalId, cwd: &str) {
        if let Some(t) = self.state.find_terminal_mut(tid) {
            t.cwd = Some(cwd.into());
        }
    }

    #[doc(hidden)]
    pub fn test_viewer_copy_request(&self) -> u64 {
        self.viewer_copy_request
    }

    #[doc(hidden)]
    pub fn test_grid_window_focused(&self) -> bool {
        self.grid_window_focused()
    }

    /// The viewer body was clicked (the real page focus is the platform's).
    pub(super) fn viewer_focus_body(&mut self) {
        if self.viewer_focusable() {
            self.set_viewer_focused(true);
        }
    }

    /// The viewer focus shortcut / menu item: moves focus between the
    /// terminal and a page that can take it.
    pub(super) fn toggle_viewer_focus(&mut self) {
        if self.state.viewer.focused {
            self.set_viewer_focused(false);
        } else if self.viewer_focusable() {
            self.set_viewer_focused(true);
        }
    }

    /// Record what the frame just presented declared (see
    /// `viewer_focusable`).
    pub(super) fn note_viewer_declared(&mut self, surface: Option<&ViewerSurfaceSpec>) {
        self.viewer_declared = surface.filter(|s| s.visible).map(|s| s.terminal);
    }

    /// The page reported it is ready: forget what was last pushed so the
    /// next declaration resends the document, and declare again.
    pub(crate) fn viewer_page_ready(&mut self) {
        self.window().reset_viewer_pushed();
        self.invalidate();
    }

    /// The colour scheme the terminal currently uses (unknown ids fall back
    /// to the default dark scheme, as the theme loader does).
    fn current_color_scheme(&self) -> &'static noriba_config::color_scheme::ColorSchemePreset {
        noriba_config::color_scheme::find_color_scheme(&self.settings.terminal.color_scheme)
            .unwrap_or(&noriba_config::color_scheme::BUILTIN_SCHEMES[0])
    }

    /// Whether a modal is drawn over the main window (not in its own
    /// window); the page would cover it, so the surface hides (spec §4.7).
    fn inline_modal_shown(&self) -> bool {
        !self.state.modal_stack.is_empty() && !self.modal_is_native()
    }

    /// The viewer body in DIP. An inline modal sends the card's hit targets
    /// to its scratch map, so then the laid-out card gives the rect.
    fn viewer_body_rect(&self, tid: TerminalId) -> Option<noriba_render::Rect> {
        self.hits.rect_of(&WidgetId::ViewerBody(tid)).or_else(|| {
            let card = self.viewer_split()?.viewer;
            Some(noriba_gallery::widgets::ViewerContainer::new(card, String::new()).body_rect())
        })
    }

    /// What the platform WebView should show for the active terminal this
    /// frame, or `None` when it has no viewer or no body rect was drawn.
    pub fn viewer_surface(&self) -> Option<ViewerSurfaceSpec> {
        let tid = self.state.active_terminal?;
        let s = self.state.viewer.get(tid)?;
        let body = self.viewer_body_rect(tid)?;
        Some(ViewerSurfaceSpec {
            body_rect_dip: body,
            terminal: tid,
            doc_version: s.version,
            content: s.content.clone(),
            mode: s.mode,
            theme: page_theme_with_font(self.current_color_scheme(), &self.settings.terminal.font),
            scroll: s.scroll,
            status_text: self
                .state
                .viewer
                .platform_error
                .clone()
                .or_else(|| status_text(&s.status)),
            copy_request: self.viewer_copy_request,
            visible: !self.inline_modal_shown(),
            focus: self.state.viewer.focused,
            doc_dir: s.path.parent().map(std::path::Path::to_path_buf),
            scale: self.present_scale(),
        })
    }

    /// Test-only: change the colour scheme through the Terminal Settings
    /// commit path.
    #[doc(hidden)]
    pub fn test_set_color_scheme(&mut self, id: &str) {
        let mut t = self.settings.terminal.clone();
        t.color_scheme = id.to_string();
        let wsl = self.settings.drag_drop.wsl_translate_paths;
        self.confirm_terminal_settings(t, wsl);
    }

    /// Test-only: the hit rect of `id` in DIP, from the last drawn frame.
    #[doc(hidden)]
    pub fn test_widget_rect(
        &self,
        id: &crate::widget_id::WidgetId,
    ) -> Option<noriba_gallery::primitives::Rect> {
        self.hits.rect_of(id)
    }

    /// v0.5.4: every project host, keyed by project.
    pub fn messaging_hosts(&self) -> &std::collections::HashMap<ProjectId, MessagingHost> {
        &self.messaging
    }

    /// Make the host of project `pid` match the project: none without a
    /// passcode, a fresh one after a rename or passcode change (carrying every
    /// join over to it). Returns whether a host exists afterwards. Hosts are
    /// only ever created here, on the first `noriba-cli msg` request from one
    /// of the project's terminals.
    pub(crate) fn ensure_messaging_host(&mut self, pid: ProjectId) -> bool {
        let project = self
            .state
            .projects
            .iter()
            .find(|p| p.id == pid)
            .map(|p| (p.name.clone(), p.passcode.clone()));
        let Some((project_name, passcode)) = project else {
            self.messaging.remove(&pid);
            return false;
        };
        let Some(passcode) = passcode.filter(|p| !p.trim().is_empty()) else {
            self.messaging.remove(&pid);
            return false;
        };
        if self
            .messaging
            .get(&pid)
            .is_some_and(|h| h.project_name() == project_name && h.passcode() == passcode)
        {
            return true;
        }

        let wake = self
            .wake_fn
            .clone()
            .unwrap_or_else(|| self.window().make_wake_fn());
        let discovery = if self.messaging_mdns {
            match noriba_messaging::discovery::DiscoveryService::new() {
                Ok(d) => d,
                Err(e) => {
                    tracing::warn!("failed to start mDNS for messaging: {e}");
                    self.messaging.remove(&pid);
                    return false;
                }
            }
        } else {
            noriba_messaging::discovery::DiscoveryService::disabled()
        };
        match MessagingHost::new_with_discovery(&project_name, &passcode, wake, discovery) {
            Ok(mut host) => {
                // A rebuilt host keeps the joins of the one it replaces; the old
                // one unregisters its instances when it drops, before the new
                // registrations go out.
                if let Some(old) = self.messaging.remove(&pid) {
                    let joins: Vec<_> = old.joined().map(|(t, i)| (t, i.clone())).collect();
                    drop(old);
                    for (tid, info) in joins {
                        if let Err(e) =
                            host.join(tid, &info.role, info.desc.as_deref(), info.auto_enter)
                        {
                            tracing::warn!(
                                "failed to re-join a terminal after a project change: {e}"
                            );
                        }
                    }
                }
                self.messaging.insert(pid, host);
                true
            }
            Err(e) => {
                tracing::warn!("failed to initialize messaging host: {e}");
                self.messaging.remove(&pid);
                false
            }
        }
    }

    /// Phase A: keep the hosts in step with the project list. A deleted
    /// project or a cleared passcode drops its host; a rename or a new
    /// passcode rebuilds it with its joins.
    pub(crate) fn sync_messaging_hosts(&mut self) {
        let pids: Vec<ProjectId> = self.messaging.keys().copied().collect();
        for pid in pids {
            self.ensure_messaging_host(pid);
        }
    }

    /// Phase A: drain incoming network messages and inject into matching terminals.
    pub(crate) fn sync_messaging_incoming(&mut self) {
        // The sender resolves roles and id prefixes (`select_targets`); the
        // receiver trusts only the exact id of one of its own joined
        // terminals, so a message never lands in two terminals.
        let mut deliveries: Vec<(TerminalId, bool, IncomingMessage)> = Vec::new();
        for host in self.messaging.values() {
            for msg in host.drain_incoming() {
                let Some(target) = msg.target_id.as_deref() else {
                    continue;
                };
                let hit = host
                    .joined()
                    .find(|(tid, _)| tid.into_uuid().to_string().eq_ignore_ascii_case(target));
                if let Some((tid, info)) = hit {
                    deliveries.push((tid, info.auto_enter, msg));
                }
            }
        }

        for (tid, auto_enter, msg) in deliveries {
            // ExecuteEnter = receiver.auto_enter && !message.no_enter, and the
            // Enter goes after the paste bracket: a multi-line message is one
            // paste, never a sequence of commands.
            let execute = auto_enter && !msg.no_enter;
            let enter: &[u8] = if execute { MESSAGE_ENTER } else { b"" };
            // Network text is typed, never interpreted: no escape sequences,
            // and no raw newline either unless execution was allowed anyway.
            let content = crate::messaging::sanitize_content(&msg.content);
            if self.paste_into(tid, &content, enter, execute) {
                self.mark_dirty();
                self.invalidate();
            }
        }
    }
}
