//! One terminal row of the sidebar panel (v0.5.16 `SidebarPanel`)
//! (spec §3.2 #5). Idle is chrome-free; Hover washes mint; Active is
//! the sky-tinted selected row from spec §6.5.
//!
//! `Radius::Sm` (16px) rather than `Radius::Full`: at 34px tall a full
//! pill would read as a button, and this is a list row.

use crate::primitives::{
    FocusRing, InteractionState, Rect, RoundedRect, StrokeSpec, Text, TextAlign, TruncateMode,
    hit_test_rounded_rect,
};
use crate::text_layout::{ELLIPSIS, TextMeasure};
use crate::tokens::{Palette, Radius, Rgb, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::status_badges::{
    BADGE_SIZE_PX, BadgeKind, DotSurface, STATUS_DOT_PX, draw_mark, draw_status_dot,
};
use crate::widgets::status_motion::RowMotion;
pub use crate::widgets::terminal_badges::{TerminalBadges, WaitKind, elision_margin_for};
use noriba_render::Canvas;

/// Where the texts of one row go (see `TerminalListItem::text_layout`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowTextLayout {
    pub name: Rect,
    pub secondary: Option<Rect>,
    pub trailing: Option<Rect>,
}

#[derive(Debug, Clone)]
pub struct TerminalListItem {
    pub rect: Rect,
    pub name: String,
    pub state: InteractionState,
    pub has_unread_bell: bool,
    /// v0.4.6: unified badge stack. Kept in sync with `has_unread_bell`
    /// by every builder so `draw` has a single source of truth.
    pub badges: TerminalBadges,
    /// spec D7: cwd path / `host · role` / project name, drawn after the name in LabelSm.
    pub secondary: Option<String>,
    /// How `secondary` is elided: Start for a path (keep the tail), Middle otherwise.
    pub secondary_truncate: TruncateMode,
    /// spec D8: text drawn between the secondary text and the badges (the wait age); None = nothing.
    pub trailing: Option<String>,
    /// #158: the bounce phase of this frame; None = a still dot.
    pub motion: Option<RowMotion>,
}

impl TerminalListItem {
    /// Row height. Matches the mockup's `px-3 py-2` row at our
    /// LabelMd line-height.
    pub const HEIGHT_PX: f32 = 34.0;
    /// Left/right text inset.
    pub const PAD_X: f32 = 12.0;
    pub const RADIUS: Radius = Radius::Sm;
    /// Gap between the name and the secondary text.
    pub const SECONDARY_GAP_PX: f32 = 6.0;
    /// Gap between the secondary text and the trailing text.
    pub const TRAILING_GAP_PX: f32 = 6.0;
    /// Width of the status dot's slot at the left of the text area (#158).
    pub const STATUS_SLOT_PX: f32 = STATUS_DOT_PX;
    /// Gap between the status dot's slot and the name; the slot is reserved even without a dot so names align.
    pub const STATUS_GAP_PX: f32 = 8.0;

    pub fn new(rect: Rect, name: impl Into<String>) -> Self {
        Self {
            rect,
            name: name.into(),
            state: InteractionState::Idle,
            has_unread_bell: false,
            badges: TerminalBadges::default(),
            secondary: None,
            secondary_truncate: TruncateMode::Middle,
            trailing: None,
            motion: None,
        }
    }

    /// Dimmer text after the name, elided per `truncate` when it runs out of room.
    pub fn with_secondary(mut self, text: impl Into<String>, truncate: TruncateMode) -> Self {
        self.secondary = Some(text.into());
        self.secondary_truncate = truncate;
        self
    }

    /// Text right-aligned before the badges (e.g. a wait age).
    pub fn with_trailing(mut self, text: impl Into<String>) -> Self {
        self.trailing = Some(text.into());
        self
    }

