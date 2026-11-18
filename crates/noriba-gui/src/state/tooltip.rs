//! Hover state of the rail / header tooltip (#238, spec §5.2).
//!
//! A tooltip shows after the pointer rests on a labelled widget for
//! `TOOLTIP_DELAY` (500 ms). Moving to a neighbouring target while one is
//! visible, or within `TOOLTIP_WARM` of one hiding, hands off at once so a
//! sweep along the rail reads as one tooltip rather than a stutter.
//! `dismiss` keeps the target on purpose: after a click the pointer is still
//! over the same widget, and forgetting it would make the next pointer move
//! show the tooltip again straight over the thing the user just pressed.
//! A click on the sidebar toggle swaps the one control in that slot (#238:
//! Collapse Sidebar becomes Expand Sidebar and back; the previews button keeps
//! its id), so while dismissed the other half of that pair at exactly the same
//! anchor takes over the dismissal instead of showing. Any other new target,
//! even a different rail tile at the same rect after a wheel notch, shows.
//!
//! Pure logic with explicit `Instant`s; `App` wiring lives elsewhere.

use std::time::{Duration, Instant};

use noriba_gallery::primitives::Rect;
use noriba_gallery::widgets::TooltipSide;

use crate::widget_id::WidgetId;

/// How long the pointer must rest on a target before its tooltip shows.
pub const TOOLTIP_DELAY: Duration = Duration::from_millis(500);
/// How soon after a tooltip hides a new target shows without the delay.
pub const TOOLTIP_WARM: Duration = Duration::from_millis(500);

/// The widget a tooltip describes, with everything needed to place it.
#[derive(Clone, Debug, PartialEq)]
pub struct TooltipTarget {
    pub id: WidgetId,
    pub anchor: Rect,
    pub side: TooltipSide,
    pub text: String,
}

/// Collapse and Expand Sidebar, either way round: one slot, one control.
fn is_sidebar_toggle_pair(a: &WidgetId, b: &WidgetId) -> bool {
    matches!(
        (a, b),
        (
            WidgetId::SidebarCollapseButton,
            WidgetId::SidebarExpandButton
        ) | (
            WidgetId::SidebarExpandButton,
            WidgetId::SidebarCollapseButton
        )
    )
}

/// #238: delay, warm hand-off and dismiss state of the rail and header tooltip.
#[derive(Clone, Debug, Default)]
pub struct TooltipState {
    target: Option<TooltipTarget>,
    show_at: Option<Instant>,
    hidden_at: Option<Instant>,
    suppressed: bool,
}

impl TooltipState {
    /// The pointer moved onto `target` (or off every target with `None`).
    /// Returns the instant a frame is needed at, if any. While dismissed, the
    /// Collapse / Expand Sidebar counterpart at the same anchor keeps the
    /// dismissal (#238: a click toggles the one control in that slot).
    pub fn hover(&mut self, target: Option<TooltipTarget>, now: Instant) -> Option<Instant> {
        let Some(target) = target else {
            if self.visible_at(now).is_some() {
                self.hidden_at = Some(now);
            }
            self.target = None;
            self.show_at = None;
            self.suppressed = false;
            return None;
        };
        if self.target.as_ref().is_some_and(|t| t.id == target.id) {
            return None;
        }
        if self.suppressed
            && self.target.as_ref().is_some_and(|t| {
                t.anchor == target.anchor && is_sidebar_toggle_pair(&t.id, &target.id)
            })
        {
            self.target = Some(target);
            return None;
        }
        let warm = self.visible_at(now).is_some()
            || self.hidden_at.is_some_and(|h| {
                now.checked_duration_since(h)
                    .is_some_and(|since| since < TOOLTIP_WARM)
            });
        let show_at = if warm { now } else { now + TOOLTIP_DELAY };
        self.target = Some(target);
        self.show_at = Some(show_at);
        self.suppressed = false;
        Some(show_at)
    }

    /// A click, scroll or key press: hide and stay hidden over this target.
    pub fn dismiss(&mut self, now: Instant) -> bool {
        let was_visible = self.visible_at(now).is_some();
        if was_visible {
            self.hidden_at = Some(now);
        }
        self.suppressed = true;
        was_visible
    }

    /// Focus loss, minimise, modal, resize: forget the target.
    pub fn clear(&mut self, now: Instant) -> bool {
        let was_visible = self.visible_at(now).is_some();
        if was_visible {
            self.hidden_at = Some(now);
        }
        self.target = None;
        self.show_at = None;
        self.suppressed = false;
        was_visible
    }

