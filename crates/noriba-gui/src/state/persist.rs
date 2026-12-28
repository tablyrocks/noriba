//! Workspace persistence adapter (spec §5). Bridges `AppState` (runtime UI
//! state) and `WorkspaceState` (serialized schema), plus a background save
//! thread that debounces mutations at 500ms.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use noriba_config::settings::SettingsState;
use noriba_config::settings_io;
use noriba_config::workspace::{
    CURRENT_WORKSPACE_SCHEMA_VERSION, PersistedFront, PersistedProject, PersistedShellChoice,
    PersistedTerminalSpec, WorkspaceState,
};
use noriba_config::workspace_io::{self, WorkspacePath};
use serde::Serialize;

use crate::browser::pane::PaneFront;
use crate::cwd_sync::is_pathlike_title;
use crate::state::app_state::AppState;
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::persist_passcode::{passcode_from_persisted, passcode_to_persisted};
use crate::state::project::{HiddenRows, Project, TerminalSpec, TerminalStatus};
use crate::state::shell_choice::ShellChoice;
use crate::state::window_state::WindowState;
use crate::widget_id::NewTerminalShell;
use crate::widget_id::WidgetId;

// ─── AppState → WorkspaceState ──────────────────────────────────────────

pub fn snapshot(state: &AppState) -> WorkspaceState {
    WorkspaceState {
        schema_version: CURRENT_WORKSPACE_SCHEMA_VERSION,
        sidebar_width: state.sidebar_width,
        sidebar_collapsed: state.sidebar_collapsed,
        active_project: state.active_project.map(|p| p.into_uuid()),
        // A remote id is made up per run and means nothing after a restart.
        active_terminal: state
            .active_terminal
            .filter(|t| !state.is_remote(*t))
            .map(|t| t.into_uuid()),
        projects: state
            .projects
            .iter()
            .map(|p| persisted_project(p, state))
            .collect(),
    }
}

fn persisted_project(p: &Project, state: &AppState) -> PersistedProject {
    let (passcode, passcode_in_store) = passcode_to_persisted(&p.passcode);
    PersistedProject {
        id: p.id.into_uuid(),
        name: p.name.clone(),
        is_default: p.is_default,
        passcode,
        passcode_in_store,
        previews_hidden: p.previews_hidden.is_some(),
        terminals: p
            .terminals
            .iter()
            .map(|t| persisted_terminal(t, state))
            .collect(),
    }
}

fn persisted_terminal(t: &TerminalSpec, state: &AppState) -> PersistedTerminalSpec {
    PersistedTerminalSpec {
        id: t.id.into_uuid(),
        name: t.name.clone(),
        cwd: t.cwd.clone(),
        shell: persisted_shell(&t.shell),
        viewer: state.viewer.persisted(t.id),
        messaging: t.messaging.clone(),
        browser: state.browser.persisted(t.id),
        front: if state.effective_front(t.id) == Some(PaneFront::Web) {
            PersistedFront::Web
        } else {
            PersistedFront::File
        },
    }
}

fn persisted_shell(s: &ShellChoice) -> PersistedShellChoice {
    match s {
        ShellChoice::PowerShell5 => PersistedShellChoice::PowerShell5,
        ShellChoice::PowerShell7 => PersistedShellChoice::PowerShell7,
        // Field rename: gui-side `distribution` ↔ config-side `distro`.
        ShellChoice::Wsl { distribution } => PersistedShellChoice::Wsl {
            distro: distribution.clone(),
        },
        ShellChoice::LoginShell => PersistedShellChoice::LoginShell,
    }
}

// ─── WorkspaceState → AppState ──────────────────────────────────────────

