//! Ctrl+Shift+↑/↓ project cycle state and advance/commit logic.
//! Moved out of `router.rs` under the ~1,000-line guideline (#77, #108).

use crate::app::App;
use crate::shortcut::ShortcutScheme;
use crate::state::ids::ProjectId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CycleDirection {
    Prev,
    Next,
}

/// In-progress Ctrl+Shift+↑/↓ project cycle. Created on the first press
/// and dropped once committed (Ctrl release, Task 17) or superseded by a
/// modal-opening shortcut (spec §3.4), or committed when the macOS window
/// loses focus, since the Command release never arrives (#15), or when the
/// Windows window loses activation, since the Ctrl release never arrives
/// (#352).
pub(super) struct ProjectCycle {
    /// Display order (`App::project_cycle_order`) captured at cycle start
    /// and frozen for its duration, so successive presses index into a
    /// stable list. Frozen unless the display order changes mid-cycle
    /// (a move, create or delete bumps `display_order_rev`, #239, #97),
    /// which restarts the cycle.
    snapshot: Vec<ProjectId>,
    /// `AppState::display_order_rev` when this cycle was created; a
    /// differing value means `snapshot` is stale.
    rev: u64,
    /// Index into `snapshot` of the project the cycle is currently
    /// previewing. Advances by +/-1 with wraparound per press.
    current: usize,
}

impl ProjectCycle {
    /// Advance the in-progress project cycle by one step, starting a new
    /// one anchored on the currently active project if none is in
    /// progress yet. No-ops when fewer than 2 projects exist (nothing to
    /// cycle to).
    pub(super) fn step(state: &mut Option<Self>, app: &mut App, dir: CycleDirection) {
        // A display order change (move, create or delete, #97) since the cycle
        // started makes the snapshot stale: commit it
        // (as a primary-modifier release would) and start a new one below.
        if state
            .as_ref()
            .is_some_and(|c| c.rev != app.state().display_order_rev)
        {
            *state = None;
            app.commit_cycle_mru();
        }
        let cycle = state.get_or_insert_with(|| {
            let snapshot = app.project_cycle_order();
            let active = app.state().active_project;
            let current = active
                .and_then(|pid| snapshot.iter().position(|p| *p == pid))
                .unwrap_or(0);
            ProjectCycle {
                snapshot,
                rev: app.state().display_order_rev,
                current,
            }
        });
        let n = cycle.snapshot.len();
        if n < 2 {
            return;
        }
        cycle.current = match dir {
            CycleDirection::Next => (cycle.current + 1) % n,
            CycleDirection::Prev => (cycle.current + n - 1) % n,
        };
        let pid = cycle.snapshot[cycle.current];
        app.cycle_step(pid);
    }

    /// Key release: releasing the scheme's primary modifier (Windows Ctrl,
    /// Mac Command — reported as `ShortcutScheme::primary_release_vk`)
    /// commits an in-progress project cycle's MRU reorder.
    pub(super) fn on_key_up(
        state: &mut Option<Self>,
        app: &mut App,
        scheme: ShortcutScheme,
        vk: u32,
    ) {
        if scheme.is_primary_release(vk) && state.take().is_some() {
            app.commit_cycle_mru();
            app.invalidate();
        }
    }

    /// The window lost focus (#15): the primary modifier's release will
    /// not reach noriba, so an in-progress cycle is committed now.
    pub(super) fn on_focus_lost(state: &mut Option<Self>, app: &mut App) {
        if state.take().is_some() {
            app.commit_cycle_mru();
            app.invalidate();
        }
    }
}
