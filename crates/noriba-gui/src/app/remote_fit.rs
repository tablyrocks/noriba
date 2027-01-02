//! Host PC side of fitting a remote terminal to the PC that is using it (#479).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::{App, DeadlineKind};
use crate::messaging::mirror_fits::{FIT_GRACE, FitSlot};
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::project::TerminalStatus;
use crate::widget_tree::{WidgetNode, WidgetTree};
use noriba_gallery::widgets::{LabelPart, StatusLabel, StatusTone};

/// A peer changes the wish in force on a terminal at most once in this interval.
pub(crate) const FIT_RESIZE_INTERVAL: Duration = Duration::from_millis(200);

/// Who operated a terminal last: its own PC, or the viewing PC of this peer instance.
pub(crate) enum Operator {
    Owner,
    Viewer([u8; 16]),
}

/// The wish in force on one terminal: what its operator's viewing PC can show.
#[derive(PartialEq, Eq)]
pub(super) struct Wish {
    size: (u16, u16),
    host: String,
}

/// A terminal a viewer has operated.
pub(super) struct Fitted {
    /// Outlives the connection of the viewer.
    pub(super) operator: Operator,
    wish: Option<Wish>,
    /// When `wish` last changed.
    changed: Option<Instant>,
    /// When a change that came too early is applied.
    held_until: Option<Instant>,
    /// The size before the wish: what comes back while no layout pass has run yet.
    unfitted: (u16, u16),
}

#[derive(Default)]
pub(super) struct RemoteFits {
    /// The grid of the main area as of the last layout pass (one per app).
    pub(super) layout: Option<(u16, u16)>,
    /// The slots last taken, each with the project whose host had it.
    pub(super) slots: Vec<(ProjectId, FitSlot)>,
    pub(super) terminals: HashMap<TerminalId, Fitted>,
}

impl RemoteFits {
    /// The terminal is closed: nothing is kept for it.
    pub(super) fn forget(&mut self, tid: TerminalId) {
        self.terminals.remove(&tid);
    }
}

impl App {
    /// Phase A, before `sync_remote_input`: take the fits and resize what changed.
    pub(crate) fn sync_remote_fit(&mut self, now: Instant) {
        let mut slots = Vec::new();
        for (&pid, host) in &self.messaging {
            // A fit of an ended credential epoch is not applied.
            let epoch = host.guard().live_epoch();
            let taken = host.take_remote_fits(now).into_iter();
            slots.extend(taken.filter(|s| s.epoch == epoch).map(|s| (pid, s)));
        }
        for (pid, slot) in &slots {
            if let Some(target) = slot.target.filter(|_| slot.operated)
                && let Some((tid, host_pid)) = self.fit_terminal(&target.terminal)
                && host_pid == *pid
            {
                self.set_operator(tid, slot.instance);
            }
        }
        self.remote_fits.slots = slots;
        let tids: Vec<TerminalId> = self.remote_fits.terminals.keys().copied().collect();
        for tid in tids {
            self.update_fit(tid, now);
        }
        self.arm_remote_fit_deadline();
    }

    /// An input of the viewing PC `instance` for `tid` is about to be applied: that PC operates it now.
    pub(super) fn note_viewer_operated(
        &mut self,
        tid: TerminalId,
        instance: [u8; 16],
        now: Instant,
    ) {
        self.set_operator(tid, instance);
        self.update_fit(tid, now);
        self.arm_remote_fit_deadline();
    }

    /// A person used the local terminal `tid` here: its own layout size is back at once. `true` when it was fitted.
    pub(in crate::app) fn take_back_size(&mut self, tid: TerminalId) -> bool {
        let shrunk = self.sized_for(tid).is_some();
        let Some(fitted) = self.remote_fits.terminals.get_mut(&tid) else {
            return false;
        };
        fitted.operator = Operator::Owner;
        // Giving a wish up here never waits for the interval; a held-back one keeps its time.
        if fitted.wish.is_some() {
            fitted.changed = None;
        }
        self.update_fit(tid, Instant::now());
        self.arm_remote_fit_deadline();
        shrunk
    }

    /// `take_back_size` for the active terminal.
    pub(in crate::app) fn take_back_active_size(&mut self) -> bool {
        let active = self.state.active_terminal;
        active.is_some_and(|tid| self.take_back_size(tid))
    }

    /// A person (never a CLI request, an exit or a fallback) made the active terminal active, or came back to the window.
    pub(in crate::app) fn note_user_selected(&mut self) {
        self.take_back_active_size();
        self.note_viewer_selected();
    }

    /// The size `tid` has now: `decide` of the layout and the wish in force.
    pub(super) fn fitted_size(&self, tid: TerminalId, layout: (u16, u16)) -> (u16, u16) {
        let wish = self.remote_fits.terminals.get(&tid);
        decide(layout, wish.and_then(|f| f.wish.as_ref()).map(|w| w.size))
    }