    /// Name / secondary / trailing rects for `measure`. Pure: `draw` uses
    /// the same result, so geometry and painting cannot drift apart.
    ///
    /// The text area runs from `x + PAD_X` plus the status dot's slot to
    /// `right - PAD_X` minus the mark stack. Left to right: the name (natural width, capped at what
    /// the trailing text leaves), the secondary text (all the room that is
    /// left, dropped when not even an ellipsis fits), the trailing text
    /// (natural width, flush with the area's right edge).
    pub fn text_layout(&self, measure: &dyn TextMeasure) -> RowTextLayout {
        let name_style = name_text_style(self.state);
        let small = TextStyle::LabelSm;
        let left = self.rect.x + Self::PAD_X + Self::STATUS_SLOT_PX + Self::STATUS_GAP_PX;
        let right = self.rect.right() - Self::PAD_X - elision_margin_for(self.badges) as f32;
        let area_w = (right - left).max(0.0);
        let row_rect = |style: TextStyle, x: f32, w: f32| {
            let lh = style.line_height_px();
            Rect::new(x, self.rect.y + (self.rect.height - lh) / 2.0, w, lh)
        };

        let trailing = self.trailing.as_deref().filter(|t| !t.is_empty()).map(|t| {
            let w = measure.measure(small, t).min(area_w);
            row_rect(small, right - w, w)
        });
        // The name may use everything the trailing text leaves.
        let name_cap = match trailing {
            Some(t) => (t.x - Self::TRAILING_GAP_PX - left).max(0.0),
            None => area_w,
        };
        let name_w = measure.measure(name_style, &self.name).min(name_cap);
        let name = row_rect(name_style, left, name_w);

        let secondary = self
            .secondary
            .as_deref()
            .filter(|t| !t.is_empty())
            .and_then(|_| {
                let x = name.right() + Self::SECONDARY_GAP_PX;
                let end = match trailing {
                    Some(t) => t.x - Self::TRAILING_GAP_PX,
                    None => right,
                };
                let w = end - x;
                (w >= measure.measure(small, ELLIPSIS)).then(|| row_rect(small, x, w))
            });
        RowTextLayout {
            name,
            secondary,
            trailing,
        }
    }

    pub fn with_state(mut self, state: InteractionState) -> Self {
        self.state = state;
        self
    }

    pub fn with_unread_bell(mut self, has_unread_bell: bool) -> Self {
        self.has_unread_bell = has_unread_bell;
        self.badges.bell = has_unread_bell;
        self
    }

    /// v0.4.6: sets the full badge stack at once. Also mirrors
    /// `badges.bell` onto `has_unread_bell` so `unread_bell_rect` (kept
    /// for backward compatibility) stays consistent.
    pub fn with_badges(mut self, badges: TerminalBadges) -> Self {
        self.badges = badges;
        self.has_unread_bell = badges.bell;
        self
    }

    /// #140: the motion phases to draw this frame.
    pub fn with_motion(mut self, motion: Option<RowMotion>) -> Self {
        self.motion = motion;
        self
    }

    pub fn is_active(&self) -> bool {
        self.state == InteractionState::Active
    }

    pub fn unread_bell_rect(&self) -> Option<Rect> {
        self.badge_rects()
            .into_iter()
            .find(|(k, _)| *k == BadgeKind::Bell)
            .map(|(_, r)| r)
    }

    /// Mark slots, right to left (16px each, 4px apart).
    pub fn badge_rects(&self) -> Vec<(BadgeKind, Rect)> {
        const GAP: f32 = 4.0;
        let cy = self.rect.y + self.rect.height / 2.0;
        let mut right = self.rect.right() - Self::PAD_X;
        self.badges
            .stack()
            .into_iter()
            .map(|kind| {
                let r = Rect::new(
                    right - BADGE_SIZE_PX,
                    cy - BADGE_SIZE_PX / 2.0,
                    BADGE_SIZE_PX,
                    BADGE_SIZE_PX,
                );
                right = r.x - GAP;
                (kind, r)
            })
            .collect()
    }

    /// Centre of the status dot, in its fixed slot left of the name; `None` without a dot.
    pub fn status_dot_center(&self) -> Option<(f32, f32)> {
        self.badges.status_dot()?;
        Some((
            self.rect.x + Self::PAD_X + Self::STATUS_SLOT_PX / 2.0,
            self.rect.y + self.rect.height / 2.0,
        ))
    }

    /// Soft background fill for a waiting row that is not the active one.
    pub fn attention_fill(&self, palette: &Palette) -> Option<(Rgb, f32)> {
        if self.state == InteractionState::Active {
            return None;
        }
        self.badges.attention.map(|kind| match kind {
            WaitKind::Permission | WaitKind::Question | WaitKind::Auth => {
                (palette.attention_soft, 1.0)
            }
            WaitKind::Done => (palette.status_success, 0.15),
            WaitKind::Error => (palette.status_failed, 0.15),
        })
    }

    pub fn hit_rect(&self) -> Rect {
        self.rect
    }

    pub fn hit_test(&self, point: (f32, f32)) -> bool {
        hit_test_rounded_rect(&self.rect, Self::RADIUS.px(self.rect.height), point)
    }
}

/// The name's style for a row state; `resolve_look` agrees (tested).
fn name_text_style(state: InteractionState) -> TextStyle {
    if state == InteractionState::Active {
        TextStyle::LabelLg
    } else {
        TextStyle::LabelMd
    }
}