impl AppState {
    pub fn from_workspace(ws: &WorkspaceState) -> Self {
        let projects: Vec<Project> = ws.projects.iter().map(project_from_persisted).collect();
        let mut state = Self {
            projects,
            active_project: ws.active_project.map(ProjectId::from_uuid),
            active_terminal: ws.active_terminal.map(TerminalId::from_uuid),
            sidebar_width: restored_sidebar_width(ws.sidebar_width),
            sidebar_collapsed: ws.sidebar_collapsed,
            project_mru: Vec::new(),
            last_active_terminal: HashMap::new(),
            sidebar_reveal_pending: true,
            rail_scroll_y: 0.0,
            panel_scroll_y: 0.0,
            preview_scroll_offset: 0, // ensure_preview_visible derives this from active_terminal
            preview_visible_count: 0, // build_widget_tree refreshes this on frame 1
            hover_widget: None,
            tooltip: Default::default(), // #238: runtime-only, never persisted
            focused_widget: WidgetId::MainTerminal, // spec §5.4 fixed on restore
            modal_stack: Vec::new(),
            modal_presentation: Default::default(),
            focus_before_modal: Vec::new(),
            last_spawned_shell: None, // Task 18: will be populated from settings.toml
            shell_availability: Default::default(),
            unread_bells: HashSet::new(),
            unread_failures: HashMap::new(),
            attention: HashMap::new(), // v0.4.23: runtime-only, never persisted
            active_notice: None,
            window_state: WindowState::boot(),
            viewer: Default::default(),
            lists: Default::default(),
            pins: Default::default(),
            browser: Default::default(),
            pane_front: HashMap::new(),
            remote: Default::default(), // #87: runtime-only, never persisted
            remote_input: None,
            next_reply_seq: 0,
            display_order_rev: 0, // #239: runtime-only, never persisted
        };
        // #87: a remote active terminal is saved as `None`; select the
        // active project's first local terminal instead of nothing.
        if state.active_terminal.is_none() {
            state.active_terminal = state
                .active_project
                .and_then(|pid| state.projects.iter().find(|p| p.id == pid))
                .and_then(|p| p.terminals.first())
                .map(|t| t.id);
        }
        for t in ws.projects.iter().flat_map(|p| &p.terminals) {
            if let Some(v) = &t.viewer {
                state.viewer.restore(TerminalId::from_uuid(t.id), v.clone());
            }
            // A stored URL that no longer parses is dropped; the terminal
            // (and its file, if any) restores normally.
            if let Some(b) = &t.browser
                && state.browser.restore(TerminalId::from_uuid(t.id), b)
                && t.front == PersistedFront::Web
            {
                state.set_front(TerminalId::from_uuid(t.id), PaneFront::Web);
            }
        }
        state.seed_project_mru();
        // The restored active terminal is the last one seen in its project.
        if let Some(tid) = state.active_terminal
            && let Some(pid) = state.find_project_of(tid)
        {
            state.last_active_terminal.insert(pid, tid);
        }
        state
    }
}

/// A `sidebar_width` read from disk, kept within the splitter's drag range
/// (v0.5.1; 256.. since v0.5.16, so an older file can hold 200..256, a
/// hand-edited one anything).
/// A non-finite value would break the layout, so it falls back to the
/// default width.
fn restored_sidebar_width(width: f32) -> f32 {
    if width.is_finite() {
        width.clamp(AppState::SIDEBAR_MIN_PX, AppState::SIDEBAR_MAX_PX)
    } else {
        AppState::SIDEBAR_INITIAL_PX
    }
}

fn project_from_persisted(p: &PersistedProject) -> Project {
    let terminals: Vec<TerminalSpec> = p.terminals.iter().map(terminal_from_persisted).collect();
    // Remote rows are not known yet, so the hide is keyed by the local ones.
    let previews_hidden = p.previews_hidden.then(|| {
        let ids: Vec<TerminalId> = terminals.iter().map(|t| t.id).collect();
        HiddenRows::of(&ids)
    });
    Project {
        id: ProjectId::from_uuid(p.id),
        name: p.name.clone(),
        is_default: p.is_default,
        passcode: passcode_from_persisted(p.passcode.as_deref(), p.passcode_in_store),
        previews_hidden,
        terminals,
    }
}

fn terminal_from_persisted(t: &PersistedTerminalSpec) -> TerminalSpec {
    let mut spec = TerminalSpec {
        home: None,
        id: TerminalId::from_uuid(t.id),
        name: t.name.clone(),
        cwd: t.cwd.clone(),
        shell: shell_from_persisted(&t.shell),
        status: TerminalStatus::Alive,
        messaging: t.messaging.clone(),
    };
    // Repair legacy/empty or path-like persisted names (e.g. a v0.4.2 workspace.toml
    // entry written before the plant-on-spawn path or pathlike title filter landed)
    // so an empty or exe-path name never leaks into the UI on restore.
    if spec.name.is_empty() || is_pathlike_title(&spec.name) {
        spec.name = spec.display_name();
    }
    spec
}

fn shell_from_persisted(s: &PersistedShellChoice) -> ShellChoice {
    (match s {
        PersistedShellChoice::PowerShell5 => ShellChoice::PowerShell5,
        PersistedShellChoice::PowerShell7 => ShellChoice::PowerShell7,
        // Field rename: config-side `distro` ↔ gui-side `distribution`.
        PersistedShellChoice::Wsl { distro } => ShellChoice::Wsl {
            distribution: distro.clone(),
        },
        PersistedShellChoice::LoginShell => ShellChoice::LoginShell,
    })
    .or_platform_default()
}

