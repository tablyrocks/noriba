//! Top-level UI + session-routing state (spec §5.1). Owned by `App`
//! alongside the `HashMap<TerminalId, Session>` of live sessions — this
//! struct itself carries no `Session`/PTY handles, only the ids and UI
//! bookkeeping needed to route input and lay out the widget tree.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use crate::attention::Attention;
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::modal::{Modal, ModalPresentation};
use crate::state::project::{Project, TerminalSpec};
use crate::state::session_status::{CompletionToast, ExitInfo};
use crate::state::window_state::WindowState;
use crate::widget_id::{NewTerminalShell, WidgetId};

/// v0.3.6 Task 5: direction for the Alt+←/→ terminal cycle
/// (`AppState::focus_terminal_in_active_project`).
pub enum TerminalCycleDir {
    Prev,
    Next,
}

/// #213: a one-line notice shown in the header, self-expiring.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveNotice {
    pub text: String,
    pub expires_at: Instant,
}

pub struct AppState {
    pub projects: Vec<Project>,
    pub active_project: Option<ProjectId>,
    pub active_terminal: Option<TerminalId>,
    pub sidebar_width: f32,
    /// v0.5.1: the sidebar is collapsed into the rail alone. Collapsing
    /// never changes `sidebar_width`, so expanding restores it.
    pub sidebar_collapsed: bool,
    /// spec D4: most-recently-used order of projects, newest first. Drives
    /// the Ctrl+Shift+Up/Down cycle; the display order (`projects`) never
    /// changes on activation. Not persisted.
    pub project_mru: Vec<ProjectId>,
    /// spec decision 6: the terminal last seen in each project. Not persisted.
    pub last_active_terminal: HashMap<ProjectId, TerminalId>,
    /// spec 2.4: the next build scrolls the active tile / row into view. Not persisted.
    pub sidebar_reveal_pending: bool,
    /// v0.5.16: pixels the rail's tiles are scrolled by; `build_widget_tree`
    /// writes back the value clamped to this frame's rail. Not persisted.
    pub rail_scroll_y: f32,
    /// v0.5.16: pixels the sidebar panel is scrolled by; clamped like
    /// `rail_scroll_y` (left alone while collapsed). Not persisted.
    pub panel_scroll_y: f32,
    pub preview_scroll_offset: usize,
    /// How many `PreviewCard`s fit in the carousel viewport, as of the most
    /// recent `build_widget_tree` pass (spec §4.3). Cached here — rather
    /// than recomputed — so `ensure_preview_visible` / `carousel_next` can
    /// clamp `preview_scroll_offset` without needing a `Rect` or cell
    /// metrics to hand. One frame stale by construction: a click dispatch
    /// reads whatever `build_widget_tree` last computed, and the next
    /// `render` refreshes it before the frame after that is drawn.
    pub preview_visible_count: usize,
    pub hover_widget: Option<WidgetId>,
    pub focused_widget: WidgetId,
    /// Stack of open modals (spec §3.5) — the top entry gates all
    /// foreground input; empty means no modal is showing.
    pub modal_stack: Vec<Modal>,
    /// Where the modals are drawn (v0.4.19): over the main window (macOS,
    /// and the Windows fallback) or in their own native windows (Windows).
    /// `App::render` refreshes it before every widget-tree build; with
    /// `NativeWindow` the tree carries no scrim or modal node, so the main
    /// window's layout pass never rewrites the modal's geometry.
    pub modal_presentation: ModalPresentation,
    /// Focus saved on each `modal_stack` push, restored (in LIFO order)
    /// on pop, so closing a modal returns focus to whatever widget had
    /// it beforehand rather than resetting to a fixed default.
    pub focus_before_modal: Vec<WidgetId>,
    /// Task 10 (v0.3.6): the shell kind of the most recent successful
    /// spawn (via ProjectHeaderBar pill, ShellPickerModal, or CLI
    /// --shell). Consumed by `Modal::shell_picker(last_spawned)` to
    /// preselect the same choice next time. Persisted through
    /// settings.toml (Task 18).
    pub last_spawned_shell: Option<NewTerminalShell>,
    /// Active crash recovery toast notifications (v0.4.2).
    pub toasts: Vec<ToastItem>,
    /// Inactive terminals with unread bell notifications (v0.4.4).
    pub unread_bells: HashSet<TerminalId>,
    /// v0.4.6: terminals with a non-zero exit awaiting user acknowledgment.
    /// Cleared on `set_active_terminal` / `close_terminal` / `reconnect_terminal`.
    pub unread_failures: HashMap<TerminalId, ExitInfo>,
    /// v0.4.23: terminals waiting for the user (only `Attention::Waiting`
    /// entries). A state, not an unread mark: activating the terminal does
    /// not clear it (spec §0).
    pub attention: HashMap<TerminalId, Attention>,
    /// v0.4.6: pending completion notifications. Max 3 stacked; oldest
    /// dropped on overflow. Coexists with v0.4.2 crash toasts (`toasts`)
    /// in the same bottom-right vertical stack.
    pub completion_toasts: Vec<CompletionToast>,
    /// #213: the temporary link-refusal notice shown in the active
    /// terminal's header label until `expires_at`.
    pub active_notice: Option<ActiveNotice>,
    /// v0.4.7: cached window focus / minimize / power state from Win32
    /// events. Not persisted to workspace.toml — overwritten by the
    /// next WM_ACTIVATE / WM_SIZE / WM_POWERBROADCAST after boot.
    pub window_state: WindowState,
    /// v0.5.0: per-terminal file viewer state.
    pub viewer: crate::viewer::state::ViewerHub,
    /// #87: terminals of other noriba processes in the same projects.
    pub remote: crate::state::remote::RemoteHub,
    /// v0.5.17: the reply panel of the active remote terminal, when open.
    pub remote_input: Option<crate::state::remote_input::RemoteInputPanel>,
    /// The last seq given to a reply (the viewer numbers its sends; never reused).
    pub next_reply_seq: u64,
}