/// Surface + text treatment for one row state (spec §6.5).
struct RowLook {
    fill: Option<(Rgb, f32)>,
    stroke: Option<(Rgb, f32)>,
    text_color: Rgb,
    text_style: TextStyle,
    alpha: f32,
}

fn resolve_look(state: InteractionState, palette: &Palette) -> RowLook {
    match state {
        // Active wins over everything else: selection must stay
        // legible while the mouse is also over the row.
        InteractionState::Active => RowLook {
            fill: Some((palette.surface_secondary_subtle, 1.0)),
            stroke: Some((palette.secondary_soft, 1.0)),
            text_color: palette.on_primary_soft,
            text_style: TextStyle::LabelLg,
            alpha: 1.0,
        },
        InteractionState::Hover => RowLook {
            fill: Some((palette.surface_subtle, 0.6)),
            stroke: None,
            text_color: palette.on_surface,
            text_style: TextStyle::LabelMd,
            alpha: 1.0,
        },
        InteractionState::Pressed => RowLook {
            fill: Some((palette.surface_subtle, 0.8)),
            stroke: None,
            text_color: palette.on_surface,
            text_style: TextStyle::LabelMd,
            alpha: 1.0,
        },
        InteractionState::Disabled => RowLook {
            fill: None,
            stroke: None,
            text_color: palette.on_surface_variant,
            text_style: TextStyle::LabelMd,
            alpha: 0.4,
        },
        // Idle and Focused share the resting surface; Focused adds
        // the ring on top at the end of `draw`.
        InteractionState::Idle | InteractionState::Focused => RowLook {
            fill: None,
            stroke: None,
            text_color: palette.on_surface_variant,
            text_style: TextStyle::LabelMd,
            alpha: 1.0,
        },
    }
}

impl TerminalListItem {
    pub fn draw(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
        let look = resolve_look(self.state, palette);

        if let Some(fill) = self.attention_fill(palette) {
            // A waiting row keeps its soft fill on hover too (no mint
            // wash), so the highlight never flickers under the mouse.
            RoundedRect {
                rect: self.rect,
                radius: Self::RADIUS,
                fill: Some(fill),
                stroke: None,
            }
            .draw(canvas);
        } else if look.fill.is_some() || look.stroke.is_some() {
            RoundedRect {
                rect: self.rect,
                radius: Self::RADIUS,
                fill: look.fill,
                stroke: look.stroke.map(|(c, a)| StrokeSpec {
                    color: c,
                    alpha: a,
                    width_px: 1.0,
                }),
            }
            .draw(canvas);
        }

        // Single-line texts. Each rect is exactly one line tall, and
        // `Text::draw` elides an over-long name from the middle rather than
        // wrapping or clipping it.
        let layout = self.text_layout(fonts);
        Text::new(
            layout.name,
            self.name.clone(),
            look.text_style,
            look.text_color,
        )
        .with_alpha(look.alpha)
        .draw(canvas, fonts);
        if let (Some(rect), Some(text)) = (layout.secondary, self.secondary.as_ref()) {
            Text::new(
                rect,
                text.clone(),
                TextStyle::LabelSm,
                palette.on_surface_variant,
            )
            .with_alpha(look.alpha)
            .with_truncate(self.secondary_truncate)
            .draw(canvas, fonts);
        }
        if let (Some(rect), Some(text)) = (layout.trailing, self.trailing.as_ref()) {
            Text::new(
                rect,
                text.clone(),
                TextStyle::LabelSm,
                palette.on_surface_variant,
            )
            .with_alpha(look.alpha)
            .with_align(TextAlign::Trailing)
            .draw(canvas, fonts);
        }

        self.draw_badges(canvas, fonts, palette, look.text_color);

        if self.state == InteractionState::Focused {
            FocusRing::new(self.rect, Self::RADIUS).draw(canvas, palette);
        }
    }