// ─── SettingsState ↔ last_spawned_shell ──────────────────────────────────

pub(crate) fn persisted_to_new_terminal_shell(p: &PersistedShellChoice) -> NewTerminalShell {
    match p {
        PersistedShellChoice::PowerShell5 => NewTerminalShell::Ps5,
        PersistedShellChoice::PowerShell7 => NewTerminalShell::Ps7,
        PersistedShellChoice::Wsl { .. } => NewTerminalShell::Wsl,
        PersistedShellChoice::LoginShell => NewTerminalShell::LoginShell,
    }
}

pub(crate) fn new_terminal_shell_to_persisted(shell: NewTerminalShell) -> PersistedShellChoice {
    match shell {
        NewTerminalShell::Ps5 => PersistedShellChoice::PowerShell5,
        NewTerminalShell::Ps7 => PersistedShellChoice::PowerShell7,
        NewTerminalShell::Wsl => PersistedShellChoice::Wsl { distro: None },
        NewTerminalShell::LoginShell => PersistedShellChoice::LoginShell,
    }
}

/// `settings.last_spawned_shell` → picker preselection, dropping a shell
/// this OS cannot run (the picker then uses its own default focus).
pub(crate) fn restore_last_spawned_shell(
    p: Option<&PersistedShellChoice>,
) -> Option<NewTerminalShell> {
    let shell = persisted_to_new_terminal_shell(p?);
    if ShellChoice::from_new_shell(shell).is_available() {
        Some(shell)
    } else {
        tracing::warn!(
            ?shell,
            "last_spawned_shell is not available on this platform; ignoring"
        );
        None
    }
}

// ─── Persistable: abstracts the atomic-write function per state type ─────

pub trait Persistable: Serialize + Clone + Send + PartialEq + 'static {
    /// Human-readable name used in save-thread naming and log messages.
    const LABEL: &'static str;

    fn save_atomic(path: &Path, state: &Self) -> io::Result<()>;
}

impl Persistable for WorkspaceState {
    const LABEL: &'static str = "workspace";

    fn save_atomic(path: &Path, state: &Self) -> io::Result<()> {
        workspace_io::save_atomic(
            &WorkspacePath {
                file: path.to_path_buf(),
            },
            state,
        )
    }
}

impl Persistable for SettingsState {
    const LABEL: &'static str = "settings";

    fn save_atomic(path: &Path, state: &Self) -> io::Result<()> {
        settings_io::save_atomic(path, state)
    }
}

// ─── SaveHandle: background debounced save thread ────────────────────────

enum SaveMsg<T> {
    Dirty(T),
    Flush(mpsc::Sender<()>),
    Shutdown,
}

pub struct SaveHandle<T: Persistable> {
    tx: mpsc::Sender<SaveMsg<T>>,
    thread: Option<JoinHandle<()>>,
}

impl<T: Persistable> SaveHandle<T> {
    pub fn spawn(path: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name(format!("noriba-{}-save", T::LABEL))
            .spawn(move || run_save_loop(rx, path))
            .expect("save thread spawn");
        Self {
            tx,
            thread: Some(thread),
        }
    }

    pub fn mark_dirty(&self, snapshot: T) {
        // Ignore send errors: the save thread being gone means shutdown is
        // already underway; another mark_dirty is a no-op in that state.
        let _ = self.tx.send(SaveMsg::Dirty(snapshot));
    }

    /// Issue one synchronous save: cancels any pending debounced timer,
    /// sends a Flush message, and blocks until the background thread
    /// acknowledges completion. Idempotent on clean state (no-op).
    pub fn flush_sync(&self) {
        let (ack_tx, ack_rx) = mpsc::channel();
        if self.tx.send(SaveMsg::Flush(ack_tx)).is_err() {
            // Background thread has exited; nothing to do.
            return;
        }
        let _ = ack_rx.recv();
    }

