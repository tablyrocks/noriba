//! One terminal row inside a ProjectNode's expanded subtree
//! (spec §3.2 #5). Idle is chrome-free; Hover washes mint; Active is
//! the sky-tinted selected row from spec §6.5.
//!
//! `Radius::Sm` (16px) rather than `Radius::Full`: at 34px tall a full
//! pill would read as a button, and this is a list row.

use crate::primitives::{
    FocusRing, InteractionState, Rect, RoundedRect, StrokeSpec, Text, hit_test_rounded_rect,
};
use crate::tokens::{Palette, Radius, Rgb, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::status_badges::{BADGE_SIZE_PX, BadgeKind, draw_emoji_badge};
use noriba_render::Canvas;

/// Which status badges a terminal shows, at the right edge of a
/// `TerminalListItem` and in a `PreviewCard` header. Since v0.4.23 they
/// are color emoji drawn right to left: 👻 (dead), 🔺 (failed), ✋
/// (waiting for input), 🔊 (unread bell), ⏳ (running). While a terminal
/// waits (✋), ⏳ and 🔊 are hidden (spec §3.2).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TerminalBadges {
    pub running: bool,
    pub attention: bool,
    pub bell: bool,
    pub failed: bool,
    pub dead: bool,
    /// A viewer was opened in this (inactive) terminal and not yet seen.
    pub viewer_unseen: bool,
    /// v0.5.4: LAN messaging status badge (⚡ auto-enter or ⏸️ manual).
    pub messaging_badge: Option<BadgeKind>,
    /// #87: the OS icon of a remote terminal (`BadgeKind::Remote*`).
    pub remote: Option<BadgeKind>,
    /// #87: the remote terminal's connection is stale (🔌).
    pub stale: bool,
}

impl TerminalBadges {
    /// The badges to draw, right to left. ✋ hides ⏳ and 🔊 (spec §3.2:
    /// a waiting terminal gets no bell badge, even for a bell that rang
    /// before the wait began).
    pub fn stack(&self) -> Vec<BadgeKind> {
        let mut out = Vec::with_capacity(9);
        if let Some(remote) = self.remote {
            out.push(remote);
        }
        if self.stale {
            out.push(BadgeKind::RemoteStale);
        }
        if let Some(msg_badge) = self.messaging_badge {
            out.push(msg_badge);
        }
        if self.dead {
            out.push(BadgeKind::Dead);
        }
        if self.failed {
            out.push(BadgeKind::Failed);
        }
        if self.attention {
            out.push(BadgeKind::Attention);
        }
        if self.bell && !self.attention {
            out.push(BadgeKind::Bell);
        }
        if self.running && !self.attention {
            out.push(BadgeKind::Running);
        }
        if self.viewer_unseen {
            out.push(BadgeKind::ViewerOpened);
        }
        out
    }
}

/// Base middle-elision margin (20px, the v0.4.4 bell-only reduction)
/// plus 20px per visible badge (16px slot + 4px gap).
pub fn elision_margin_for(b: TerminalBadges) -> u32 {
    const BASE: u32 = 20;
    const PER_BADGE: u32 = 20;
    BASE + b.stack().len() as u32 * PER_BADGE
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
}

impl TerminalListItem {
    /// Row height. Matches the mockup's `px-3 py-2` row at our
    /// LabelMd line-height.
    pub const HEIGHT_PX: f32 = 34.0;
    /// Left/right text inset.
    pub const PAD_X: f32 = 12.0;
    pub const RADIUS: Radius = Radius::Sm;

