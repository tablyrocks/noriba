//! #476: the reorder drag of a preview card. A press arms it, a move past
//! `DRAG_THRESHOLD_DIP` starts it, a release drops it through
//! `App::move_terminal`. Nothing saved changes before the drop.
//!
//! Unlike a rail tile (#239), a card is selected at the release, not at the
//! press: reordering must not switch the terminal the person is working in.

use std::time::{Duration, Instant};

use noriba_gallery::widgets::{PreviewDragView, PreviewRow};

use super::rail_drag::{AUTOSCROLL_EDGE_DIP, DRAG_THRESHOLD_DIP};
use crate::app::App;
use crate::app::frame_deadlines::DeadlineKind;
use crate::app::input::router::InputRouter;
use crate::dispatch::WidgetAction;
use crate::state::ids::{ProjectId, TerminalId};
use crate::widget_id::WidgetId;
use crate::widget_tree::WidgetNode;
use crate::widget_tree::node::{PreviewCardLayout, PreviewDragNode};

/// The carousel scrolls by whole cards, so a held drag steps at this pace.
pub(in crate::app) const PREVIEW_SCROLL_STEP: Duration = Duration::from_millis(400);

/// A wake-up this early still counts as on time: the frame it caused clears
/// the deadline, so waiting for the exact instant could miss the step.
const STEP_SLACK: Duration = Duration::from_millis(16);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edge {
    Left,
    Right,
}

/// A press on a preview card that may become a reorder drag.
pub(in crate::app) struct PreviewDrag {
    pid: ProjectId,
    tid: TerminalId,
    /// The press point in DIP.
    press: (f32, f32),
    /// The latest pointer x in DIP.
    pointer_x: f32,
    /// Press offset inside the card.
    grab_dx: f32,
    /// The pointer moved past `DRAG_THRESHOLD_DIP` at least once.
    started: bool,
    /// The edge the pointer is held at and when the next scroll step is due.
    edge: Option<(Edge, Instant)>,
}

/// The edge band `x` is in, if any. The bands reach outwards without limit
/// (over the nav buttons) and are split at the middle of a narrow viewport.
fn edge_at(x: f32, row: &PreviewRow) -> Option<Edge> {
    let (left, right) = (row.viewport.x, row.viewport.right());
    if x < left + row.viewport.width / 2.0 {
        (x < left + AUTOSCROLL_EDGE_DIP).then_some(Edge::Left)
    } else {
        (x > right - AUTOSCROLL_EDGE_DIP).then_some(Edge::Right)
    }
}

impl App {
    pub(in crate::app) fn is_preview_dragging(&self) -> bool {
        self.preview_drag.is_some()
    }

    /// The last frame's card row and its visible cards.
    fn last_preview_row(&self) -> Option<(&PreviewRow, &[PreviewCardLayout])> {
        self.last_tree.as_ref()?.nodes.iter().find_map(|n| match n {
            WidgetNode::PreviewCarousel { row, cards, .. } => Some((row, cards.as_slice())),
            _ => None,
        })
    }

    /// A single left press on `widget`: arms the drag when it is the card of
    /// a terminal of this PC. `false` leaves the press to the usual path.
    pub(in crate::app) fn preview_drag_press(&mut self, widget: &WidgetId, at: (f32, f32)) -> bool {
        let (WidgetId::PreviewCard(tid), Some(pid)) = (widget, self.state.active_project) else {
            return false;
        };
        if self.state.terminal_place(pid, *tid).is_none() {
            return false;
        }
        let grab_dx = self
            .last_preview_row()
            .and_then(|(_, cards)| cards.iter().find(|c| c.tid == *tid))
            .map_or(0.0, |c| at.0 - c.rect.x);
        self.preview_drag = Some(PreviewDrag {
            pid,
            tid: *tid,
            press: at,
            pointer_x: at.0,
            grab_dx,
            started: false,
            edge: None,
        });
        true
    }

    /// The dragged terminal's place among its project's terminals and their
    /// number. `None` when its cards are not the ones shown (any more).
    fn preview_drag_place(&self, drag: &PreviewDrag) -> Option<(usize, usize)> {
        if self.state.active_project != Some(drag.pid) || !self.state.active_previews_shown() {
            return None;
        }
        self.state.terminal_place(drag.pid, drag.tid)
    }

    /// Updates the pointer; returns true when the drag is (now) started.
    pub(in crate::app) fn preview_drag_move(&mut self, at: (f32, f32)) -> bool {
        let place = self
            .preview_drag
            .as_ref()
            .and_then(|d| self.preview_drag_place(d));
        let Some(drag) = self.preview_drag.as_mut() else {
            return false;
        };
        drag.pointer_x = at.0;
        if !drag.started {
            let (dx, dy) = (at.0 - drag.press.0, at.1 - drag.press.1);
            let far = dx.abs() >= DRAG_THRESHOLD_DIP || dy.abs() >= DRAG_THRESHOLD_DIP;
            // A terminal on its own has nowhere to go.
            drag.started = far && place.is_some_and(|(_, count)| count > 1);
        }
        let started = drag.started;
        self.step_preview_autoscroll(Instant::now());
        started
    }