    /// Consume the handle: send Flush (sync ack, 500ms deadline) then
    /// Shutdown, join the thread. Called from WM_CLOSE (Task 6).
    pub fn flush_and_join(mut self) {
        let (ack_tx, ack_rx) = mpsc::channel();
        if self.tx.send(SaveMsg::Flush(ack_tx)).is_ok() {
            let _ = ack_rx.recv_timeout(Duration::from_millis(500));
        }
        let _ = self.tx.send(SaveMsg::Shutdown);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run_save_loop<T: Persistable>(rx: mpsc::Receiver<SaveMsg<T>>, path: PathBuf) {
    let debounce = Duration::from_millis(500);
    let idle = Duration::from_secs(3600);
    let mut latest: Option<T> = None;
    let mut last_dirty_at: Option<Instant> = None;

    loop {
        let timeout = match last_dirty_at {
            Some(t) => (t + debounce).saturating_duration_since(Instant::now()),
            None => idle,
        };
        match rx.recv_timeout(timeout) {
            Ok(SaveMsg::Dirty(snap)) => {
                latest = Some(snap);
                last_dirty_at = Some(Instant::now());
            }
            Ok(SaveMsg::Flush(ack)) => {
                if let Some(s) = latest.take()
                    && let Err(e) = T::save_atomic(&path, &s)
                {
                    tracing::warn!(error = %e, "{} save failed during flush", T::LABEL);
                    // Do not restore latest — flush's job is best-effort;
                    // dropping the pending snapshot is acceptable on shutdown.
                }
                last_dirty_at = None;
                let _ = ack.send(());
            }
            Ok(SaveMsg::Shutdown) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Some(s) = latest.take()
                    && let Err(e) = T::save_atomic(&path, &s)
                {
                    tracing::warn!(error = %e, "{} save failed; will retry in 500ms", T::LABEL);
                    // Preserve the snapshot for the next timeout to retry, and
                    // re-arm the debounce so the retry waits another 500ms
                    // instead of spinning on an immediately-elapsed deadline.
                    latest = Some(s);
                    last_dirty_at = Some(Instant::now());
                    continue;
                }
                last_dirty_at = None;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::app_state::AppState;
    use crate::state::ids::TerminalId;
    use crate::state::project::{TerminalSpec, TerminalStatus};
    use crate::state::shell_choice::ShellChoice;
    use noriba_config::workspace::CURRENT_WORKSPACE_SCHEMA_VERSION;
    use std::time::Duration;
    use tempfile::TempDir;

    fn seeded_with_one_wsl() -> AppState {
        let (mut state, pid) = AppState::seeded();
        let tid = TerminalId::new();
        let spec = TerminalSpec {
            home: None,
            id: tid,
            shell: ShellChoice::Wsl {
                distribution: Some("Ubuntu".into()),
            },
            name: "wsl".into(),
            cwd: None,
            status: TerminalStatus::Alive,
            messaging: None,
        };
        state
            .projects
            .iter_mut()
            .find(|p| p.id == pid)
            .unwrap()
            .terminals
            .push(spec);
        state.active_terminal = Some(tid);
        state
    }

    #[test]
    fn snapshot_captures_persisted_fields() {
        let state = seeded_with_one_wsl();
        let ws = snapshot(&state);
        assert_eq!(ws.schema_version, CURRENT_WORKSPACE_SCHEMA_VERSION);
        assert_eq!(ws.sidebar_width, AppState::SIDEBAR_INITIAL_PX);
        assert_eq!(ws.projects.len(), 1);
        assert_eq!(ws.projects[0].name, "General");
        assert!(ws.projects[0].is_default);
        assert_eq!(ws.projects[0].terminals.len(), 1);
        assert_eq!(ws.projects[0].terminals[0].name, "wsl");
        assert_eq!(ws.projects[0].terminals[0].cwd, None);
        assert!(matches!(
            ws.projects[0].terminals[0].shell,
            noriba_config::workspace::PersistedShellChoice::Wsl { distro: Some(ref d) } if d == "Ubuntu"
        ));
    }

    #[test]
    fn a_hidden_project_saves_previews_hidden_true() {
        let (mut state, pid) = AppState::seeded();
        for _ in 0..2 {
            let mut spec = seeded_with_one_wsl().projects.remove(0).terminals.remove(0);
            spec.id = TerminalId::new();
            state
                .projects
                .iter_mut()
                .find(|p| p.id == pid)
                .unwrap()
                .terminals
                .push(spec);
        }
        assert!(!snapshot(&state).projects[0].previews_hidden);
        assert!(state.toggle_previews_hidden(pid));
        assert!(snapshot(&state).projects[0].previews_hidden);
    }

    #[test]
    fn a_saved_hide_restores_over_the_local_terminals() {
        let (mut state, pid) = AppState::seeded();
        for _ in 0..2 {
            let mut spec = seeded_with_one_wsl().projects.remove(0).terminals.remove(0);
            spec.id = TerminalId::new();
            state
                .projects
                .iter_mut()
                .find(|p| p.id == pid)
                .unwrap()
                .terminals
                .push(spec);
        }
        state.toggle_previews_hidden(pid);
        let restored = AppState::from_workspace(&snapshot(&state));
        let ids: Vec<TerminalId> = restored.projects[0]
            .terminals
            .iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(
            restored.projects[0].previews_hidden,
            Some(HiddenRows::of(&ids))
        );
        assert!(!restored.previews_shown(pid));
    }

    #[test]
    fn from_workspace_seeds_the_mru_with_the_active_project_first() {
        let (mut state, general) = AppState::seeded();
        let b = state.add_project("b".into());
        let c = state.add_project("c".into());
        state.active_project = Some(c);
        let round = AppState::from_workspace(&snapshot(&state));
        assert_eq!(round.project_mru, vec![c, general, b]);
        assert_eq!(
            round.projects.iter().map(|p| p.id).collect::<Vec<_>>(),
            vec![general, b, c],
            "the display order is the saved order"
        );
        assert!(round.sidebar_reveal_pending);
    }

    #[test]
    fn snapshot_then_from_workspace_round_trips() {
        let orig = seeded_with_one_wsl();
        let ws = snapshot(&orig);
        let round = AppState::from_workspace(&ws);
        assert_eq!(round.projects.len(), orig.projects.len());
        assert_eq!(round.sidebar_width, orig.sidebar_width);
        assert_eq!(round.active_project, orig.active_project);
        assert_eq!(round.active_terminal, orig.active_terminal);
        // Ephemeral / derived fields reset to defaults on restore
        assert_eq!(round.preview_scroll_offset, 0);
        assert_eq!(round.preview_visible_count, 0);
        assert!(round.hover_widget.is_none());
    }

    #[test]
    fn a_reordered_rail_survives_snapshot_and_restore() {
        let (mut orig, a) = AppState::seeded();
        let b = orig.add_project("b".into());
        let c = orig.add_project("c".into());
        assert!(orig.move_project(c, 0));
        let ws = snapshot(&orig);
        let round = AppState::from_workspace(&ws);
        let ids: Vec<_> = round.projects.iter().map(|p| p.id).collect();
        assert_eq!(ids, vec![c, a, b]);
        let names: Vec<_> = round.projects.iter().map(|p| p.name.clone()).collect();
        let want: Vec<_> = orig.projects.iter().map(|p| p.name.clone()).collect();
        assert_eq!(names, want);
    }

    #[test]
    fn sidebar_collapsed_survives_a_workspace_file_round_trip() {
        let (mut state, _) = AppState::seeded();
        state.sidebar_collapsed = true;
        state.sidebar_width = 333.0;
        let dir = TempDir::new().unwrap();
        let path = noriba_config::workspace_io::WorkspacePath {
            file: dir.path().join("workspace.toml"),
        };
        noriba_config::workspace_io::save_atomic(&path, &snapshot(&state)).unwrap();
        let loaded = noriba_config::workspace_io::load(&path).expect("the saved workspace loads");
        let restored = AppState::from_workspace(&loaded);
        assert!(restored.sidebar_collapsed);
        assert_eq!(restored.sidebar_width, 333.0, "collapsing keeps the width");
    }

    #[test]
    fn restored_sidebar_width_is_clamped_and_non_finite_falls_back() {
        let (state, _) = AppState::seeded();
        let restore = |w: f32| {
            let mut ws = snapshot(&state);
            ws.sidebar_width = w;
            AppState::from_workspace(&ws).sidebar_width
        };
        assert_eq!(restore(100.0), AppState::SIDEBAR_MIN_PX);
        assert_eq!(restore(200.0), 256.0, "a v0.5.0 minimum-width sidebar");
        assert_eq!(restore(9999.0), AppState::SIDEBAR_MAX_PX);
        assert_eq!(restore(300.0), 300.0);
        assert_eq!(restore(f32::NAN), AppState::SIDEBAR_INITIAL_PX);
        assert_eq!(restore(f32::INFINITY), AppState::SIDEBAR_INITIAL_PX);
        assert_eq!(restore(f32::NEG_INFINITY), AppState::SIDEBAR_INITIAL_PX);
    }

    #[test]
    fn messaging_join_survives_snapshot_and_restore() {
        let (mut state, _) = AppState::seeded();
        let tid = TerminalId::new();
        let mut spec = TerminalSpec::plant_with_id(tid, ShellChoice::PowerShell7, None);
        spec.messaging = Some(noriba_config::workspace::PersistedMessagingJoin {
            role: "worker".into(),
            desc: Some("CI worker".into()),
            auto_enter: true,
            raw: false,
            share_screen: true,
        });
        state.projects[0].terminals.push(spec);
        let ws = snapshot(&state);
        assert_eq!(
            ws.projects[0].terminals[0].messaging.as_ref().unwrap().role,
            "worker"
        );
        let restored = AppState::from_workspace(&ws);
        let restored_join = restored.projects[0].terminals[0]
            .messaging
            .as_ref()
            .unwrap();
        assert_eq!(restored_join.role, "worker");
        assert_eq!(restored_join.desc.as_deref(), Some("CI worker"));
        assert!(restored_join.auto_enter);
        assert!(!restored_join.raw);
        assert!(restored_join.share_screen);
    }

    #[test]
    fn an_old_width_of_216_is_raised_to_256() {
        let (state, _) = AppState::seeded();
        let mut ws = snapshot(&state);
        ws.sidebar_width = 216.0;
        assert_eq!(AppState::from_workspace(&ws).sidebar_width, 256.0);
    }

    #[test]
    fn sidebar_width_limits_are_the_gallery_ones() {
        assert_eq!(
            AppState::SIDEBAR_MIN_PX,
            noriba_gallery::widgets::Sidebar::MIN_WIDTH_PX
        );
        assert_eq!(
            AppState::SIDEBAR_MAX_PX,
            noriba_gallery::widgets::Sidebar::MAX_WIDTH_PX
        );
    }

    /// QA PERSIST-001: two projects with two terminals each (names, cwds
    /// incl. a space / `%` / Japanese, a non-first active terminal) survive
    /// a real workspace file round trip (`save_atomic` -> `load` ->
    /// `from_workspace`).
    #[test]
    fn two_projects_with_terminals_survive_a_workspace_file_round_trip() {
        let shell = ShellChoice::platform_default();
        let cwds = [
            "/work/alpha",
            "/work/my project 100%/日本語 dir",
            "/work/beta",
            "/work/gamma",
        ];
        let names = ["alpha", "renamed terminal", "beta", "gamma"];
        let (mut state, general) = AppState::seeded();
        let second = state.add_project("Second".into());
        let mut ids = Vec::new();
        for (i, (name, cwd)) in names.iter().zip(cwds).enumerate() {
            let id = TerminalId::new();
            ids.push(id);
            let pid = if i < 2 { general } else { second };
            state
                .projects
                .iter_mut()
                .find(|p| p.id == pid)
                .unwrap()
                .terminals
                .push(TerminalSpec {
                    home: None,
                    id,
                    shell: shell.clone(),
                    name: (*name).to_string(),
                    cwd: Some(std::path::PathBuf::from(cwd)),
                    status: TerminalStatus::Alive,
                    messaging: None,
                });
        }
        // A non-first terminal of the non-first project is active.
        state.active_project = Some(second);
        state.active_terminal = Some(ids[3]);

        let dir = TempDir::new().unwrap();
        let path = noriba_config::workspace_io::WorkspacePath {
            file: dir.path().join("workspace.toml"),
        };
        noriba_config::workspace_io::save_atomic(&path, &snapshot(&state)).unwrap();
        let loaded = noriba_config::workspace_io::load(&path).expect("the saved workspace loads");
        let restored = AppState::from_workspace(&loaded);

        assert_eq!(restored.projects.len(), 2);
        assert_eq!(restored.active_project, Some(second));
        assert_eq!(restored.active_terminal, Some(ids[3]));
        for (orig, back) in state.projects.iter().zip(&restored.projects) {
            assert_eq!(orig.id, back.id);
            assert_eq!(orig.name, back.name);
            assert_eq!(orig.terminals.len(), 2);
            assert_eq!(back.terminals.len(), 2);
            for (a, b) in orig.terminals.iter().zip(&back.terminals) {
                assert_eq!(a.id, b.id);
                assert_eq!(a.name, b.name);
                assert_eq!(a.cwd, b.cwd);
                assert_eq!(persisted_shell(&a.shell), persisted_shell(&b.shell));
            }
        }
    }

    #[test]
    fn save_thread_writes_after_debounce() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("workspace.toml");
        let handle = SaveHandle::<WorkspaceState>::spawn(path.clone());
        handle.mark_dirty(snapshot(&seeded_with_one_wsl()));
        // 500ms debounce + generous slack for CI
        std::thread::sleep(Duration::from_millis(900));
        assert!(path.exists(), "workspace.toml should have been written");
        handle.flush_and_join();
    }

    #[test]
    fn coalesces_burst_of_marks() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("workspace.toml");
        let handle = SaveHandle::<WorkspaceState>::spawn(path.clone());
        // 20 marks in rapid succession → still only 1 write after the last one
        // stops resetting the debounce timer.
        for _ in 0..20 {
            handle.mark_dirty(snapshot(&seeded_with_one_wsl()));
            std::thread::sleep(Duration::from_millis(20)); // < 500ms debounce
        }
        std::thread::sleep(Duration::from_millis(900));
        let mtime_1 = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::thread::sleep(Duration::from_millis(200));
        let mtime_2 = std::fs::metadata(&path).unwrap().modified().unwrap();
        // File written once, mtime stable across a second look after the burst.
        assert_eq!(mtime_1, mtime_2);
        handle.flush_and_join();
    }

    #[test]
    fn flush_and_join_writes_pending_snapshot_synchronously() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("workspace.toml");
        let handle = SaveHandle::<WorkspaceState>::spawn(path.clone());
        handle.mark_dirty(snapshot(&seeded_with_one_wsl()));
        // Do NOT sleep: flush_and_join must persist the pending snapshot before
        // returning, even though the debounce timer has not fired.
        handle.flush_and_join();
        assert!(
            path.exists(),
            "flush_and_join should have written before returning"
        );
    }

    #[test]
    fn save_thread_retries_on_failure_and_backs_off() {
        let dir = TempDir::new().unwrap();
        // `save_atomic` calls `create_dir_all(parent)`. Making the parent
        // component an existing regular file (not a directory) reliably
        // fails `create_dir_all` on both Windows and POSIX, unlike a
        // reserved-device-name trick (`NUL`, etc.) whose behavior varies
        // across shells/filesystem layers.
        let blocker = dir.path().join("blocker_is_a_file");
        std::fs::write(&blocker, b"not a directory").unwrap();
        let path = blocker.join("workspace.toml");

        let handle = SaveHandle::<WorkspaceState>::spawn(path.clone());
        handle.mark_dirty(snapshot(&seeded_with_one_wsl()));

        // Wait through >2 debounce/retry cycles at 500ms each. Before the
        // fix, a save failure left `last_dirty_at` unchanged, so the next
        // `recv_timeout` deadline was already in the past and the loop spun
        // continuously instead of waiting; this sleep does not itself prove
        // that didn't happen, but the bounded `flush_and_join` below does:
        // a spinning loop still stops promptly on `Shutdown`, and a stuck
        // loop should time out this test.
        std::thread::sleep(Duration::from_millis(1200));

        let start = std::time::Instant::now();
        handle.flush_and_join();
        let shutdown_dur = start.elapsed();
        assert!(
            shutdown_dur < Duration::from_millis(700),
            "flush_and_join took {:?}, expected < 700ms",
            shutdown_dur,
        );

        // The parent was never a valid directory, so the write never landed.
        assert!(!path.exists());
    }

    #[test]
    fn flush_sync_on_clean_state_is_noop() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("workspace.toml");
        let handle = SaveHandle::<WorkspaceState>::spawn(path);
        // Must not panic, must not error; idempotent on clean state.
        handle.flush_sync();
        handle.flush_and_join();
    }