impl Default for AppState {
    fn default() -> Self {
        Self::empty()
    }
}

/// An active toast notification item displayed in the toast overlay
/// (`SessionCrash`: v0.4.2; `StartupCrash`: v0.4.8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToastItem {
    SessionCrash {
        terminal_id: TerminalId,
        terminal_name: String,
        exit_code: Option<u32>,
        /// v0.5.0-mac.5a: see `TerminalStatus::Dead::signal`.
        signal: Option<String>,
    },
    StartupCrash {
        report_filename: String,
        summary: String,
        reports_dir: std::path::PathBuf,
    },
    /// v0.5.19 (#3): a one-line notice (`AppState::push_notice`). Belongs to
    /// no terminal; closed with its dismiss button.
    Notice { id: u64, text: String },
}

impl AppState {
    /// Splitter drag lower clamp (spec §4.4; 256 since v0.5.16). One source
    /// of truth with the gallery widget.
    pub const SIDEBAR_MIN_PX: f32 = noriba_gallery::widgets::Sidebar::MIN_WIDTH_PX;
    /// Splitter drag upper clamp (spec §4.4). Above this the sidebar
    /// starts crowding out the main terminal.
    pub const SIDEBAR_MAX_PX: f32 = noriba_gallery::widgets::Sidebar::MAX_WIDTH_PX;
    /// Sidebar width at startup (spec §4.4), matching
    /// `noriba_gallery::widgets::Sidebar::DEFAULT_WIDTH_PX`.
    pub const SIDEBAR_INITIAL_PX: f32 = 288.0;

    /// Build an empty state without any seed projects or terminals.
    pub fn new() -> Self {
        Self::empty()
    }

    /// Build an empty state without any seed projects or terminals.
    pub fn empty() -> Self {
        Self {
            projects: Vec::new(),
            active_project: None,
            active_terminal: None,
            sidebar_width: Self::SIDEBAR_INITIAL_PX,
            sidebar_collapsed: false,
            project_mru: Vec::new(),
            last_active_terminal: HashMap::new(),
            sidebar_reveal_pending: false,
            rail_scroll_y: 0.0,
            panel_scroll_y: 0.0,
            preview_scroll_offset: 0,
            preview_visible_count: 0,
            hover_widget: None,
            focused_widget: WidgetId::MainTerminal,
            modal_stack: Vec::new(),
            modal_presentation: ModalPresentation::Inline,
            focus_before_modal: Vec::new(),
            last_spawned_shell: None,
            toasts: Vec::new(),
            unread_bells: HashSet::new(),
            unread_failures: HashMap::new(),
            attention: HashMap::new(),
            completion_toasts: Vec::new(),
            active_notice: None,
            window_state: WindowState::boot(),
            viewer: Default::default(),
            remote: Default::default(),
            remote_input: None,
            next_reply_seq: 0,
        }
    }

    /// Build the initial state: a single default ("General") project,
    /// no terminals yet, nothing active. The caller (`App::new`) inserts
    /// the freshly spawned terminal into the returned project id and
    /// then sets `active_terminal` itself — `seeded` deliberately leaves
    /// it `None` so that invariant is visible to callers/tests rather
    /// than silently assumed here.
    pub fn seeded() -> (Self, ProjectId) {
        let project = Project::default_seed();
        let pid = project.id;
        let state = Self {
            projects: vec![project],
            active_project: Some(pid),
            active_terminal: None,
            sidebar_width: Self::SIDEBAR_INITIAL_PX,
            sidebar_collapsed: false,
            project_mru: vec![pid],
            last_active_terminal: HashMap::new(),
            sidebar_reveal_pending: false,
            rail_scroll_y: 0.0,
            panel_scroll_y: 0.0,
            preview_scroll_offset: 0,
            preview_visible_count: 0,
            hover_widget: None,
            focused_widget: WidgetId::MainTerminal,
            modal_stack: Vec::new(),
            modal_presentation: ModalPresentation::Inline,
            focus_before_modal: Vec::new(),
            last_spawned_shell: None,
            toasts: Vec::new(),
            unread_bells: HashSet::new(),
            unread_failures: HashMap::new(),
            attention: HashMap::new(),
            completion_toasts: Vec::new(),
            active_notice: None,
            window_state: WindowState::boot(),
            viewer: Default::default(),
            remote: Default::default(),
            remote_input: None,
            next_reply_seq: 0,
        };
        (state, pid)
    }