    /// The target to draw at `now`, if any.
    pub fn visible_at(&self, now: Instant) -> Option<&TooltipTarget> {
        let target = self.target.as_ref()?;
        let show_at = self.show_at?;
        (!self.suppressed && show_at <= now).then_some(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ids::ProjectId;

    fn target(id: WidgetId, text: &str) -> TooltipTarget {
        TooltipTarget {
            id,
            anchor: Rect::new(0.0, 0.0, 10.0, 10.0),
            side: TooltipSide::Right,
            text: text.to_string(),
        }
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn first_hover_waits_the_delay_before_showing() {
        let t0 = Instant::now();
        let mut s = TooltipState::default();
        s.hover(Some(target(WidgetId::NewProjectButton, "New")), t0);
        assert!(s.visible_at(t0 + ms(499)).is_none());
        assert!(s.visible_at(t0 + ms(500)).is_some());
    }

    #[test]
    fn first_hover_asks_for_a_frame_at_the_end_of_the_delay() {
        let t0 = Instant::now();
        let mut s = TooltipState::default();
        let at = s.hover(Some(target(WidgetId::NewProjectButton, "New")), t0);
        assert_eq!(at, Some(t0 + TOOLTIP_DELAY));
    }

    #[test]
    fn moving_to_another_target_while_visible_shows_it_at_once() {
        let t0 = Instant::now();
        let mut s = TooltipState::default();
        s.hover(Some(target(WidgetId::NewProjectButton, "New")), t0);
        let now = t0 + ms(800);
        let at = s.hover(
            Some(target(WidgetId::SidebarSettingsButton, "Settings")),
            now,
        );
        assert_eq!(at, Some(now));
        assert_eq!(s.visible_at(now).map(|t| t.text.as_str()), Some("Settings"));
    }

    #[test]
    fn moving_within_the_warm_window_after_hiding_shows_at_once() {
        let t0 = Instant::now();
        let mut s = TooltipState::default();
        s.hover(Some(target(WidgetId::NewProjectButton, "New")), t0);
        let hide = t0 + ms(600);
        s.hover(None, hide);
        let now = hide + ms(499);
        let at = s.hover(
            Some(target(WidgetId::SidebarSettingsButton, "Settings")),
            now,
        );
        assert_eq!(at, Some(now));
        assert!(s.visible_at(now).is_some());
    }

    #[test]
    fn moving_at_the_end_of_the_warm_window_waits_again() {
        let t0 = Instant::now();
        let mut s = TooltipState::default();
        s.hover(Some(target(WidgetId::NewProjectButton, "New")), t0);
        let hide = t0 + ms(600);
        s.hover(None, hide);
        let now = hide + TOOLTIP_WARM;
        let at = s.hover(
            Some(target(WidgetId::SidebarSettingsButton, "Settings")),
            now,
        );
        assert_eq!(at, Some(now + TOOLTIP_DELAY));
        assert!(s.visible_at(now).is_none());
    }

    #[test]
    fn dismiss_hides_and_the_same_target_stays_hidden() {
        let t0 = Instant::now();
        let mut s = TooltipState::default();
        let t = target(WidgetId::NewProjectButton, "New");
        s.hover(Some(t.clone()), t0);
        let now = t0 + ms(700);
        assert!(s.dismiss(now));
        assert!(s.visible_at(now).is_none());
        assert_eq!(s.hover(Some(t), now + ms(10)), None);
        assert!(s.visible_at(now + ms(2000)).is_none());
    }

    #[test]
    fn after_a_dismiss_the_expand_button_at_the_same_anchor_as_collapse_stays_hidden() {
        let t0 = Instant::now();
        let mut s = TooltipState::default();
        s.hover(
            Some(target(WidgetId::SidebarCollapseButton, "Collapse")),
            t0,
        );
        let now = t0 + ms(700);
        s.dismiss(now);
        let swapped = target(WidgetId::SidebarExpandButton, "Expand");
        assert_eq!(s.hover(Some(swapped), now + ms(10)), None);
        assert!(s.visible_at(now + ms(610)).is_none());
    }

    #[test]
    fn after_a_dismiss_the_expand_button_at_the_same_anchor_as_collapse_stays_hidden_both_ways() {
        let t0 = Instant::now();
        let mut s = TooltipState::default();
        s.hover(Some(target(WidgetId::SidebarExpandButton, "Expand")), t0);
        let now = t0 + ms(700);
        s.dismiss(now);
        let back = target(WidgetId::SidebarCollapseButton, "Collapse");
        assert_eq!(s.hover(Some(back), now + ms(10)), None);
        assert!(s.visible_at(now + ms(610)).is_none());
    }

    #[test]
    fn after_a_dismiss_a_different_project_tile_at_the_same_anchor_shows_after_the_delay() {
        let t0 = Instant::now();
        let mut s = TooltipState::default();
        let a = WidgetId::SidebarProject(ProjectId::new());
        let b = WidgetId::SidebarProject(ProjectId::new());
        s.hover(Some(target(a, "alpha")), t0);
        let dismissed = t0 + ms(700);
        s.dismiss(dismissed);
        let now = dismissed + TOOLTIP_WARM;
        let at = s.hover(Some(target(b, "beta")), now);
        assert_eq!(at, Some(now + TOOLTIP_DELAY));
        assert!(s.visible_at(now + ms(499)).is_none());
        assert_eq!(
            s.visible_at(now + ms(500)).map(|t| t.text.as_str()),
            Some("beta")
        );
    }

    #[test]
    fn after_a_dismiss_a_different_id_at_a_different_anchor_shows_after_the_delay() {
        let t0 = Instant::now();
        let mut s = TooltipState::default();
        s.hover(
            Some(target(WidgetId::SidebarCollapseButton, "Collapse")),
            t0,
        );
        let dismissed = t0 + ms(700);
        s.dismiss(dismissed);
        let mut other = target(WidgetId::SidebarSettingsButton, "Settings");
        other.anchor = Rect::new(20.0, 0.0, 10.0, 10.0);
        let now = dismissed + TOOLTIP_WARM;
        assert_eq!(s.hover(Some(other), now), Some(now + TOOLTIP_DELAY));
        assert!(s.visible_at(now + ms(499)).is_none());
        assert!(s.visible_at(now + ms(500)).is_some());
    }

    #[test]
    fn leaving_and_re_entering_a_swapped_anchor_after_a_dismiss_shows_again() {
        let t0 = Instant::now();
        let mut s = TooltipState::default();
        s.hover(
            Some(target(WidgetId::SidebarCollapseButton, "Collapse")),
            t0,
        );
        let dismissed = t0 + ms(700);
        s.dismiss(dismissed);
        s.hover(
            Some(target(WidgetId::SidebarExpandButton, "Expand")),
            dismissed + ms(10),
        );
        s.hover(None, dismissed + ms(20));
        let now = dismissed + TOOLTIP_WARM;
        let at = s.hover(Some(target(WidgetId::SidebarExpandButton, "Expand")), now);
        assert_eq!(at, Some(now + TOOLTIP_DELAY));
        assert!(s.visible_at(now + ms(500)).is_some());
    }

    #[test]
    fn dismiss_reports_false_when_nothing_was_visible() {
        let t0 = Instant::now();
        let mut s = TooltipState::default();
        s.hover(Some(target(WidgetId::NewProjectButton, "New")), t0);
        assert!(!s.dismiss(t0 + ms(100)));
    }

    #[test]
    fn leaving_and_re_entering_after_a_dismiss_waits_again_once_the_warm_window_is_over() {
        let t0 = Instant::now();
        let mut s = TooltipState::default();
        let t = target(WidgetId::NewProjectButton, "New");
        s.hover(Some(t.clone()), t0);
        let dismissed = t0 + ms(700);
        s.dismiss(dismissed);
        s.hover(None, dismissed + ms(10));
        let now = dismissed + TOOLTIP_WARM;
        let at = s.hover(Some(t), now);
        assert_eq!(at, Some(now + TOOLTIP_DELAY));
        assert!(s.visible_at(now).is_none());
    }

    #[test]
    fn leaving_and_re_entering_within_the_warm_window_after_a_dismiss_shows_at_once() {
        let t0 = Instant::now();
        let mut s = TooltipState::default();
        let t = target(WidgetId::NewProjectButton, "New");
        s.hover(Some(t.clone()), t0);
        let dismissed = t0 + ms(700);
        s.dismiss(dismissed);
        s.hover(None, dismissed + ms(10));
        let now = dismissed + ms(499);
        assert_eq!(s.hover(Some(t), now), Some(now));
        assert!(s.visible_at(now).is_some());
    }

    #[test]
    fn clear_forgets_the_target() {
        let t0 = Instant::now();
        let mut s = TooltipState::default();
        s.hover(Some(target(WidgetId::NewProjectButton, "New")), t0);
        let now = t0 + ms(700);
        assert!(s.clear(now));
        assert!(s.visible_at(now).is_none());
        assert!(!s.clear(now));
    }

    #[test]
    fn clear_forgets_a_dismissal_too() {
        let t0 = Instant::now();
        let mut s = TooltipState::default();
        let t = target(WidgetId::NewProjectButton, "New");
        s.hover(Some(t.clone()), t0);
        s.dismiss(t0 + ms(700));
        s.clear(t0 + ms(710));
        let now = t0 + ms(800);
        assert_eq!(s.hover(Some(t), now), Some(now));
        assert!(s.visible_at(now).is_some());
    }

    #[test]
    fn hovering_the_same_id_again_is_a_no_op() {
        let t0 = Instant::now();
        let mut s = TooltipState::default();
        let id = WidgetId::SidebarProject(ProjectId::new());
        s.hover(Some(target(id.clone(), "alpha")), t0);
        let mut moved = target(id, "beta");
        moved.anchor = Rect::new(5.0, 5.0, 10.0, 10.0);
        assert_eq!(s.hover(Some(moved), t0 + ms(300)), None);
        assert!(
            s.visible_at(t0 + ms(500))
                .is_some_and(|t| t.text == "alpha")
        );
    }

    #[test]
    fn sweeping_past_a_target_that_never_showed_waits_the_full_delay_on_the_next() {
        let t0 = Instant::now();
        let mut s = TooltipState::default();
        s.hover(Some(target(WidgetId::NewProjectButton, "New")), t0);
        let entered = t0 + ms(200);
        let at = s.hover(
            Some(target(WidgetId::SidebarSettingsButton, "Settings")),
            entered,
        );
        assert_eq!(at, Some(entered + TOOLTIP_DELAY));
        assert!(s.visible_at(entered + ms(499)).is_none());
        assert!(s.visible_at(entered + ms(500)).is_some());
    }
}