    pub fn new(rect: Rect, name: impl Into<String>) -> Self {
        Self {
            rect,
            name: name.into(),
            state: InteractionState::Idle,
            has_unread_bell: false,
            badges: TerminalBadges::default(),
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

    pub fn is_active(&self) -> bool {
        self.state == InteractionState::Active
    }

    pub fn unread_bell_rect(&self) -> Option<Rect> {
        self.badge_rects()
            .into_iter()
            .find(|(k, _)| *k == BadgeKind::Bell)
            .map(|(_, r)| r)
    }

    /// Badge slots, right to left (16px each, 4px apart).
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

    /// v0.4.23: the amber bar at the left edge of a waiting row that is
    /// not the active one (the active row keeps its blue look). Inset from
    /// the left edge so the bar stays inside the row's rounded corners.
    pub fn attention_bar_rect(&self) -> Option<Rect> {
        if !self.badges.attention || self.state == InteractionState::Active {
            return None;
        }
        const INSET_X: f32 = 5.0;
        const INSET_Y: f32 = 7.0;
        Some(Rect::new(
            self.rect.x + INSET_X,
            self.rect.y + INSET_Y,
            3.0,
            (self.rect.height - INSET_Y * 2.0).max(0.0),
        ))
    }

    pub fn hit_rect(&self) -> Rect {
        self.rect
    }

    pub fn hit_test(&self, point: (f32, f32)) -> bool {
        hit_test_rounded_rect(&self.rect, Self::RADIUS.px(self.rect.height), point)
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

        if let Some(bar) = self.attention_bar_rect() {
            // A waiting row keeps the amber fill on hover too (no mint
            // wash), so the highlight never flickers under the mouse.
            RoundedRect {
                rect: self.rect,
                radius: Self::RADIUS,
                fill: Some((palette.attention_soft, 1.0)),
                stroke: None,
            }
            .draw(canvas);
            RoundedRect {
                rect: bar,
                radius: Radius::Full,
                fill: Some((palette.attention, 1.0)),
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

        // Single-line label. The rect is exactly one line-height
        // tall, and `Text::draw` elides an over-long session name
        // from the middle rather than wrapping or clipping it.
        let lh = look.text_style.line_height_px();
        let width_reduction = elision_margin_for(self.badges) as f32;
        let text_rect = Rect::new(
            self.rect.x + Self::PAD_X,
            self.rect.y + (self.rect.height - lh) / 2.0,
            (self.rect.width - Self::PAD_X * 2.0 - width_reduction).max(0.0),
            lh,
        );
        Text::new(
            text_rect,
            self.name.clone(),
            look.text_style,
            look.text_color,
        )
        .with_alpha(look.alpha)
        .draw(canvas, fonts);

        self.draw_badges(canvas, fonts, palette);

        if self.state == InteractionState::Focused {
            FocusRing::new(self.rect, Self::RADIUS).draw(canvas, palette);
        }
    }

    /// Right-to-left emoji badge stack (see `TerminalBadges::stack`),
    /// one 16px slot + 4px gap each, matching `elision_margin_for`.
    fn draw_badges(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
        for (kind, rect) in self.badge_rects() {
            draw_emoji_badge(canvas, fonts, palette, rect, kind);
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
            attention: true,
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
        assert_eq!(elision_margin_for(b), 20 + stack.len() as u32 * 20);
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

    #[test]
    fn elision_margin_grows_with_visible_badge_count() {
        let none = TerminalBadges {
            viewer_unseen: false,
            running: false,
            attention: false,
            bell: false,
            failed: false,
            dead: false,
            messaging_badge: None,
            remote: None,
            stale: false,
        };
        let one = TerminalBadges {
            viewer_unseen: false,
            running: true,
            attention: false,
            bell: false,
            failed: false,
            dead: false,
            messaging_badge: None,
            remote: None,
            stale: false,
        };
        let three = TerminalBadges {
            viewer_unseen: false,
            running: true,
            attention: false,
            bell: true,
            failed: true,
            dead: false,
            messaging_badge: None,
            remote: None,
            stale: false,
        };
        assert!(elision_margin_for(one) > elision_margin_for(none));
        assert!(elision_margin_for(three) > elision_margin_for(one));
    }

    #[test]
    fn elision_margin_base_when_no_badges_visible() {
        let none = TerminalBadges {
            viewer_unseen: false,
            running: false,
            attention: false,
            bell: false,
            failed: false,
            dead: false,
            messaging_badge: None,
            remote: None,
            stale: false,
        };
        // base margin = 20px per v0.4.4
        assert_eq!(elision_margin_for(none), 20);
    }

    #[test]
    fn elision_margin_adds_20_per_badge() {
        // 16px icon + 4px gap = 20px per badge
        let one = TerminalBadges {
            viewer_unseen: false,
            running: true,
            attention: false,
            bell: false,
            failed: false,
            dead: false,
            messaging_badge: None,
            remote: None,
            stale: false,
        };
        assert_eq!(elision_margin_for(one), 40);
        let two = TerminalBadges {
            viewer_unseen: false,
            running: true,
            attention: false,
            bell: true,
            failed: false,
            dead: false,
            messaging_badge: None,
            remote: None,
            stale: false,
        };
        assert_eq!(elision_margin_for(two), 60);
    }

    #[test]
    fn with_badges_mirrors_bell_onto_has_unread_bell() {
        let i = TerminalListItem::new(Rect::new(0.0, 0.0, 220.0, TerminalListItem::HEIGHT_PX), "x")
            .with_badges(TerminalBadges {
                viewer_unseen: false,
                running: false,
                attention: false,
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
    fn badge_stack_is_right_to_left_and_waiting_hides_running_and_bell() {
        let all = TerminalBadges {
            viewer_unseen: false,
            running: true,
            attention: true,
            bell: true,
            failed: true,
            dead: true,
            messaging_badge: None,
            remote: None,
            stale: false,
        };
        assert_eq!(
            all.stack(),
            vec![BadgeKind::Dead, BadgeKind::Failed, BadgeKind::Attention]
        );
        let running = TerminalBadges {
            running: true,
            ..TerminalBadges::default()
        };
        assert_eq!(running.stack(), vec![BadgeKind::Running]);
        let bell = TerminalBadges {
            bell: true,
            attention: false,
            ..TerminalBadges::default()
        };
        assert_eq!(bell.stack(), vec![BadgeKind::Bell]);
    }

    #[test]
    fn elision_margin_counts_the_attention_badge() {
        let b = TerminalBadges {
            attention: true,
            ..TerminalBadges::default()
        };
        assert_eq!(elision_margin_for(b), 40);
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

    #[test]
    fn attention_bar_shows_on_an_inactive_waiting_row_only() {
        let waiting = TerminalBadges {
            attention: true,
            ..TerminalBadges::default()
        };
        let idle = item().with_badges(waiting);
        let bar = idle
            .attention_bar_rect()
            .expect("bar on an idle waiting row");
        assert_eq!(bar.width, 3.0);
        // Both ends of both edges sit inside the rounded row, so the bar never
        // overhangs the corners.
        for point in [
            (bar.x, bar.y),
            (bar.x, bar.bottom()),
            (bar.right(), bar.y),
            (bar.right(), bar.bottom()),
        ] {
            assert!(idle.hit_test(point), "bar corner {point:?} outside the row");
        }
        let active = item()
            .with_badges(waiting)
            .with_state(InteractionState::Active);
        assert!(active.attention_bar_rect().is_none());
        assert!(item().attention_bar_rect().is_none());
    }

    #[test]
    fn badge_rects_march_left_from_the_padding() {
        let b = TerminalBadges {
            dead: true,
            attention: true,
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
            attention: true,
            viewer_unseen: true,
            ..Default::default()
        };
        assert_eq!(
            b.stack(),
            vec![BadgeKind::Attention, BadgeKind::ViewerOpened]
        );
        let only = TerminalBadges {
            viewer_unseen: true,
            ..Default::default()
        };
        assert_eq!(only.stack(), vec![BadgeKind::ViewerOpened]);
        assert_eq!(elision_margin_for(only), 40);
    }
}