    /// v0.4.23: `(terminal, waiting since)` for every waiting terminal.
    pub fn waiting_terminals(&self) -> Vec<(TerminalId, Instant)> {
        self.attention
            .iter()
            .filter_map(|(tid, a)| a.waiting_since().map(|since| (*tid, since)))
            .collect()
    }

    /// Which project owns `tid`, if any.
    pub fn find_project_of(&self, tid: TerminalId) -> Option<ProjectId> {
        self.projects
            .iter()
            .find(|p| p.terminals.iter().any(|t| t.id == tid))
            .map(|p| p.id)
    }

    /// Make `tid` the active terminal, and keep `active_project` in sync
    /// with whichever project owns it (spec 5.2). Moves the owning project
    /// to the MRU front (the display order never changes), remembers `tid`
    /// as the project's last-seen terminal, asks the sidebar to reveal it
    /// and asks the preview carousel to keep `tid` in view. A no-op on
    /// `tid` not belonging to any project (leaves both ids unchanged) —
    /// callers only ever pass a live terminal id.
    pub fn set_active_terminal(&mut self, tid: TerminalId) {
        self.mark_terminal_seen(tid);
        let Some(pid) = self.project_of_any(tid) else {
            return;
        };
        self.active_project = Some(pid);
        self.active_terminal = Some(tid);
        self.touch_project_mru(pid);
        self.last_active_terminal.insert(pid, tid);
        self.sidebar_reveal_pending = true;
        self.ensure_preview_visible(tid);
    }

    /// Make `pid` the active project and move it to the MRU front.
    /// Leaves `active_terminal` alone when it still belongs to `pid`;
    /// otherwise activates the terminal last seen in `pid`, falling back to
    /// its first terminal (or `None` if `pid` has none). The chosen
    /// terminal is remembered, the sidebar is asked to reveal it and the
    /// preview carousel keeps it in view.
    pub fn set_active_project(&mut self, pid: ProjectId) {
        self.touch_project_mru(pid);
        self.active_project = Some(pid);
        self.sidebar_reveal_pending = true;
        let terminal_still_owned = self
            .active_terminal
            .is_some_and(|tid| self.project_of_any(tid) == Some(pid));
        if !terminal_still_owned {
            let next_tid = self.preferred_terminal_of(pid);
            self.active_terminal = next_tid;
            if let Some(tid) = next_tid {
                self.ensure_preview_visible(tid);
            }
        }
        if let Some(tid) = self.active_terminal
            && self.project_of_any(tid) == Some(pid)
        {
            self.last_active_terminal.insert(pid, tid);
        }
    }

    /// Ask the preview carousel to scroll `tid` into view (spec §4.3):
    /// shift `preview_scroll_offset` left or right just far enough that
    /// `tid`'s card index falls inside `[offset, offset + preview_visible_count)`.
    /// A no-op when `tid` doesn't belong to any project, or is already
    /// visible — including whenever the project has no more terminals than
    /// fit in the viewport, since every index is then trivially `<
    /// preview_visible_count`.
    pub fn ensure_preview_visible(&mut self, tid: TerminalId) {
        let Some(pid) = self.project_of_any(tid) else {
            return;
        };
        let Some(index) = self.terminal_rows(pid).iter().position(|t| *t == tid) else {
            return;
        };
        let visible = self.preview_visible_count.max(1);
        if index < self.preview_scroll_offset {
            self.preview_scroll_offset = index;
        } else if index >= self.preview_scroll_offset + visible {
            self.preview_scroll_offset = index + 1 - visible;
        }
    }

    /// Scroll the preview carousel one card left. Saturates at 0 — the
    /// `<` nav button is disabled there so this is reachable only via a
    /// stray dispatch, not a normal click (spec §4.3).
    pub fn carousel_prev(&mut self) {
        self.preview_scroll_offset = self.preview_scroll_offset.saturating_sub(1);
    }

    /// Scroll the preview carousel one card right, clamped so the track
    /// never scrolls past the last full page. `session_count` is the
    /// active project's terminal count — the caller (`App::dispatch`)
    /// looks it up since `AppState` alone doesn't know which project is
    /// active without another traversal at the call site.
    pub fn carousel_next(&mut self, session_count: usize) {
        if session_count > self.preview_visible_count {
            let max_offset = session_count - self.preview_visible_count;
            self.preview_scroll_offset = (self.preview_scroll_offset + 1).min(max_offset);
        }
    }