    /// The status dot in its slot left of the name, then the right-to-left mark stack
    /// (see `TerminalBadges::stack`), one 16px slot + 4px gap each, matching
    /// `elision_margin_for`. Only an appealing dot on an inactive row bounces.
    fn draw_badges(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        mark_color: Rgb,
    ) {
        if let (Some(dot), Some(center)) = (self.badges.status_dot(), self.status_dot_center()) {
            let bounce = self
                .motion
                .and_then(|m| m.bounce)
                .filter(|_| dot.bounces() && !self.is_active());
            draw_status_dot(canvas, palette, center, dot, DotSurface::Panel, bounce);
        }
        for (kind, rect) in self.badge_rects() {
            draw_mark(canvas, fonts, rect, kind, mark_color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item() -> TerminalListItem {
        TerminalListItem::new(
            Rect::new(0.0, 0.0, 220.0, TerminalListItem::HEIGHT_PX),
            "Next.js (:3000)",
        )
    }

    #[test]
    fn remote_and_stale_badges_come_first_in_the_stack() {
        let b = TerminalBadges {
            remote: Some(BadgeKind::RemoteMac),
            stale: true,
            attention: Some(WaitKind::Permission),
            messaging_badge: Some(BadgeKind::MsgManual),
            ..TerminalBadges::default()
        };
        let stack = b.stack();
        assert_eq!(stack[0], BadgeKind::RemoteMac);
        assert_eq!(stack[1], BadgeKind::RemoteStale);
        assert_eq!(BadgeKind::RemoteStale.glyph(), "🔌");
        assert_eq!(BadgeKind::RemoteLinux.glyph(), "🐧");
        assert_eq!(BadgeKind::RemoteWindows.glyph(), "🪟");
        assert_eq!(BadgeKind::RemoteOther.glyph(), "🖥️");
        assert_eq!(BadgeKind::RemoteMac.glyph(), "🍎");
        assert_eq!(elision_margin_for(b), stack.len() as u32 * 20);
        // `stale` without a remote icon still shows the unplugged badge.
        let only_stale = TerminalBadges {
            stale: true,
            ..TerminalBadges::default()
        };
        assert_eq!(only_stale.stack(), vec![BadgeKind::RemoteStale]);
    }

    #[test]
    fn new_defaults_to_idle_and_keeps_the_name() {
        let i = item();
        assert_eq!(i.state, InteractionState::Idle);
        assert_eq!(i.name, "Next.js (:3000)");
        assert!(!i.is_active());
    }

    #[test]
    fn is_active_only_for_the_active_state() {
        assert!(item().with_state(InteractionState::Active).is_active());
        assert!(!item().with_state(InteractionState::Hover).is_active());
    }

    #[test]
    fn hit_test_hits_the_middle_and_misses_outside() {
        let i = item();
        assert!(i.hit_test((110.0, 17.0)));
        assert!(!i.hit_test((110.0, 40.0)));
        assert!(!i.hit_test((-1.0, 17.0)));
    }

    #[test]
    fn hit_rect_is_the_whole_row() {
        let i = item();
        assert_eq!(i.hit_rect(), i.rect);
    }

    #[test]
    fn idle_has_no_fill_but_active_does() {
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        assert!(
            resolve_look(InteractionState::Idle, &palette)
                .fill
                .is_none()
        );
        assert!(
            resolve_look(InteractionState::Active, &palette)
                .fill
                .is_some()
        );
    }

    #[test]
    fn active_text_color_and_style_differ_from_idle() {
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        let idle = resolve_look(InteractionState::Idle, &palette);
        let active = resolve_look(InteractionState::Active, &palette);
        assert_ne!(active.text_color, idle.text_color);
        assert_ne!(active.text_style, idle.text_style);
    }

    #[test]
    fn pressed_fill_alpha_is_greater_than_hover() {
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        let hover_alpha = resolve_look(InteractionState::Hover, &palette)
            .fill
            .unwrap()
            .1;
        let pressed_alpha = resolve_look(InteractionState::Pressed, &palette)
            .fill
            .unwrap()
            .1;
        assert!(pressed_alpha > hover_alpha);
    }

    #[test]
    fn disabled_alpha_is_less_than_idle_full_opacity() {
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        let disabled = resolve_look(InteractionState::Disabled, &palette);
        let idle = resolve_look(InteractionState::Idle, &palette);
        assert!(disabled.alpha < 1.0);
        assert_eq!(idle.alpha, 1.0);
    }

    #[test]
    fn active_is_the_only_state_with_a_stroke() {
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        for state in [
            InteractionState::Idle,
            InteractionState::Hover,
            InteractionState::Pressed,
            InteractionState::Disabled,
            InteractionState::Focused,
        ] {
            assert!(
                resolve_look(state, &palette).stroke.is_none(),
                "{state:?} unexpectedly has a stroke"
            );
        }
        assert!(
            resolve_look(InteractionState::Active, &palette)
                .stroke
                .is_some()
        );
    }

    #[test]
    fn unread_bell_defaults_to_false() {
        let i = item();
        assert!(!i.has_unread_bell);
        assert!(i.unread_bell_rect().is_none());
    }

    #[test]
    fn unread_bell_builder_sets_flag_and_computes_rect() {
        let i = item().with_unread_bell(true);
        assert!(i.has_unread_bell);
        let bell = i.unread_bell_rect().expect("bell rect");
        assert_eq!(bell.width, 16.0);
        assert_eq!(bell.height, 16.0);
        assert_eq!(bell.right(), i.rect.right() - TerminalListItem::PAD_X);
    }
}

#[cfg(test)]
mod v0_4_6_badge_tests {
    use super::*;
    use crate::widgets::status_badges::StatusDot;

    #[test]
    fn elision_margin_grows_with_visible_badge_count() {
        let none = TerminalBadges {
            viewer_unseen: false,
            running: false,
            process: false,
            attention: None,
            bell: false,
            failed: false,
            dead: false,
            messaging_badge: None,
            remote: None,
            stale: false,
        };
        let one = TerminalBadges {
            bell: true,
            ..TerminalBadges::default()
        };
        let three = TerminalBadges {
            bell: true,
            dead: true,
            viewer_unseen: true,
            ..TerminalBadges::default()
        };
        assert!(elision_margin_for(one) > elision_margin_for(none));
        assert!(elision_margin_for(three) > elision_margin_for(one));
    }

    #[test]
    fn elision_margin_is_zero_when_no_badges_visible() {
        let none = TerminalBadges {
            viewer_unseen: false,
            running: false,
            process: false,
            attention: None,
            bell: false,
            failed: false,
            dead: false,
            messaging_badge: None,
            remote: None,
            stale: false,
        };
        // The badge stack takes nothing without badges.
        assert_eq!(elision_margin_for(none), 0);
    }

    #[test]
    fn elision_margin_adds_20_per_badge() {
        // 16px icon + 4px gap = 20px per badge
        let one = TerminalBadges {
            bell: true,
            ..TerminalBadges::default()
        };
        assert_eq!(elision_margin_for(one), 20);
        let two = TerminalBadges {
            bell: true,
            dead: true,
            ..TerminalBadges::default()
        };
        assert_eq!(elision_margin_for(two), 40);
    }

    #[test]
    fn with_badges_mirrors_bell_onto_has_unread_bell() {
        let i = TerminalListItem::new(Rect::new(0.0, 0.0, 220.0, TerminalListItem::HEIGHT_PX), "x")
            .with_badges(TerminalBadges {
                viewer_unseen: false,
                running: false,
                process: false,
                attention: None,
                bell: true,
                failed: false,
                dead: false,
                messaging_badge: None,
                remote: None,
                stale: false,
            });
        assert!(i.has_unread_bell);
        assert!(i.badges.bell);
    }

    #[test]
    fn mark_stack_is_right_to_left_and_the_dot_states_stay_out_of_it() {
        let all = TerminalBadges {
            viewer_unseen: false,
            running: true,
            process: false,
            attention: Some(WaitKind::Permission),
            bell: true,
            failed: true,
            dead: true,
            messaging_badge: None,
            remote: None,
            stale: false,
        };
        assert_eq!(all.stack(), vec![BadgeKind::Dead]);
        let running = TerminalBadges {
            running: true,
            ..TerminalBadges::default()
        };
        assert!(running.stack().is_empty());
        let bell = TerminalBadges {
            bell: true,
            attention: None,
            ..TerminalBadges::default()
        };
        assert_eq!(bell.stack(), vec![BadgeKind::Bell]);
    }

    #[test]
    fn the_attention_dot_takes_nothing_from_the_mark_stack() {
        let b = TerminalBadges {
            attention: Some(WaitKind::Permission),
            ..TerminalBadges::default()
        };
        assert_eq!(elision_margin_for(b), 0);
    }

    #[test]
    fn glyphs_are_the_agreed_emoji() {
        assert_eq!(BadgeKind::Dead.glyph(), "👻");
        assert_eq!(BadgeKind::Failed.glyph(), "🔺");
        assert_eq!(BadgeKind::Attention.glyph(), "✋");
        assert_eq!(BadgeKind::Bell.glyph(), "🔊");
        assert_eq!(BadgeKind::Running.glyph(), "⏳");
    }

    fn item() -> TerminalListItem {
        TerminalListItem::new(
            Rect::new(0.0, 0.0, 220.0, TerminalListItem::HEIGHT_PX),
            "Next.js (:3000)",
        )
    }

    fn draw_cmds(row: &TerminalListItem, palette: &Palette) -> Vec<noriba_render::DrawCmd> {
        use noriba_render::{FakeFontLoader, RecordingCanvas};
        use std::rc::Rc;
        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
        let mut canvas = RecordingCanvas::new(1.0);
        row.draw(&mut canvas, &fonts, palette);
        canvas.cmds
    }

    fn waiting_badges(kind: WaitKind) -> TerminalBadges {
        TerminalBadges {
            attention: Some(kind),
            ..Default::default()
        }
    }

    #[test]
    fn a_waiting_row_has_a_tint_and_no_bar() {
        use noriba_render::{Bounds, DrawCmd, Paint};
        let p = Palette::cool_dark();
        let row = item().with_badges(waiting_badges(WaitKind::Permission));
        let cmds = draw_cmds(&row, &p);
        let fills: Vec<_> = cmds
            .iter()
            .filter_map(|c| match c {
                DrawCmd::FillRoundedRect {
                    bounds,
                    paint: Paint::Solid(color),
                    ..
                } => Some((*bounds, *color)),
                _ => None,
            })
            .collect();
        assert_eq!(fills[0].0, Bounds::from(row.rect));
        assert_eq!(fills[0].1, p.attention_soft.with_alpha(1.0));
        assert!(
            !fills
                .iter()
                .any(|(b, _)| (b.right - b.left - 3.0).abs() < 1e-3),
            "no 3px bar"
        );
    }

    #[test]
    fn the_status_dot_sits_left_of_the_name() {
        use crate::text_layout::FixedAdvance;
        let row = item().with_badges(waiting_badges(WaitKind::Done));
        let c = row.status_dot_center().expect("dot");
        assert_eq!(c.0, row.rect.x + TerminalListItem::PAD_X + 4.0);
        assert_eq!(c.1, row.rect.y + row.rect.height / 2.0);
        let layout = row.text_layout(&FixedAdvance::new(8.0));
        assert_eq!(layout.name.x, row.rect.x + TerminalListItem::PAD_X + 16.0);
        // The slot is reserved without a dot too, so names line up.
        let plain = item();
        assert!(plain.status_dot_center().is_none());
        assert_eq!(
            plain.text_layout(&FixedAdvance::new(8.0)).name.x,
            layout.name.x
        );
    }

    fn dot_cmds(cmds: &[noriba_render::DrawCmd]) -> Vec<noriba_render::Bounds> {
        use noriba_render::{DrawCmd, Paint};
        cmds.iter()
            .filter_map(|c| match c {
                DrawCmd::FillRoundedRect {
                    bounds,
                    paint: Paint::Solid(_),
                    ..
                } if bounds.right - bounds.left <= 12.0 && bounds.bottom - bounds.top <= 12.0 => {
                    Some(*bounds)
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn an_active_done_row_has_a_still_dot_and_no_tint() {
        use crate::widgets::status_motion::MotionPhase;
        let p = Palette::cool_dark();
        let row = item()
            .with_state(InteractionState::Active)
            .with_badges(waiting_badges(WaitKind::Done))
            .with_motion(Some(RowMotion {
                bounce: Some(MotionPhase(0.1)),
            }));
        assert!(row.attention_fill(&p).is_none());
        let still = item()
            .with_state(InteractionState::Active)
            .with_badges(waiting_badges(WaitKind::Done));
        let dots = dot_cmds(&draw_cmds(&row, &p));
        assert_eq!(dots.len(), 1);
        assert_eq!(dots, dot_cmds(&draw_cmds(&still, &p)));
    }

    #[test]
    fn an_inactive_appealing_dot_hops_and_a_running_dot_never_does() {
        use crate::widgets::status_motion::MotionPhase;
        let p = Palette::cool_dark();
        let hop = Some(RowMotion {
            bounce: Some(MotionPhase(0.1)),
        });
        let waiting = item().with_badges(waiting_badges(WaitKind::Permission));
        let moved = waiting.clone().with_motion(hop);
        assert_ne!(
            dot_cmds(&draw_cmds(&waiting, &p)),
            dot_cmds(&draw_cmds(&moved, &p))
        );
        let running = item().with_badges(TerminalBadges {
            running: true,
            ..Default::default()
        });
        assert_eq!(
            dot_cmds(&draw_cmds(&running, &p)),
            dot_cmds(&draw_cmds(&running.clone().with_motion(hop), &p))
        );
    }

    #[test]
    fn a_bouncing_row_moves_only_its_dot() {
        use crate::text_layout::FixedAdvance;
        use crate::widgets::status_motion::MotionPhase;
        let a = item().with_badges(TerminalBadges {
            bell: true,
            dead: true,
            ..waiting_badges(WaitKind::Done)
        });
        let b = a.clone().with_motion(Some(RowMotion {
            bounce: Some(MotionPhase(0.1)),
        }));
        let m = FixedAdvance::new(8.0);
        assert_eq!(a.text_layout(&m), b.text_layout(&m));
        assert_eq!(a.badge_rects(), b.badge_rects());
        assert_eq!(a.status_dot_center(), b.status_dot_center());
    }

    #[test]
    fn a_row_draws_no_emoji() {
        use noriba_render::DrawCmd;
        let p = Palette::cool_dark();
        let row = TerminalListItem::new(Rect::new(0.0, 0.0, 400.0, 34.0), "codex").with_badges(
            TerminalBadges {
                attention: Some(WaitKind::Question),
                failed: true,
                dead: true,
                bell: true,
                viewer_unseen: true,
                messaging_badge: Some(BadgeKind::MsgAutoEnter),
                remote: Some(BadgeKind::RemoteLinux),
                stale: true,
                ..Default::default()
            },
        );
        let texts: Vec<String> = draw_cmds(&row, &p)
            .into_iter()
            .filter_map(|c| match c {
                DrawCmd::Text { text, .. } => Some(text),
                _ => None,
            })
            .collect();
        // The name, then one private-use or brand glyph per mark; never an emoji.
        assert_eq!(texts[0], row.name);
        for t in &texts[1..] {
            assert!(
                t.chars()
                    .all(|c| c.is_ascii() || ('\u{E000}'..='\u{F8FF}').contains(&c)),
                "{t:?}"
            );
        }
        assert_eq!(texts.len(), 1 + row.badges.stack().len());
    }

    #[test]
    fn badge_rects_march_left_from_the_padding() {
        let b = TerminalBadges {
            dead: true,
            bell: true,
            ..TerminalBadges::default()
        };
        let i = item().with_badges(b);
        let rects = i.badge_rects();
        assert_eq!(rects.len(), 2);
        assert_eq!(rects[0].0, BadgeKind::Dead);
        assert_eq!(rects[0].1.right(), i.rect.right() - TerminalListItem::PAD_X);
        assert_eq!(rects[1].1.right(), rects[0].1.x - 4.0);
    }

    #[test]
    fn viewer_badge_is_last_and_coexists_with_attention() {
        let b = TerminalBadges {
            attention: Some(WaitKind::Permission),
            viewer_unseen: true,
            ..Default::default()
        };
        assert_eq!(b.stack(), vec![BadgeKind::ViewerOpened]);
        let only = TerminalBadges {
            viewer_unseen: true,
            ..Default::default()
        };
        assert_eq!(only.stack(), vec![BadgeKind::ViewerOpened]);
        assert_eq!(elision_margin_for(only), 20);
    }

    #[test]
    fn wait_kind_picks_the_dot_and_hides_the_bell() {
        let mut b = TerminalBadges {
            running: true,
            bell: true,
            attention: Some(WaitKind::Question),
            ..Default::default()
        };
        assert_eq!(b.status_dot(), Some(StatusDot::Waiting));
        assert!(!b.stack().contains(&BadgeKind::Bell));

        b.attention = Some(WaitKind::Done);
        assert_eq!(b.status_dot(), Some(StatusDot::Done));
        b.attention = Some(WaitKind::Error);
        assert_eq!(b.status_dot(), Some(StatusDot::Error));
    }

    #[test]
    fn item_tints_for_wait_kinds_and_not_when_active() {
        let mut item = item();
        let p = Palette::cool_dark();

        item.badges.attention = Some(WaitKind::Done);
        assert_eq!(item.attention_fill(&p), Some((p.status_success, 0.15)));
        item.badges.attention = Some(WaitKind::Error);
        assert_eq!(item.attention_fill(&p), Some((p.status_failed, 0.15)));
        for kind in [WaitKind::Permission, WaitKind::Question, WaitKind::Auth] {
            item.badges.attention = Some(kind);
            assert_eq!(item.attention_fill(&p), Some((p.attention_soft, 1.0)));
        }
        // The active row keeps its own look.
        let active = item.with_state(InteractionState::Active);
        assert!(active.attention_fill(&p).is_none());
    }

    #[test]
    fn draw_renders_the_soft_fill_for_done_and_error() {
        use noriba_render::{Bounds, DrawCmd, Paint};
        let palette = Palette::cool_dark();
        for (kind, color) in [
            (WaitKind::Done, palette.status_success),
            (WaitKind::Error, palette.status_failed),
        ] {
            let row = item().with_badges(waiting_badges(kind));
            let first = draw_cmds(&row, &palette).into_iter().find_map(|c| match c {
                DrawCmd::FillRoundedRect {
                    bounds,
                    paint: Paint::Solid(color),
                    ..
                } => Some((bounds, color)),
                _ => None,
            });
            assert_eq!(
                first,
                Some((Bounds::from(row.rect), color.with_alpha(0.15)))
            );
        }
    }
}

#[cfg(test)]
mod v0_5_16_text_tests {
    use super::*;
    use crate::text_layout::FixedAdvance;

    #[test]
    fn secondary_text_is_elided_from_the_start_before_the_name_shrinks() {
        let m = FixedAdvance::new(8.0);
        let row = TerminalListItem::new(Rect::new(0.0, 0.0, 200.0, 34.0), "noriba")
            .with_secondary("~/projects/noriba", TruncateMode::Start)
            .with_badges(TerminalBadges {
                bell: true,
                ..Default::default()
            });
        let l = row.text_layout(&m);
        assert_eq!(l.name.width, 6.0 * 8.0, "the name keeps its natural width");
        let sec = l.secondary.expect("secondary fits");
        assert_eq!(sec.x, l.name.right() + TerminalListItem::SECONDARY_GAP_PX);
        assert_eq!(
            sec.right(),
            row.badge_rects().last().unwrap().1.x - 4.0,
            "the text area ends 4px before the badges"
        );
    }

    #[test]
    fn a_trailing_text_sits_left_of_the_badges() {
        let m = FixedAdvance::new(8.0);
        let row = TerminalListItem::new(Rect::new(0.0, 0.0, 260.0, 34.0), "codex")
            .with_badges(TerminalBadges {
                bell: true,
                ..Default::default()
            })
            .with_trailing("11m");
        let l = row.text_layout(&m);
        let t = l.trailing.expect("trailing");
        let leftmost_badge = row.badge_rects().last().unwrap().1;
        assert_eq!(
            t.right(),
            leftmost_badge.x - 4.0,
            "right-aligned to the text area"
        );
        assert_eq!(t.width, 3.0 * 8.0);
        assert_eq!(l.name.width, 5.0 * 8.0);
    }

    #[test]
    fn no_secondary_when_there_is_no_room_for_an_ellipsis() {
        let m = FixedAdvance::new(8.0);
        let row = TerminalListItem::new(Rect::new(0.0, 0.0, 90.0, 34.0), "a-long-name")
            .with_secondary("~/x", TruncateMode::Start);
        assert!(row.text_layout(&m).secondary.is_none());
    }

    #[test]
    fn secondary_ends_before_the_trailing_text() {
        let m = FixedAdvance::new(8.0);
        let row = TerminalListItem::new(Rect::new(0.0, 0.0, 260.0, 34.0), "codex")
            .with_secondary("~/projects/noriba", TruncateMode::Start)
            .with_trailing("11m");
        let l = row.text_layout(&m);
        let (sec, t) = (l.secondary.unwrap(), l.trailing.unwrap());
        assert_eq!(sec.right(), t.x - TerminalListItem::TRAILING_GAP_PX);
        assert_eq!(t.right(), 260.0 - TerminalListItem::PAD_X);
    }

    #[test]
    fn a_long_name_never_runs_under_the_trailing_text() {
        let m = FixedAdvance::new(8.0);
        let row = TerminalListItem::new(
            Rect::new(0.0, 0.0, 120.0, 34.0),
            "a-very-long-terminal-name",
        )
        .with_trailing("11m");
        let l = row.text_layout(&m);
        assert!(l.name.right() <= l.trailing.unwrap().x - TerminalListItem::TRAILING_GAP_PX);
    }

    #[test]
    fn text_layout_uses_the_style_draw_uses() {
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        for state in [
            InteractionState::Idle,
            InteractionState::Hover,
            InteractionState::Pressed,
            InteractionState::Disabled,
            InteractionState::Focused,
            InteractionState::Active,
        ] {
            assert_eq!(
                name_text_style(state),
                resolve_look(state, &palette).text_style
            );
        }
    }

    #[test]
    fn draw_paints_name_secondary_and_trailing() {
        use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
        use std::rc::Rc;

        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        let row = TerminalListItem::new(Rect::new(0.0, 0.0, 300.0, 34.0), "codex")
            .with_secondary("~/p", TruncateMode::Start)
            .with_trailing("11m");
        let mut canvas = RecordingCanvas::new(1.0);
        row.draw(&mut canvas, &fonts, &palette);
        let texts: Vec<&str> = canvas
            .cmds
            .iter()
            .filter_map(|c| match c {
                DrawCmd::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(texts, ["codex", "~/p", "11m"]);
    }
}
