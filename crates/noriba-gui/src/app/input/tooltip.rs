//! #238: `App` side of the rail / header tooltip: which hovered widget has
//! one, arming the delay deadline, and the paths that hide it again. The
//! timing itself lives in `state::tooltip::TooltipState`.

use std::time::Instant;

use noriba_gallery::widgets::{ProjectRail, TooltipSide};

use crate::shortcut::ShortcutScheme;
use crate::state::pins::PinHub;
use crate::state::tooltip::TooltipTarget;
use crate::widget_id::WidgetId;
use crate::widget_tree::WidgetNode;
use crate::widget_tree::draw::{new_terminal_label, previews_label};

use super::super::peer_links::{attention_count, attention_tooltip_note};
use super::super::{App, DeadlineKind};

impl App {
    /// #298: the active terminal's list, only while its `rev` still matches.
    fn active_list_with_rev(&self, rev: u64) -> Option<&crate::state::list::TerminalList> {
        let tid = self.state.active_terminal?;
        self.state.lists.get(tid).filter(|l| l.rev == rev)
    }

    /// #238: the tooltip target for a hovered widget, if it has one. The
    /// anchor is read from the hit map of the frame the pointer was
    /// hit-tested against.
    fn tooltip_target(&self, id: &WidgetId) -> Option<TooltipTarget> {
        let anchor = self.hits.rect_of(id)?;
        let (text, side) = match id {
            WidgetId::SidebarProject(pid) => {
                let project = self.state.projects.iter().find(|p| p.id == *pid)?;
                // #375: the name stays first; a project with PCs that cannot connect adds why to look.
                let note = attention_tooltip_note(attention_count(&self.peer_links_of(*pid)));
                let text = match note {
                    Some(note) => format!("{} · {note}", project.name),
                    None => project.name.clone(),
                };
                (text, TooltipSide::Right)
            }
            WidgetId::NewProjectButton => (
                ProjectRail::NEW_PROJECT_LABEL.to_string(),
                TooltipSide::Right,
            ),
            WidgetId::SidebarSettingsButton => {
                (ProjectRail::SETTINGS_LABEL.to_string(), TooltipSide::Right)
            }
            WidgetId::SidebarExpandButton => {
                (ProjectRail::EXPAND_LABEL.to_string(), TooltipSide::Right)
            }
            WidgetId::SidebarCollapseButton => {
                (ProjectRail::COLLAPSE_LABEL.to_string(), TooltipSide::Right)
            }
            WidgetId::NewTerminalButton => (
                new_terminal_label(ShortcutScheme::current()).to_string(),
                TooltipSide::Below,
            ),
            WidgetId::MainTerminalPreviews => {
                let button = self
                    .last_tree
                    .as_ref()?
                    .nodes
                    .iter()
                    .find_map(|n| match n {
                        WidgetNode::MainTerminalContainer {
                            previews_button, ..
                        } => Some(*previews_button),
                        _ => None,
                    })?;
                (previews_label(button).to_string(), TooltipSide::Below)
            }
            // #446 prototype: the whole text of a pin.
            WidgetId::SidebarListRow(rev, index) if PinHub::is_pin_rev(*rev) => (
                self.state.pins.open_at(*rev, *index)?.text.clone(),
                TooltipSide::Right,
            ),
            WidgetId::SidebarListInsert(rev, _) if PinHub::is_pin_rev(*rev) => {
                ("Mark done".to_string(), TooltipSide::Right)
            }
            WidgetId::SidebarListClose(rev) if PinHub::is_pin_rev(*rev) => {
                ("Fold pins".to_string(), TooltipSide::Right)
            }
            WidgetId::SidebarPinsButton => {
                let label = ProjectRail::PINS_LABEL;
                let text = format!("{label}: {}", self.state.pins.open().count());
                (text, TooltipSide::Right)
            }
            // #298: the full label only; a row's target (a path or a URL) is
            // never shown (invariants §18 "No Leaks").
            WidgetId::SidebarListRow(rev, index) => {
                let list = self.active_list_with_rev(*rev)?;
                (
                    list.rows.get(usize::from(*index))?.label.clone(),
                    TooltipSide::Right,
                )
            }
            WidgetId::SidebarListInsert(rev, _) => {
                self.active_list_with_rev(*rev)?;
                (
                    noriba_gallery::widgets::SidebarListPane::INSERT_LABEL.to_string(),
                    TooltipSide::Right,
                )
            }
            WidgetId::SidebarListClose(rev) => {
                self.active_list_with_rev(*rev)?;
                (
                    noriba_gallery::widgets::SidebarListPane::CLOSE_LABEL.to_string(),
                    TooltipSide::Right,
                )
            }
            _ => return None,
        };
        Some(TooltipTarget {
            id: id.clone(),
            anchor,
            side,
            text,
        })
    }

    /// #238: the pointer now rests on `next`. No target is ever recorded in
    /// an unfocused window (Windows delivers hover to inactive windows) or
    /// under a modal, nor while a rail tile is dragged (#239). Every path that
    /// hides a visible tooltip asks for a full frame, or a macOS partial frame
    /// would leave a ghost box.
    pub(crate) fn sync_tooltip_hover(&mut self, next: &Option<WidgetId>, now: Instant) {
        let target = if !self.state.window_state.focused
            || !self.state.modal_stack.is_empty()
            || self.is_rail_dragging()
        {
            None
        } else {
            next.as_ref().and_then(|id| self.tooltip_target(id))
        };
        let was_visible = self.state.tooltip.visible_at(now).is_some();
        // No target left: nothing is pending any more.
        if target.is_none() {
            self.frame_deadlines.disarm(DeadlineKind::Tooltip);
        }
        match self.state.tooltip.hover(target, now) {
            Some(at) if at <= now => self.invalidate(),
            Some(at) => {
                // `FrameDeadlines::arm` keeps the earlier deadline of a kind,
                // so a previous target's pending deadline is dropped first;
                // the new target's delay starts from this hover, not the old.
                self.frame_deadlines.disarm(DeadlineKind::Tooltip);
                self.arm_frame_deadline(DeadlineKind::Tooltip, at);
            }
            None => {}
        }
        if was_visible && self.state.tooltip.visible_at(now).is_none() {
            self.invalidate();
        }
    }

    /// #238: a click, scroll or key press hides the tooltip; the target is
    /// kept so the next pointer move does not show it again.
    pub(crate) fn dismiss_tooltip(&mut self) {
        self.frame_deadlines.disarm(DeadlineKind::Tooltip);
        if self.state.tooltip.dismiss(Instant::now()) {
            self.invalidate();
        }
    }

    /// #238: focus loss, minimise, modal, resize: forget the target.
    pub(crate) fn clear_tooltip(&mut self) {
        self.frame_deadlines.disarm(DeadlineKind::Tooltip);
        if self.state.tooltip.clear(Instant::now()) {
            self.invalidate();
        }
    }
}