    /// Drop the unread badges and toasts of a terminal that is going away.
    /// Its toasts would point at nothing (v0.5.0-mac.5b QA: Reconnect /
    /// Delete / click-to-activate did nothing); startup-crash toasts belong
    /// to no terminal and stay.
    pub(crate) fn forget_terminal_notifications(&mut self, tid: TerminalId) {
        self.unread_bells.remove(&tid);
        self.unread_failures.remove(&tid);
        self.attention.remove(&tid);
        self.toasts.retain(|t| match t {
            ToastItem::SessionCrash { terminal_id, .. } => *terminal_id != tid,
            ToastItem::StartupCrash { .. } | ToastItem::Notice { .. } => true,
        });
        self.completion_toasts.retain(|t| t.tid != tid);
        self.viewer.forget(tid);
    }

    /// Remove `tid` from its owning project and hand back the terminal
    /// that should become active in its place: the right neighbour
    /// first, falling back to the left neighbour, then `None` when the
    /// closed terminal was the project's last one. Only updates
    /// `active_terminal` when `tid` *was* the active terminal (spec
    /// §5.5) — closing a background terminal must not steal focus away
    /// from whatever the user is currently looking at. A replacement that
    /// becomes active is remembered as the project's last-seen terminal and
    /// the sidebar is asked to reveal it.
    pub fn close_terminal(&mut self, tid: TerminalId) -> Option<TerminalId> {
        self.forget_terminal_notifications(tid);
        let pid = self.find_project_of(tid)?;
        let project = self.projects.iter_mut().find(|p| p.id == pid)?;
        let idx = project.terminals.iter().position(|t| t.id == tid)?;
        project.terminals.remove(idx);
        self.last_active_terminal.retain(|_, last| *last != tid);
        let new_active = if idx < project.terminals.len() {
            Some(project.terminals[idx].id)
        } else if idx > 0 {
            Some(project.terminals[idx - 1].id)
        } else {
            None
        };
        if self.active_terminal == Some(tid) {
            self.active_terminal = new_active;
            if let Some(next) = new_active {
                self.last_active_terminal.insert(pid, next);
                self.sidebar_reveal_pending = true;
            }
        }
        new_active
    }

    /// Create a new project with `name` and return its id. The project
    /// is initialized with no terminals and is appended to the end of the
    /// MRU list (the caller activates it with `set_active_project`).
    pub fn add_project(&mut self, name: String) -> ProjectId {
        let pid = ProjectId::new();
        let project = Project {
            id: pid,
            name,
            is_default: false,
            passcode: None,
            previews_hidden: None,
            terminals: Vec::new(),
        };
        self.projects.push(project);
        self.project_mru.push(pid);
        pid
    }

