//! Top-level UI + session-routing state (spec §5.1). Owned by `App`
//! alongside the `HashMap<TerminalId, Session>` of live sessions — this
//! struct itself carries no `Session`/PTY handles, only the ids and UI
//! bookkeeping needed to route input and lay out the widget tree.

use std::collections::HashSet;

use crate::state::ids::{ProjectId, TerminalId};
use crate::state::modal::Modal;
use crate::state::project::Project;
use crate::widget_id::WidgetId;

pub struct AppState {
    pub projects: Vec<Project>,
    pub active_project: Option<ProjectId>,
    pub active_terminal: Option<TerminalId>,
    pub sidebar_width: f32,
    pub expanded_projects: HashSet<ProjectId>,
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
    /// Focus saved on each `modal_stack` push, restored (in LIFO order)
    /// on pop, so closing a modal returns focus to whatever widget had
    /// it beforehand rather than resetting to a fixed default.
    pub focus_before_modal: Vec<WidgetId>,
}

impl AppState {
    /// Splitter drag lower clamp (spec §4.4). Below this the sidebar's
    /// project list becomes unreadably narrow.
    pub const SIDEBAR_MIN_PX: f32 = 200.0;
    /// Splitter drag upper clamp (spec §4.4). Above this the sidebar
    /// starts crowding out the main terminal.
    pub const SIDEBAR_MAX_PX: f32 = 500.0;
    /// Sidebar width at startup (spec §4.4), matching
    /// `noriba_gallery::widgets::Sidebar::DEFAULT_WIDTH_PX`.
    pub const SIDEBAR_INITIAL_PX: f32 = 288.0;

    /// Build the initial state: a single default ("General") project,
    /// no terminals yet, nothing active. The caller (`App::new`) inserts
    /// the freshly spawned terminal into the returned project id and
    /// then sets `active_terminal` itself — `seeded` deliberately leaves
    /// it `None` so that invariant is visible to callers/tests rather
    /// than silently assumed here.
    pub fn seeded() -> (Self, ProjectId) {
        let project = Project::default_seed();
        let pid = project.id;
        let mut expanded_projects = HashSet::new();
        expanded_projects.insert(pid);
        let state = Self {
            projects: vec![project],
            active_project: Some(pid),
            active_terminal: None,
            sidebar_width: Self::SIDEBAR_INITIAL_PX,
            expanded_projects,
            preview_scroll_offset: 0,
            preview_visible_count: 0,
            hover_widget: None,
            focused_widget: WidgetId::MainTerminal,
            modal_stack: Vec::new(),
            focus_before_modal: Vec::new(),
        };
        (state, pid)
    }

    /// Which project owns `tid`, if any.
    pub fn find_project_of(&self, tid: TerminalId) -> Option<ProjectId> {
        self.projects
            .iter()
            .find(|p| p.terminals.iter().any(|t| t.id == tid))
            .map(|p| p.id)
    }

    /// MRU-reorder: move the project with `pid` to index 0. A no-op if
    /// it's already there or not found.
    pub fn move_project_to_front(&mut self, pid: ProjectId) {
        if let Some(idx) = self.projects.iter().position(|p| p.id == pid)
            && idx != 0
        {
            let project = self.projects.remove(idx);
            self.projects.insert(0, project);
        }
    }

    /// Make `tid` the active terminal, and keep `active_project` in sync
    /// with whichever project owns it (spec §5.2). MRUs the owning
    /// project to sidebar index 0 and asks the preview carousel to keep
    /// `tid` in view. A no-op on `tid` not belonging to any project
    /// (leaves both ids unchanged) — callers only ever pass a live
    /// terminal id.
    pub fn set_active_terminal(&mut self, tid: TerminalId) {
        let Some(pid) = self.find_project_of(tid) else {
            return;
        };
        self.active_project = Some(pid);
        self.active_terminal = Some(tid);
        self.move_project_to_front(pid);
        self.ensure_preview_visible(tid);
    }

    /// Make `pid` the active project, MRU-ing it to sidebar index 0.
    /// Leaves `active_terminal` alone when it still belongs to `pid`;
    /// otherwise clears it to `None` rather than guessing which of
    /// `pid`'s terminals (if any) should take over — an explicit
    /// `set_active_terminal` call picks the next one.
    pub fn set_active_project(&mut self, pid: ProjectId) {
        self.move_project_to_front(pid);
        self.active_project = Some(pid);
        let terminal_still_owned = self
            .active_terminal
            .is_some_and(|tid| self.find_project_of(tid) == Some(pid));
        if !terminal_still_owned {
            self.active_terminal = None;
        }
    }

    /// Flip `pid`'s membership in `expanded_projects` — collapses it if
    /// currently expanded, expands it otherwise. The default project is
    /// not special-cased: it toggles and MRUs identically to any other
    /// (spec §1.3).
    pub fn toggle_expanded(&mut self, pid: ProjectId) {
        if self.expanded_projects.contains(&pid) {
            self.expanded_projects.remove(&pid);
        } else {
            self.expanded_projects.insert(pid);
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
        let Some(pid) = self.find_project_of(tid) else {
            return;
        };
        let Some(project) = self.projects.iter().find(|p| p.id == pid) else {
            return;
        };
        let Some(index) = project.terminals.iter().position(|t| t.id == tid) else {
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

    /// Remove `tid` from its owning project and hand back the terminal
    /// that should become active in its place: the right neighbour
    /// first, falling back to the left neighbour, then `None` when the
    /// closed terminal was the project's last one. Only updates
    /// `active_terminal` when `tid` *was* the active terminal (spec
    /// §5.5) — closing a background terminal must not steal focus away
    /// from whatever the user is currently looking at.
    pub fn close_terminal(&mut self, tid: TerminalId) -> Option<TerminalId> {
        let pid = self.find_project_of(tid)?;
        let project = self.projects.iter_mut().find(|p| p.id == pid)?;
        let idx = project.terminals.iter().position(|t| t.id == tid)?;
        project.terminals.remove(idx);
        let new_active = if idx < project.terminals.len() {
            Some(project.terminals[idx].id)
        } else if idx > 0 {
            Some(project.terminals[idx - 1].id)
        } else {
            None
        };
        if self.active_terminal == Some(tid) {
            self.active_terminal = new_active;
        }
        new_active
    }
}