    /// Scrolls one card when a started drag has been held at an edge for
    /// `PREVIEW_SCROLL_STEP` and there is a movable card to bring into view;
    /// arms the next step. Otherwise disarms.
    pub(in crate::app) fn step_preview_autoscroll(&mut self, now: Instant) {
        let plan = self
            .preview_drag
            .as_ref()
            .filter(|d| d.started && self.preview_drag_place(d).is_some())
            .and_then(|d| {
                let (row, _) = self.last_preview_row()?;
                let offset = self
                    .state
                    .preview_scroll_offset
                    .min(row.count.saturating_sub(row.visible));
                let edge = edge_at(d.pointer_x, row)?;
                let can = match edge {
                    Edge::Left => offset > 0,
                    Edge::Right => offset + row.visible < row.movable,
                };
                can.then_some((edge, offset, d.edge))
            });
        let Some((edge, offset, last)) = plan else {
            if let Some(drag) = self.preview_drag.as_mut() {
                drag.edge = None;
            }
            self.frame_deadlines.disarm(DeadlineKind::PreviewAutoScroll);
            return;
        };
        let due = match last {
            Some((e, due)) if e == edge && now + STEP_SLACK < due => due,
            Some((e, _)) if e == edge => {
                self.state.preview_scroll_offset = match edge {
                    Edge::Left => offset - 1,
                    Edge::Right => offset + 1,
                };
                // A scroll by time alone: the next frame may be a partial one
                // that would not redraw the carousel.
                self.frame_policy.note_external_change();
                now + PREVIEW_SCROLL_STEP
            }
            _ => now + PREVIEW_SCROLL_STEP,
        };
        if let Some(drag) = self.preview_drag.as_mut() {
            drag.edge = Some((edge, due));
        }
        self.arm_frame_deadline(DeadlineKind::PreviewAutoScroll, due);
    }

    /// Not started: the press was a click, so select the terminal. Started:
    /// move it to the drop slot. The drag is gone afterwards in both cases.
    pub(in crate::app) fn preview_drag_release(&mut self) {
        self.frame_deadlines.disarm(DeadlineKind::PreviewAutoScroll);
        let Some(drag) = self.preview_drag.take() else {
            return;
        };
        if self.preview_drag_place(&drag).is_none() {
            return;
        }
        if !drag.started {
            self.dispatch(WidgetAction::SelectTerminal(drag.tid));
        } else if let Some(to) = self.preview_drop_index(&drag) {
            self.move_terminal(drag.tid, to);
        }
    }

    /// Where the drop lands, as an index into the project's order without the
    /// dragged terminal. The slot is the last frame's; it is carried over by
    /// the neighbouring card's id, so a terminal opened or closed since then
    /// cannot skew it. `None` when the place is the card's own.
    fn preview_drop_index(&self, drag: &PreviewDrag) -> Option<usize> {
        let (row, cards) = self.last_preview_row()?;
        let others: Vec<TerminalId> = self
            .state
            .projects
            .iter()
            .find(|p| p.id == drag.pid)?
            .terminals
            .iter()
            .map(|t| t.id)
            .filter(|t| *t != drag.tid)
            .collect();
        let place = |tid: TerminalId| others.iter().position(|t| *t == tid);
        let slot = row.drop_slot(drag.pointer_x);
        let Some(shown) = slot.checked_sub(row.leftmost) else {
            // Only other PCs' cards are in view: after the last of this PC's.
            return Some(others.len());
        };
        match cards.get(shown).filter(|_| slot < row.movable) {
            Some(next) => place(next.tid),
            None => match shown.checked_sub(1).and_then(|i| cards.get(i)) {
                Some(prev) => place(prev.tid).map(|i| i + 1),
                None => Some(others.len()),
            },
        }
    }

    /// Drops the drag; a no-op without one. Only a started drag has a
    /// floating card to remove, so only it asks for a frame.
    pub(in crate::app) fn cancel_preview_drag(&mut self) {
        self.frame_deadlines.disarm(DeadlineKind::PreviewAutoScroll);
        if self.preview_drag.take().is_some_and(|d| d.started) {
            self.invalidate();
        }
    }

    /// What the current frame draws of the drag, `None` unless started and
    /// its card belongs to the shown carousel.
    pub(in crate::app) fn preview_drag_node(&self) -> Option<PreviewDragNode> {
        let drag = self.preview_drag.as_ref().filter(|d| d.started)?;
        let (source, _) = self.preview_drag_place(drag)?;
        Some(PreviewDragNode {
            view: PreviewDragView {
                source,
                pointer_x: drag.pointer_x,
                grab_dx: drag.grab_dx,
            },
            card: PreviewCardLayout::of_local(&self.state, drag.tid, Default::default())?,
        })
    }
}

impl InputRouter {
    /// Esc while a preview drag is started cancels it and goes no further.
    pub(super) fn cancel_preview_drag_on_esc(&mut self, app: &mut App, vk: u32) -> bool {
        if vk != 0x1B || !app.preview_drag.as_ref().is_some_and(|d| d.started) {
            return false;
        }
        app.cancel_preview_drag();
        true
    }
}