    /// Rename the project with `pid` to `new_name`. Returns `Err` if
    /// the project is not found, or if it is the default ("General")
    /// project — the default project cannot be renamed (spec change,
    /// Manual QA finding S1).
    pub fn rename_project(&mut self, pid: ProjectId, new_name: String) -> Result<(), &'static str> {
        let project = self
            .projects
            .iter_mut()
            .find(|p| p.id == pid)
            .ok_or("project not found")?;
        if project.is_default {
            return Err("default project cannot be renamed");
        }
        project.name = new_name;
        Ok(())
    }

    /// Remove the project with `pid` and all its child terminals,
    /// returning the list of terminal ids that must be closed. If `pid`
    /// was the active project, the most recently used remaining project
    /// (`project_mru`, falling back to display order) is activated through
    /// `set_active_project`, or nothing is active when no project remains.
    /// If `pid` was not found, returns an empty list (no-op).
    pub fn delete_project_cascade(&mut self, pid: ProjectId) -> Vec<TerminalId> {
        let mut removed_terminals = Vec::new();
        if let Some(idx) = self.projects.iter().position(|p| p.id == pid) {
            for t in &self.projects[idx].terminals {
                removed_terminals.push(t.id);
            }
            for tid in &removed_terminals {
                self.forget_terminal_notifications(*tid);
            }
            self.projects.remove(idx);
            self.project_mru.retain(|p| *p != pid);
            self.last_active_terminal.remove(&pid);
            if self.active_project == Some(pid) {
                let next = self
                    .project_mru
                    .first()
                    .copied()
                    .or_else(|| self.projects.first().map(|p| p.id));
                match next {
                    Some(next) => self.set_active_project(next),
                    None => {
                        self.active_project = None;
                        self.active_terminal = None;
                    }
                }
            } else if let Some(active) = self.active_terminal
                && removed_terminals.contains(&active)
            {
                self.active_terminal = self
                    .active_project
                    .and_then(|apid| self.projects.iter().find(|p| p.id == apid))
                    .and_then(|p| p.terminals.first())
                    .map(|t| t.id);
                if let Some(tid) = self.active_terminal {
                    self.ensure_preview_visible(tid);
                }
            }
        }
        removed_terminals
    }

    /// Remove the project with `pid` and all its child terminals.
    /// Convenience wrapper around `delete_project_cascade` for callers
    /// who don't need the list of removed terminal ids.
    pub fn remove_project(&mut self, pid: ProjectId) {
        self.delete_project_cascade(pid);
    }

    /// Check whether `name` (trimmed) conflicts with any existing project
    /// name (case-insensitive). If `exclude` is `Some(pid)`, that project
    /// is skipped — allowing rename to a project's current name.
    pub fn project_name_conflict(&self, name: &str, exclude: Option<ProjectId>) -> bool {
        let name = name.trim();
        self.projects
            .iter()
            .any(|p| Some(p.id) != exclude && p.name.eq_ignore_ascii_case(name))
    }

    /// Count the total number of terminals across all projects.
    pub fn live_terminal_count(&self) -> usize {
        self.projects.iter().map(|p| p.terminals.len()).sum()
    }

    /// Clear all unread badges (bell, failure) on `tid`. Call whenever the
    /// user just activated/viewed this terminal, so unread state doesn't
    /// linger past the moment it was seen.
    fn mark_terminal_seen(&mut self, tid: TerminalId) {
        self.unread_bells.remove(&tid);
        self.unread_failures.remove(&tid);
    }

    /// v0.3.6 Task 3: activate `pid` WITHOUT touching the MRU. Used while
    /// an Alt+Tab-style project cycle is in progress; the MRU commit is
    /// deferred to `App::commit_cycle_mru` when Ctrl is released.
    /// Mirrors `set_active_project`'s active_terminal fallback: if the
    /// current `active_terminal` no longer belongs to `pid`, switch to
    /// the terminal last seen there (or its first, or `None` when empty).
    pub fn cycle_step(&mut self, pid: ProjectId) {
        // Deliberately does NOT call touch_project_mru.
        self.active_project = Some(pid);
        self.sidebar_reveal_pending = true;
        let terminal_still_owned = self
            .active_terminal
            .is_some_and(|tid| self.project_of_any(tid) == Some(pid));
        if !terminal_still_owned {
            let next_tid = self.preferred_terminal_of(pid);
            self.active_terminal = next_tid;
            if let Some(tid) = next_tid {
                self.mark_terminal_seen(tid);
                self.ensure_preview_visible(tid);
            }
        }
    }

    /// v0.3.6 Task 4: Alt+N (N in 1..=9). Activates the N-th terminal
    /// (1-based) of the active project. No-op — leaves `active_terminal`
    /// unchanged — when: there is no active project, `one_based_idx` is 0,
    /// `one_based_idx` exceeds the project's terminal count, or the
    /// project has no terminals at all. Deliberately does NOT fall back to
    /// "last tab" for an out-of-range index (unlike Windows Terminal's
    /// Ctrl+9) — spec §3.2 out-of-range is a no-op.
    pub fn select_terminal_by_index(&mut self, one_based_idx: usize) {
        let Some(pid) = self.active_project else {
            return;
        };
        let Some(project) = self.projects.iter().find(|p| p.id == pid) else {
            return;
        };
        let Some(idx0) = one_based_idx.checked_sub(1) else {
            return;
        };
        let Some(term) = project.terminals.get(idx0) else {
            return;
        };
        let tid = term.id;
        self.set_active_terminal(tid);
    }

    /// v0.3.6 Task 5: Alt+←/→. Moves `active_terminal` to the
    /// previous/next terminal (Vec order) within the active project,
    /// wrapping at both ends. No-op when there is no active project, the
    /// project has fewer than 2 terminals, or `active_terminal` no longer
    /// belongs to the active project. When the active project has ≥ 2
    /// terminals but `active_terminal` is `None`, activates the first
    /// terminal instead of stepping — matching `select_terminal_by_index`'s
    /// fallback rather than treating "no selection" as an index to offset.
    pub fn focus_terminal_in_active_project(&mut self, dir: TerminalCycleDir) {
        let Some(pid) = self.active_project else {
            return;
        };
        let Some(project) = self.projects.iter().find(|p| p.id == pid) else {
            return;
        };
        if project.terminals.len() < 2 {
            return;
        }
        let Some(cur_tid) = self.active_terminal else {
            let first = project.terminals[0].id;
            self.set_active_terminal(first);
            return;
        };
        let Some(cur_idx) = project.terminals.iter().position(|t| t.id == cur_tid) else {
            return;
        };
        let n = project.terminals.len();
        let next_idx = match dir {
            TerminalCycleDir::Next => (cur_idx + 1) % n,
            TerminalCycleDir::Prev => (cur_idx + n - 1) % n,
        };
        let next_tid = project.terminals[next_idx].id;
        self.set_active_terminal(next_tid);
    }

    /// Push a toast notification (v0.4.2 `SessionCrash`, v0.4.8
    /// `StartupCrash`). Deduplicates on each variant's own identity
    /// (`terminal_id` for `SessionCrash`, `report_filename` for
    /// `StartupCrash`) — a no-op if a matching toast is already present —
    /// and caps the list at 3 items (dropping the oldest item when full).
    pub fn push_toast(&mut self, item: ToastItem) {
        let is_duplicate = self.toasts.iter().any(|t| match (t, &item) {
            (
                ToastItem::SessionCrash { terminal_id: a, .. },
                ToastItem::SessionCrash { terminal_id: b, .. },
            ) => a == b,
            (
                ToastItem::StartupCrash {
                    report_filename: a, ..
                },
                ToastItem::StartupCrash {
                    report_filename: b, ..
                },
            ) => a == b,
            (ToastItem::Notice { text: a, .. }, ToastItem::Notice { text: b, .. }) => a == b,
            _ => false,
        });
        if is_duplicate {
            return;
        }
        if self.toasts.len() >= 3 {
            self.toasts.remove(0);
        }
        self.toasts.push(item);
    }

    /// Dismiss all `SessionCrash` toast notifications for `tid`. Does not
    /// affect `StartupCrash` toasts, which are dismissed by
    /// `report_filename` (see v0.4.8 Task 18).
    pub fn dismiss_toast(&mut self, tid: TerminalId) {
        self.toasts.retain(
            |t| !matches!(t, ToastItem::SessionCrash { terminal_id, .. } if *terminal_id == tid),
        );
    }

    /// Look up a `TerminalSpec` by its `TerminalId` across all projects.
    pub fn find_terminal(&self, tid: TerminalId) -> Option<&TerminalSpec> {
        self.projects
            .iter()
            .find_map(|p| p.terminals.iter().find(|t| t.id == tid))
    }

    /// Look up a mutable `TerminalSpec` by its `TerminalId` across all projects.
    pub fn find_terminal_mut(&mut self, tid: TerminalId) -> Option<&mut TerminalSpec> {
        self.projects
            .iter_mut()
            .find_map(|p| p.terminals.iter_mut().find(|t| t.id == tid))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::project::TerminalSpec;
    use crate::state::shell_choice::ShellChoice;

    #[test]
    fn add_project_appends_and_returns_id() {
        let (mut state, _) = AppState::seeded();
        let pid = state.add_project("new".into());
        assert_eq!(state.projects.last().unwrap().id, pid);
        assert_eq!(state.projects.last().unwrap().name, "new");
        assert!(!state.projects.last().unwrap().is_default);
    }

    #[test]
    fn rename_project_updates_name() {
        let (mut state, _seed) = AppState::seeded();
        let pid = state.add_project("temp".into());
        state.rename_project(pid, "renamed".into()).unwrap();
        assert_eq!(
            state.projects.iter().find(|p| p.id == pid).unwrap().name,
            "renamed"
        );
    }

    #[test]
    fn rename_project_missing_returns_err() {
        let (mut state, _) = AppState::seeded();
        let bogus = ProjectId::new();
        assert!(state.rename_project(bogus, "x".into()).is_err());
    }

    #[test]
    fn rename_default_project_returns_err() {
        let (mut state, pid) = AppState::seeded();
        assert!(state.rename_project(pid, "renamed default".into()).is_err());
        assert_eq!(
            state.projects.iter().find(|p| p.id == pid).unwrap().name,
            crate::state::project::DEFAULT_PROJECT_NAME
        );
    }

    #[test]
    fn project_name_conflict_is_case_insensitive() {
        let (mut state, _seed) = AppState::seeded();
        let pid = state.add_project("temp".into());
        state.rename_project(pid, "MyProject".into()).unwrap();
        assert!(state.project_name_conflict("myproject", None));
        assert!(!state.project_name_conflict("myproject", Some(pid)));
    }

    #[test]
    fn delete_project_removes_non_default_and_returns_terminals() {
        let (mut state, _default_pid) = AppState::seeded();
        let pid = state.add_project("temp".into());
        let tid1 = TerminalId::new();
        let tid2 = TerminalId::new();
        let proj = state.projects.iter_mut().find(|p| p.id == pid).unwrap();
        proj.terminals.push(TerminalSpec::plant_with_id(
            tid1,
            ShellChoice::PowerShell7,
            None,
        ));
        proj.terminals.push(TerminalSpec::plant_with_id(
            tid2,
            ShellChoice::PowerShell7,
            None,
        ));
        let removed = state.delete_project_cascade(pid);
        assert_eq!(removed.len(), 2);
        assert!(removed.contains(&tid1));
        assert!(!state.projects.iter().any(|p| p.id == pid));
    }

    #[test]
    fn live_terminal_count_totals_across_projects() {
        let (mut state, pid_a) = AppState::seeded();
        let pid_b = state.add_project("b".into());
        for p in state.projects.iter_mut() {
            p.terminals.push(TerminalSpec::plant_with_id(
                TerminalId::new(),
                ShellChoice::PowerShell7,
                None,
            ));
        }
        let _ = (pid_a, pid_b);
        assert_eq!(state.live_terminal_count(), 2);
    }

    fn toast_exit_code(item: &ToastItem) -> Option<u32> {
        match item {
            ToastItem::SessionCrash { exit_code, .. } => *exit_code,
            ToastItem::StartupCrash { .. } | ToastItem::Notice { .. } => None,
        }
    }

    fn toast_terminal_id(item: &ToastItem) -> TerminalId {
        match item {
            ToastItem::SessionCrash { terminal_id, .. } => *terminal_id,
            ToastItem::StartupCrash { .. } | ToastItem::Notice { .. } => {
                panic!("not a SessionCrash toast")
            }
        }
    }

    #[test]
    fn push_toast_deduplicates_by_terminal_id() {
        let (mut state, _) = AppState::seeded();
        let tid = TerminalId::new();
        state.push_toast(ToastItem::SessionCrash {
            terminal_id: tid,
            terminal_name: "term-1".into(),
            exit_code: Some(1),
            signal: None,
        });
        state.push_toast(ToastItem::SessionCrash {
            terminal_id: tid,
            terminal_name: "term-1-dup".into(),
            exit_code: Some(2),
            signal: None,
        });
        assert_eq!(state.toasts.len(), 1);
        assert_eq!(toast_exit_code(&state.toasts[0]), Some(1));
    }

    #[test]
    fn push_toast_caps_at_three_dropping_oldest() {
        let (mut state, _) = AppState::seeded();
        let t1 = TerminalId::new();
        let t2 = TerminalId::new();
        let t3 = TerminalId::new();
        let t4 = TerminalId::new();

        state.push_toast(ToastItem::SessionCrash {
            terminal_id: t1,
            terminal_name: "t1".into(),
            exit_code: Some(1),
            signal: None,
        });
        state.push_toast(ToastItem::SessionCrash {
            terminal_id: t2,
            terminal_name: "t2".into(),
            exit_code: Some(2),
            signal: None,
        });
        state.push_toast(ToastItem::SessionCrash {
            terminal_id: t3,
            terminal_name: "t3".into(),
            exit_code: Some(3),
            signal: None,
        });
        assert_eq!(state.toasts.len(), 3);

        state.push_toast(ToastItem::SessionCrash {
            terminal_id: t4,
            terminal_name: "t4".into(),
            exit_code: Some(4),
            signal: None,
        });
        assert_eq!(state.toasts.len(), 3);
        assert_eq!(toast_terminal_id(&state.toasts[0]), t2);
        assert_eq!(toast_terminal_id(&state.toasts[1]), t3);
        assert_eq!(toast_terminal_id(&state.toasts[2]), t4);
    }

    #[test]
    fn dismiss_toast_removes_matching_terminal_id() {
        let (mut state, _) = AppState::seeded();
        let t1 = TerminalId::new();
        let t2 = TerminalId::new();

        state.push_toast(ToastItem::SessionCrash {
            terminal_id: t1,
            terminal_name: "t1".into(),
            exit_code: Some(1),
            signal: None,
        });
        state.push_toast(ToastItem::SessionCrash {
            terminal_id: t2,
            terminal_name: "t2".into(),
            exit_code: Some(2),
            signal: None,
        });
        assert_eq!(state.toasts.len(), 2);

        state.dismiss_toast(t1);
        assert_eq!(state.toasts.len(), 1);
        assert_eq!(toast_terminal_id(&state.toasts[0]), t2);
    }
}