    /// The layout size, else the active session's, else 80 x 24.
    pub(super) fn spawn_grid_size(&self) -> (u16, u16) {
        self.remote_fits
            .layout
            .or_else(|| self.active_session().map(|s| (s.cols(), s.rows())))
            .unwrap_or((80, 24))
    }

    /// The viewing PC `tid` is sized for, while that makes it smaller than the layout.
    pub(crate) fn sized_for(&self, tid: TerminalId) -> Option<&str> {
        let fitted = self.remote_fits.terminals.get(&tid)?;
        let wish = fitted.wish.as_ref()?;
        let layout = self.remote_fits.layout.unwrap_or(fitted.unfitted);
        (decide(layout, Some(wish.size)) != layout).then_some(wish.host.as_str())
    }

    /// Test seam: `sized_for` for integration tests.
    #[doc(hidden)]
    pub fn test_sized_for(&self, tid: TerminalId) -> Option<&str> {
        self.sized_for(tid)
    }

    /// Test seam: whether a connected fit slot targeting `size` is currently held after `sync_remote_fit`.
    #[doc(hidden)]
    pub fn test_has_connected_fit_slot(&self, size: (u16, u16)) -> bool {
        self.remote_fits.slots.iter().any(|(_, s)| {
            s.lost_at.is_none() && s.target.is_some_and(|t| (t.cols, t.lines) == size)
        })
    }

    /// Test seam: set the layout grid and resize every project session to its fitted size.
    #[doc(hidden)]
    pub fn test_set_fit_layout(&mut self, layout: (u16, u16)) {
        self.remote_fits.layout = Some(layout);
        let tids: Vec<TerminalId> = self.sessions.keys().copied().collect();
        for tid in tids {
            let (cols, rows) = self.fitted_size(tid, layout);
            if let Some(session) = self.sessions.get_mut(&tid)
                && (session.cols(), session.rows()) != (cols, rows)
            {
                let _ = session.resize(cols, rows);
            }
        }
    }

    /// Test seam: `note_user_selected` for integration tests.
    #[doc(hidden)]
    pub fn test_note_user_selected(&mut self) {
        self.note_user_selected();
    }

    /// Ends the header status of the active terminal with the viewing PC it is sized for.
    /// Runs after `resize_all_project_sessions_to_layout`: `sized_for` compares with the layout of this frame.
    pub(super) fn mark_remote_fit(&self, tree: &mut WidgetTree) {
        for node in &mut tree.nodes {
            let WidgetNode::MainTerminalContainer {
                active_terminal,
                status_label,
                ..
            } = node
            else {
                continue;
            };
            let Some(host) = active_terminal.and_then(|tid| self.sized_for(tid)) else {
                continue;
            };
            let text = format!("Sized for {host}");
            match status_label {
                Some(label) => label.parts.push(LabelPart::Text(format!(" · {text}"))),
                None => *status_label = Some(StatusLabel::plain(text, StatusTone::Running)),
            }
        }
    }

    /// Resizes the terminals a viewer's wish holds, in every project: a new layout size caps them too.
    pub(super) fn resize_fitted_sessions(&mut self) {
        let fitted = self.remote_fits.terminals.iter();
        let tids: Vec<TerminalId> = fitted
            .filter(|(_, f)| f.wish.is_some())
            .map(|(&tid, _)| tid)
            .collect();
        for tid in tids {
            self.resize_to_fit(tid, None);
        }
    }

    /// The terminal with this wire id and the project of the host it shares its screen through.
    fn fit_terminal(&self, uuid: &[u8; 16]) -> Option<(TerminalId, ProjectId)> {
        self.messaging.iter().find_map(|(&pid, host)| {
            host.joined()
                .find(|(t, info)| info.share_screen && t.into_uuid().as_bytes() == uuid)
                .map(|(tid, _)| (tid, pid))
        })
    }

    fn set_operator(&mut self, tid: TerminalId, instance: [u8; 16]) {
        let Some(session) = self.sessions.get(&tid) else {
            return;
        };
        let unfitted = (session.cols(), session.rows());
        let fitted = self.remote_fits.terminals.entry(tid).or_insert(Fitted {
            operator: Operator::Owner,
            wish: None,
            changed: None,
            held_until: None,
            unfitted,
        });
        fitted.operator = Operator::Viewer(instance);
    }