    #[test]
    fn flush_sync_after_mark_dirty_writes_file() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("workspace.toml");
        let handle = SaveHandle::<WorkspaceState>::spawn(path.clone());
        handle.mark_dirty(snapshot(&seeded_with_one_wsl()));
        // flush_sync must persist the pending snapshot before returning,
        // without waiting for the 500ms debounce timer.
        handle.flush_sync();
        assert!(path.exists(), "flush_sync must have written the file");
        handle.flush_and_join();
    }

    #[test]
    fn settings_save_thread_writes_after_debounce() {
        use noriba_config::settings::{
            CURRENT_SETTINGS_SCHEMA_VERSION, DragDropSettings, SettingsState, WindowGeometry,
            WindowShowState,
        };
        use noriba_config::settings_io;

        let dir = TempDir::new().unwrap();
        let path = dir.path().join("settings.toml");
        let handle = SaveHandle::<SettingsState>::spawn(path.clone());

        let state = SettingsState {
            schema_version: CURRENT_SETTINGS_SCHEMA_VERSION,
            window: Some(WindowGeometry {
                normal_x: 10,
                normal_y: 20,
                normal_width: 640,
                normal_height: 480,
                show_state: WindowShowState::Normal,
            }),
            drag_drop: DragDropSettings::default(),
            last_spawned_shell: None,
            terminal: Default::default(),
            shell_integration: Default::default(),
            notification: Default::default(),
            power: Default::default(),
            crash_diagnostics: Default::default(),
            keyboard: Default::default(),
            clipboard: Default::default(),
            viewer: Default::default(),
            appearance: Default::default(),
            sidebar: Default::default(),
            browser: Default::default(),
            network: Default::default(),
        };
        handle.mark_dirty(state.clone());

        // Wait past the 500ms debounce with slack.
        std::thread::sleep(Duration::from_millis(800));

        let loaded = settings_io::load(&path).expect("state persisted");
        assert_eq!(loaded, state);

        handle.flush_and_join();
    }

    #[test]
    fn settings_and_workspace_saves_are_independent() {
        use noriba_config::settings::{
            CURRENT_SETTINGS_SCHEMA_VERSION, DragDropSettings, SettingsState,
        };
        use noriba_config::settings_io;

        let dir = TempDir::new().unwrap();

        // Point the workspace save at a read-only parent to force write failure.
        // On Windows the simplest reproducible failure is to point at a path whose
        // parent does not exist AND cannot be created (nested under a file). We use
        // a name whose first component is a file so `create_dir_all` fails.
        let file_as_parent = dir.path().join("blocking-file");
        std::fs::write(&file_as_parent, b"x").unwrap();
        let ws_path = file_as_parent.join("workspace.toml");
        let ws_handle = SaveHandle::<WorkspaceState>::spawn(ws_path);

        // Settings save has a real writable path.
        let s_path = dir.path().join("settings.toml");
        let s_handle = SaveHandle::<SettingsState>::spawn(s_path.clone());

        // `WorkspaceState` has no `Default` impl; reuse the same seeded
        // snapshot helper the other workspace tests in this file use.
        ws_handle.mark_dirty(snapshot(&seeded_with_one_wsl()));
        let state = SettingsState {
            schema_version: CURRENT_SETTINGS_SCHEMA_VERSION,
            window: None,
            drag_drop: DragDropSettings::default(),
            last_spawned_shell: None,
            terminal: Default::default(),
            shell_integration: Default::default(),
            notification: Default::default(),
            power: Default::default(),
            crash_diagnostics: Default::default(),
            keyboard: Default::default(),
            clipboard: Default::default(),
            viewer: Default::default(),
            appearance: Default::default(),
            sidebar: Default::default(),
            browser: Default::default(),
            network: Default::default(),
        };
        s_handle.mark_dirty(state.clone());

        std::thread::sleep(Duration::from_millis(800));

        // Settings still wrote successfully despite workspace failing.
        let loaded = settings_io::load(&s_path).expect("settings persisted");
        assert_eq!(loaded, state);

        s_handle.flush_and_join();
        ws_handle.flush_and_join();
    }

    /// Review Focus #2: a workspace.toml written on another OS.
    #[cfg(target_os = "windows")]
    #[test]
    fn persisted_login_shell_restores_as_platform_default_on_windows() {
        assert!(matches!(
            shell_from_persisted(&PersistedShellChoice::LoginShell),
            ShellChoice::PowerShell5
        ));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn restore_last_spawned_shell_drops_unavailable_shell() {
        assert_eq!(
            restore_last_spawned_shell(Some(&PersistedShellChoice::LoginShell)),
            None
        );
        assert_eq!(
            restore_last_spawned_shell(Some(&PersistedShellChoice::PowerShell7)),
            Some(NewTerminalShell::Ps7)
        );
        assert_eq!(restore_last_spawned_shell(None), None);
    }

    /// A `last_spawned_shell` written by Windows is dropped on macOS
    /// (the picker then uses its own default focus).
    #[cfg(target_os = "macos")]
    #[test]
    fn restore_last_spawned_shell_drops_windows_shells_on_macos() {
        for windows_shell in [
            PersistedShellChoice::PowerShell5,
            PersistedShellChoice::PowerShell7,
            PersistedShellChoice::Wsl { distro: None },
        ] {
            assert_eq!(restore_last_spawned_shell(Some(&windows_shell)), None);
        }
        assert_eq!(
            restore_last_spawned_shell(Some(&PersistedShellChoice::LoginShell)),
            Some(NewTerminalShell::LoginShell)
        );
        assert_eq!(restore_last_spawned_shell(None), None);
    }
}