#[cfg(test)]
mod cycle_api_tests {
    use super::*;

    fn app_state_with_three_projects() -> (AppState, [ProjectId; 3]) {
        let (mut state, a) = AppState::seeded();
        let b = state.add_project("B".into());
        let c = state.add_project("C".into());
        (state, [a, b, c])
    }

    #[test]
    fn add_project_appends_to_the_end_of_the_mru() {
        let (state, [a, b, c]) = app_state_with_three_projects();
        assert_eq!(state.project_mru, vec![a, b, c]);
    }

    #[test]
    fn cycle_step_activates_target_without_reordering_mru() {
        let (mut state, [a, b, c]) = app_state_with_three_projects();
        let snapshot_before: Vec<_> = state.projects.iter().map(|p| p.id).collect();
        state.cycle_step(c);
        assert_eq!(state.active_project, Some(c));
        assert_eq!(
            state.projects.iter().map(|p| p.id).collect::<Vec<_>>(),
            snapshot_before,
            "cycle_step must NOT reorder AppState.projects"
        );
        let _ = (a, b);
    }

    #[test]
    fn cycle_step_falls_back_to_target_projects_first_terminal_when_current_terminal_not_in_target()
    {
        // Sanity check for the active_terminal fallback branch.
        let (mut state, [a, b, _c]) = app_state_with_three_projects();
        // With projects still terminal-less, cycling should just set
        // active_project = target and active_terminal = None (since target
        // has zero terminals, the "first terminal" of `b` is None).
        state.cycle_step(b);
        assert_eq!(state.active_project, Some(b));
        assert_eq!(state.active_terminal, None);
        let _ = a;
    }
}

