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
use crate::widgets::status_badges::{BADGE_SIZE_PX, BadgeKind, draw_badge};
use crate::widgets::status_motion::{
    RIPPLE_BASE_RADIUS_PX, RowMotion, draw_ripple_circle, draw_spin_badge, ripple_color,
};
use noriba_render::Canvas;

/// The kind of attention/waiting state reported by a terminal or process (OSC 7501).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitKind {
    Permission, // ✋
    Question,   // ❓
    Auth,       // 🔑
    Done,       // ✅
    Error,      // ❌
}

/// Which status badges a terminal shows, at the right edge of a
/// `TerminalListItem` and in a `PreviewCard` header. Since v0.4.23 they
/// are color emoji drawn right to left: 👻 (dead), 🔺 (failed), ✋ (waiting for input),
/// 🔊 (unread bell), ⏳ (running), ⚙️ (a plain process, in the ⏳ slot). OSC 7501 expands ✋ to ✋ / ❓ / 🔑 / ✅ / ❌.
/// While a terminal waits, ⏳, ⚙️ and 🔊 are hidden (spec §3.2).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TerminalBadges {
    pub running: bool,
    /// #144: a plain running process (⚙️), shown only when nothing else runs or waits.
    pub process: bool,
    pub attention: Option<WaitKind>,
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
    /// Whether this terminal has any waiting / attention state.
    pub fn has_attention(&self) -> bool {
        self.attention.is_some()
    }

    /// The badges to draw, right to left. An attention badge hides ⏳ and 🔊
    /// (spec §3.2: a waiting terminal gets no bell badge, even for a bell that rang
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
        if let Some(kind) = self.attention {
            let badge = match kind {
                WaitKind::Permission => BadgeKind::Attention,
                WaitKind::Question => BadgeKind::AttentionQuestion,
                WaitKind::Auth => BadgeKind::AttentionAuth,
                WaitKind::Done => BadgeKind::AttentionDone,
                WaitKind::Error => BadgeKind::AttentionError,
            };
            out.push(badge);
        }
        if self.bell && self.attention.is_none() {
            out.push(BadgeKind::Bell);
        }
        if self.running && self.attention.is_none() {
            out.push(BadgeKind::Running);
        }
        if self.process && self.attention.is_none() && !self.running {
            out.push(BadgeKind::Process);
        }
        if self.viewer_unseen {
            out.push(BadgeKind::ViewerOpened);
        }
        out
    }
}

