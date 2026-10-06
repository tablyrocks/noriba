//! Per-terminal viewer state (spec §2.1, §3).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use noriba_config::workspace::{PersistedViewMode, PersistedViewer};

use crate::state::ids::TerminalId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewMode {
    #[default]
    Preview,
    Raw,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocStatus {
    Loading,
    Ready,
    NotFound,
    Deleted,
    TooLarge,
    Error(String),
}

#[derive(Debug, PartialEq, Eq)]
pub struct DocContent {
    pub html: String,
    pub raw: String,
}

#[derive(Debug, Clone)]
pub struct ViewerState {
    pub path: PathBuf,
    pub mode: ViewMode,
    pub scroll: f32,
    pub status: DocStatus,
    /// Last good content; kept while a reload fails (spec §3.3).
    pub content: Option<Arc<DocContent>>,
    /// Bumped whenever `content` changes; the platform pushes on change.
    pub version: u64,
    /// Bumped on every open; load results from an older generation are
    /// dropped (Review Focus 3).
    pub generation: u64,
    pub updated_at: Option<Instant>,
    /// 📄: opened while the terminal was in the background (spec §3.1).
    pub unseen_open: bool,
}

#[derive(Debug, Clone)]
pub struct ViewerHub {
    per_terminal: HashMap<TerminalId, ViewerState>,
    next_generation: u64,
    /// The page has keyboard focus (spec §4.4). Set by the platform.
    pub focused: bool,
    /// Mirrors `settings.viewer.width_ratio` for the layout.
    pub width_ratio: f32,
}

impl Default for ViewerHub {
    fn default() -> Self {
        Self {
            per_terminal: HashMap::new(),
            next_generation: 1,
            focused: false,
            width_ratio: 0.5,
        }
    }
}

/// Make a ratio read from a hand-edited file safe: a non-finite value
/// becomes `default`, anything else is clamped to `0.0..=1.0`
/// (`f32::clamp` keeps NaN, so it must be handled first).
pub fn sanitize_ratio(v: f32, default: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        default
    }
}

impl ViewerHub {
    pub fn open(&mut self, tid: TerminalId, path: PathBuf, active: bool) -> u64 {
        let generation = self.next_generation;
        self.next_generation += 1;
        self.per_terminal.insert(
            tid,
            ViewerState {
                path,
                mode: ViewMode::Preview,
                scroll: 0.0,
                status: DocStatus::Loading,
                content: None,
                version: 0,
                generation,
                updated_at: None,
                unseen_open: !active,
            },
        );
        generation
    }

    pub fn close(&mut self, tid: TerminalId) -> bool {
        let removed = self.per_terminal.remove(&tid).is_some();
        if removed {
            self.focused = false;
        }
        removed
    }

    pub fn forget(&mut self, tid: TerminalId) {
        self.per_terminal.remove(&tid);
    }

    pub fn get(&self, tid: TerminalId) -> Option<&ViewerState> {
        self.per_terminal.get(&tid)
    }

    pub fn get_mut(&mut self, tid: TerminalId) -> Option<&mut ViewerState> {
        self.per_terminal.get_mut(&tid)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&TerminalId, &ViewerState)> {
        self.per_terminal.iter()
    }

    pub fn mark_seen(&mut self, tid: TerminalId) {
        if let Some(s) = self.per_terminal.get_mut(&tid) {
            s.unseen_open = false;
        }
    }

    pub fn has_unseen(&self, tid: TerminalId) -> bool {
        self.per_terminal.get(&tid).is_some_and(|s| s.unseen_open)
    }

    pub fn restore(&mut self, tid: TerminalId, p: PersistedViewer) {
        self.open(tid, p.path, true);
        let s = self.per_terminal.get_mut(&tid).expect("just opened");
        s.mode = match p.mode {
            PersistedViewMode::Preview => ViewMode::Preview,
            PersistedViewMode::Raw => ViewMode::Raw,
        };
        s.scroll = sanitize_ratio(p.scroll, 0.0);
    }

    pub fn persisted(&self, tid: TerminalId) -> Option<PersistedViewer> {
        self.per_terminal.get(&tid).map(|s| PersistedViewer {
            path: s.path.clone(),
            mode: match s.mode {
                ViewMode::Preview => PersistedViewMode::Preview,
                ViewMode::Raw => PersistedViewMode::Raw,
            },
            scroll: s.scroll,
        })
    }
}