#[cfg(test)]
mod dispatch_shortcut_tests {
    use super::*;
    use crate::state::project::TerminalSpec;
    use crate::state::shell_choice::ShellChoice;

    fn state_with_terminals(count: usize) -> (AppState, Vec<TerminalId>) {
        let (mut state, _pid) = AppState::seeded();
        let mut ids = Vec::with_capacity(count);
        for i in 0..count {
            let tid = TerminalId::new();
            let mut spec = TerminalSpec::plant_with_id(tid, ShellChoice::PowerShell5, None);
            spec.name = format!("terminal-{}", i);
            state.projects[0].terminals.push(spec);
            ids.push(tid);
        }
        (state, ids)
    }

    #[test]
    fn select_terminal_by_index_within_range_activates_that_terminal() {
        let (mut state, terms) = state_with_terminals(3);
        state.select_terminal_by_index(2);
        assert_eq!(state.active_terminal, Some(terms[1]));
    }

    #[test]
    fn select_terminal_by_index_out_of_range_is_noop() {
        let (mut state, _terms) = state_with_terminals(3);
        let before = state.active_terminal;
        state.select_terminal_by_index(5);
        assert_eq!(state.active_terminal, before);
    }

    #[test]
    fn select_terminal_by_index_9_with_5_terminals_is_noop_not_last() {
        // Windows Terminal maps Ctrl+9 to "last tab"; noriba explicitly does NOT.
        let (mut state, _terms) = state_with_terminals(5);
        let before = state.active_terminal;
        state.select_terminal_by_index(9);
        assert_eq!(state.active_terminal, before);
    }