/// Width the badge stack takes from the row's text area: 20px per visible
/// badge (16px slot + 4px gap).
pub fn elision_margin_for(b: TerminalBadges) -> u32 {
    const PER_BADGE: u32 = 20;
    b.stack().len() as u32 * PER_BADGE
}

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
    /// #140: spin / ripple phases of this frame; None = static badges.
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
    /// The text area runs from `x + PAD_X` to `right - PAD_X` minus the
    /// badge stack. Left to right: the name (natural width, capped at what
    /// the trailing text leaves), the secondary text (all the room that is
    /// left, dropped when not even an ellipsis fits), the trailing text
    /// (natural width, flush with the area's right edge).
    pub fn text_layout(&self, measure: &dyn TextMeasure) -> RowTextLayout {
        let name_style = name_text_style(self.state);
        let small = TextStyle::LabelSm;
        let left = self.rect.x + Self::PAD_X;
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
        if !self.badges.has_attention() || self.state == InteractionState::Active {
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

    /// Inset rect and solid theme color for the accent bar at the left
    /// edge of a waiting row that is not the active one.
    pub fn colored_attention_bar(&self, palette: &Palette) -> Option<(Rect, Rgb)> {
        let rect = self.attention_bar_rect()?;
        let kind = self.badges.attention?;
        let color = match kind {
            WaitKind::Permission | WaitKind::Question | WaitKind::Auth => palette.attention,
            WaitKind::Done => palette.status_success,
            WaitKind::Error => palette.status_failed,
        };
        Some((rect, color))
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

        if let Some((bar, bar_color)) = self.colored_attention_bar(palette) {
            // A waiting row keeps its soft fill on hover too (no mint
            // wash), so the highlight never flickers under the mouse.
            RoundedRect {
                rect: self.rect,
                radius: Self::RADIUS,
                fill: self.attention_fill(palette),
                stroke: None,
            }
            .draw(canvas);
            RoundedRect {
                rect: bar,
                radius: Radius::Full,
                fill: Some((bar_color, 1.0)),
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

        self.draw_badges(canvas, fonts, palette);

        if self.state == InteractionState::Focused {
            FocusRing::new(self.rect, Self::RADIUS).draw(canvas, palette);
        }
    }

    /// Right-to-left badge stack (see `TerminalBadges::stack`),
    /// one 16px slot + 4px gap each, matching `elision_margin_for`.
    fn draw_badges(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
        use BadgeKind::*;
        let motion = self.motion.unwrap_or_default();
        let rects = self.badge_rects();
        for &(kind, rect) in &rects {
            match (kind, motion.spin) {
                (Running, Some(phase)) => draw_spin_badge(canvas, palette, rect, phase),
                _ => draw_badge(canvas, fonts, palette, rect, kind),
            }
        }
        let (Some(phase), Some(wait)) = (motion.ripple, self.badges.attention) else {
            return;
        };
        let is_att = |k: &BadgeKind| {
            matches!(
                k,
                Attention | AttentionQuestion | AttentionAuth | AttentionDone | AttentionError
            )
        };
        if let Some((_, r)) = rects.iter().find(|(k, _)| is_att(k)) {
            let c = (r.x + r.width / 2.0, r.y + r.height / 2.0);
            draw_ripple_circle(
                canvas,
                c,
                RIPPLE_BASE_RADIUS_PX,
                1.0,
                phase,
                ripple_color(wait, palette),
            );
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
            viewer_unseen: false,
            running: true,
            process: false,
            attention: None,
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
            process: false,
            attention: None,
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
            viewer_unseen: false,
            running: true,
            process: false,
            attention: None,
            bell: false,
            failed: false,
            dead: false,
            messaging_badge: None,
            remote: None,
            stale: false,
        };
        assert_eq!(elision_margin_for(one), 20);
        let two = TerminalBadges {
            viewer_unseen: false,
            running: true,
            process: false,
            attention: None,
            bell: true,
            failed: false,
            dead: false,
            messaging_badge: None,
            remote: None,
            stale: false,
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
    fn badge_stack_is_right_to_left_and_waiting_hides_running_and_bell() {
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
            attention: None,
            ..TerminalBadges::default()
        };
        assert_eq!(bell.stack(), vec![BadgeKind::Bell]);
    }

    #[test]
    fn elision_margin_counts_the_attention_badge() {
        let b = TerminalBadges {
            attention: Some(WaitKind::Permission),
            ..TerminalBadges::default()
        };
        assert_eq!(elision_margin_for(b), 20);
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
            attention: Some(WaitKind::Permission),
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
            attention: Some(WaitKind::Permission),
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
        assert_eq!(
            b.stack(),
            vec![BadgeKind::Attention, BadgeKind::ViewerOpened]
        );
        let only = TerminalBadges {
            viewer_unseen: true,
            ..Default::default()
        };
        assert_eq!(only.stack(), vec![BadgeKind::ViewerOpened]);
        assert_eq!(elision_margin_for(only), 20);
    }

    #[test]
    fn wait_kind_emits_corresponding_badge_and_hides_running_and_bell() {
        let mut b = TerminalBadges {
            running: true,
            bell: true,
            attention: Some(WaitKind::Question),
            ..Default::default()
        };
        let s = b.stack();
        assert!(s.contains(&BadgeKind::AttentionQuestion));
        assert!(!s.contains(&BadgeKind::Running));
        assert!(!s.contains(&BadgeKind::Bell));

        b.attention = Some(WaitKind::Done);
        assert!(b.stack().contains(&BadgeKind::AttentionDone));
    }

    #[test]
    fn item_shows_colored_accent_bar_and_fill_for_wait_kinds() {
        let mut item = item();
        let p = Palette::cool_dark();

        item.badges.attention = Some(WaitKind::Done);
        assert!(item.attention_bar_rect().is_some());
        let (bar, bar_color) = item.colored_attention_bar(&p).unwrap();
        assert_eq!(bar, item.attention_bar_rect().unwrap());
        assert_eq!(bar_color, p.status_success);
        assert_eq!(item.attention_fill(&p), Some((p.status_success, 0.15)));

        item.badges.attention = Some(WaitKind::Error);
        let (_, bar_color_err) = item.colored_attention_bar(&p).unwrap();
        assert_eq!(bar_color_err, p.status_failed);
        assert_eq!(item.attention_fill(&p), Some((p.status_failed, 0.15)));

        item.badges.attention = Some(WaitKind::Permission);
        let (_, bar_color_perm) = item.colored_attention_bar(&p).unwrap();
        assert_eq!(bar_color_perm, p.attention);
        assert_eq!(item.attention_fill(&p), Some((p.attention_soft, 1.0)));

        item.badges.attention = Some(WaitKind::Question);
        let (_, bar_color_q) = item.colored_attention_bar(&p).unwrap();
        assert_eq!(bar_color_q, p.attention);
        assert_eq!(item.attention_fill(&p), Some((p.attention_soft, 1.0)));

        item.badges.attention = Some(WaitKind::Auth);
        let (_, bar_color_auth) = item.colored_attention_bar(&p).unwrap();
        assert_eq!(bar_color_auth, p.attention);
        assert_eq!(item.attention_fill(&p), Some((p.attention_soft, 1.0)));

        // Active row must suppress attention bar and fill, retaining active styling
        let active = item.with_state(InteractionState::Active);
        assert!(active.colored_attention_bar(&p).is_none());
        assert!(active.attention_fill(&p).is_none());
    }

    #[test]
    fn draw_renders_colored_fill_and_accent_bar_for_wait_kinds() {
        use noriba_render::{Bounds, DrawCmd, FakeFontLoader, Paint, RecordingCanvas};
        use std::rc::Rc;

        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
        let palette = Palette::cool_dark();

        // Test Done: soft green fill (alpha 0.15) and solid green accent bar (alpha 1.0)
        let done_item = item().with_badges(TerminalBadges {
            attention: Some(WaitKind::Done),
            ..Default::default()
        });
        let mut canvas = RecordingCanvas::new(1.0);
        done_item.draw(&mut canvas, &fonts, &palette);

        let fills: Vec<(Bounds, noriba_render::Color)> = canvas
            .cmds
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

        assert!(fills.len() >= 2);
        assert_eq!(fills[0].0, Bounds::from(done_item.rect));
        assert_eq!(fills[0].1, palette.status_success.with_alpha(0.15));
        let bar_rect = done_item.attention_bar_rect().unwrap();
        assert_eq!(fills[1].0, Bounds::from(bar_rect));
        assert_eq!(fills[1].1, palette.status_success.with_alpha(1.0));

        // Test Error: soft red fill (alpha 0.15) and solid red accent bar (alpha 1.0)
        let error_item = item().with_badges(TerminalBadges {
            attention: Some(WaitKind::Error),
            ..Default::default()
        });
        let mut canvas_err = RecordingCanvas::new(1.0);
        error_item.draw(&mut canvas_err, &fonts, &palette);

        let err_fills: Vec<(Bounds, noriba_render::Color)> = canvas_err
            .cmds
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

        assert!(err_fills.len() >= 2);
        assert_eq!(err_fills[0].0, Bounds::from(error_item.rect));
        assert_eq!(err_fills[0].1, palette.status_failed.with_alpha(0.15));
        let bar_err_rect = error_item.attention_bar_rect().unwrap();
        assert_eq!(err_fills[1].0, Bounds::from(bar_err_rect));
        assert_eq!(err_fills[1].1, palette.status_failed.with_alpha(1.0));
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
                attention: Some(WaitKind::Permission),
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
                attention: Some(WaitKind::Permission),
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