    /// Puts the wish that should be in force on `tid` into force, unless a peer changed it too recently.
    fn update_fit(&mut self, tid: TerminalId, now: Instant) {
        let alive = self.sessions.contains_key(&tid)
            && self
                .state
                .find_terminal(tid)
                .is_some_and(|t| t.status == TerminalStatus::Alive);
        let shared = self.fit_terminal(tid.into_uuid().as_bytes());
        let Some(fitted) = self.remote_fits.terminals.get_mut(&tid) else {
            return;
        };
        let wish = match (&fitted.operator, shared) {
            (Operator::Viewer(instance), Some((_, pid))) if alive => self
                .remote_fits
                .slots
                .iter()
                .filter(|(p, s)| *p == pid && s.instance == *instance)
                .filter(|(_, s)| {
                    s.lost_at
                        .is_none_or(|at| now.saturating_duration_since(at) < FIT_GRACE)
                })
                .find_map(|(_, s)| {
                    let target = s.target?;
                    (target.terminal == *tid.into_uuid().as_bytes()).then(|| Wish {
                        size: (target.cols, target.lines),
                        host: s.host.clone(),
                    })
                }),
            _ => None,
        };
        fitted.held_until = None;
        if wish != fitted.wish {
            // Giving the size back because sharing, the join or the program ended never waits.
            let early = fitted
                .changed
                .map(|at| at + FIT_RESIZE_INTERVAL)
                .filter(|&at| now < at && alive && shared.is_some());
            if early.is_some() {
                fitted.held_until = early;
            } else {
                let previous = std::mem::replace(&mut fitted.wish, wish);
                fitted.changed = Some(now);
                // Phase A: the next frame draws the new grid in full. (The layout pass needs neither.)
                if self.resize_to_fit(tid, previous.map(|w| w.host)) {
                    self.frame_policy.note_external_change();
                    if self.state.active_terminal == Some(tid) {
                        self.invalidate();
                    }
                }
            }
        }
        // An exited (or closed) terminal is forgotten once it has its size back.
        if !alive {
            self.remote_fits.forget(tid);
        }
    }

    /// Gives `tid` the size it has now; `previous` names the viewing PC whose wish just ended, for the log.
    /// Whether the size changed.
    fn resize_to_fit(&mut self, tid: TerminalId, previous: Option<String>) -> bool {
        let Some(fitted) = self.remote_fits.terminals.get(&tid) else {
            return false;
        };
        let layout = self.remote_fits.layout.unwrap_or(fitted.unfitted);
        let (cols, rows) = self.fitted_size(tid, layout);
        let Some(session) = self.sessions.get(&tid) else {
            return false;
        };
        if (session.cols(), session.rows()) == (cols, rows) {
            return false;
        }
        if let Some(session) = self.sessions.get_mut(&tid)
            && let Err(err) = session.resize(cols, rows)
        {
            tracing::warn!(?err, ?tid, "failed to resize session for a viewer");
            return false;
        }
        // Host and short id only: no screen content.
        let host = self.sized_for(tid).map(str::to_owned).or(previous);
        let id = tid.into_uuid().simple().to_string();
        tracing::info!(host = ?host, terminal = %&id[..8], cols, rows, "remote fit");
        true
    }

    /// The earliest of a held-back resize, the end of a lost viewer's grace and this PC's own waiting fit.
    pub(super) fn arm_remote_fit_deadline(&mut self) {
        let held = self.remote_fits.terminals.values();
        let lost = self.remote_fits.slots.iter();
        let next = held
            .filter_map(|f| f.held_until)
            .chain(
                lost.filter(|(_, s)| s.target.is_some())
                    .filter_map(|(_, s)| s.lost_at.map(|at| at + FIT_GRACE)),
            )
            .chain(self.viewer_fit.due())
            .min();
        self.frame_deadlines.disarm(DeadlineKind::RemoteFit);
        // Ask for this deadline itself, not the earliest: while the window is hidden a past
        // deadline of another kind stays armed (only Phase B clears it), and asking for that one
        // redraws at once on macOS, so Phase A would spin until this deadline is gone.
        if let Some(at) = next
            && self
                .frame_deadlines
                .arm(DeadlineKind::RemoteFit, at, Instant::now())
                .is_some()
        {
            self.window().request_frame_at(at);
        }
    }
}

/// The smallest grid a viewer's wish can shrink a terminal to, as (columns, rows).
pub(crate) const MIN_FIT: (u16, u16) = (40, 10);

/// The size of a terminal whose layout is `layout` while `wish` is in force (`None`: nobody's).
pub(crate) fn decide(layout: (u16, u16), wish: Option<(u16, u16)>) -> (u16, u16) {
    // Never above the layout, which wins when it is itself below the minimum.
    let axis = |layout: u16, wish: u16, min: u16| wish.max(min).min(layout);
    match wish {
        None => layout,
        Some((cols, rows)) => (
            axis(layout.0, cols, MIN_FIT.0),
            axis(layout.1, rows, MIN_FIT.1),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decide_keeps_the_wish_within_the_layout_and_the_minimum() {
        assert_eq!(decide((400, 100), None), (400, 100));
        assert_eq!(decide((400, 100), Some((160, 45))), (160, 45));
        assert_eq!(decide((160, 45), Some((400, 100))), (160, 45)); // never larger
        assert_eq!(decide((400, 40), Some((160, 60))), (160, 40)); // each axis on its own
        assert_eq!(decide((400, 100), Some((5, 2))), (40, 10));
        assert_eq!(decide((400, 100), Some((0, 0))), (40, 10));
        assert_eq!(decide((30, 8), Some((5, 2))), (30, 8)); // the layout is below the minimum
    }
}