    #[test]
    fn select_terminal_by_index_on_empty_project_is_noop() {
        let (mut state, _terms) = state_with_terminals(0);
        let before = state.active_terminal;
        state.select_terminal_by_index(1);
        assert_eq!(state.active_terminal, before);
    }

    #[test]
    fn focus_next_terminal_moves_to_next_wraps_at_end() {
        let (mut state, terms) = state_with_terminals(3);
        state.set_active_terminal(terms[0]);

        state.focus_terminal_in_active_project(TerminalCycleDir::Next);
        assert_eq!(state.active_terminal, Some(terms[1]));
        state.focus_terminal_in_active_project(TerminalCycleDir::Next);
        assert_eq!(state.active_terminal, Some(terms[2]));
        state.focus_terminal_in_active_project(TerminalCycleDir::Next);
        assert_eq!(state.active_terminal, Some(terms[0]), "wrap end→start");
    }

    #[test]
    fn focus_prev_terminal_moves_to_prev_wraps_at_start() {
        let (mut state, terms) = state_with_terminals(3);
        state.set_active_terminal(terms[0]);

        state.focus_terminal_in_active_project(TerminalCycleDir::Prev);
        assert_eq!(state.active_terminal, Some(terms[2]), "wrap start→end");
    }

    #[test]
    fn focus_next_terminal_with_one_terminal_is_noop() {
        let (mut state, terms) = state_with_terminals(1);
        state.set_active_terminal(terms[0]);

        state.focus_terminal_in_active_project(TerminalCycleDir::Next);
        assert_eq!(state.active_terminal, Some(terms[0]));
    }

    #[test]
    fn focus_next_terminal_on_empty_project_is_noop() {
        let (mut state, _terms) = state_with_terminals(0);
        let before = state.active_terminal;
        state.focus_terminal_in_active_project(TerminalCycleDir::Next);
        assert_eq!(state.active_terminal, before);
    }

    #[test]
    fn app_state_seeded_starts_with_no_last_spawned_shell() {
        let (state, _pid) = AppState::seeded();
        assert_eq!(state.last_spawned_shell, None);
    }
}

#[cfg(test)]
mod v0_4_6_tests {
    use super::*;

    #[test]
    fn default_app_state_has_empty_unread_failures() {
        let s = AppState::default();
        assert!(s.unread_failures.is_empty());
    }

    #[test]
    fn default_app_state_has_empty_completion_toasts() {
        let s = AppState::default();
        assert!(s.completion_toasts.is_empty());
    }
}

#[cfg(test)]
mod v0_4_7_window_state_tests {
    use super::*;
    use crate::state::window_state::WindowState;

    #[test]
    fn seeded_app_state_has_boot_window_state() {
        let (state, _pid) = AppState::seeded();
        assert_eq!(state.window_state, WindowState::boot());
    }
}
