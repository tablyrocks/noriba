//! One terminal row inside a ProjectNode's expanded subtree
//! (spec §3.2 #5). Idle is chrome-free; Hover washes mint; Active is
//! the sky-tinted selected row from spec §6.5.
//!
//! `Radius::Sm` (16px) rather than `Radius::Full`: at 34px tall a full
//! pill would read as a button, and this is a list row.

use crate::primitives::{InteractionState, Rect, hit_test_rounded_rect};
use crate::tokens::Radius;

// `resolve_look` (below) is the only consumer of these three tokens. It is
// itself gated to `cfg(any(test, target_os = "windows"))` — mirror that here
// so the imports don't trip `unused_imports` on a non-Windows, non-test build.
#[cfg(any(test, target_os = "windows"))]
use crate::tokens::{Palette, Rgb, TextStyle};

/// v0.4.6: which badges to render at the right edge of a
/// `TerminalListItem`. Rendered right-to-left in priority order:
/// DEAD, Failed, Bell, Hourglass (outermost to innermost). The
/// `spinner` field name is kept for its badge-slot semantics — it
/// occupies the innermost 16px slot regardless of what glyph draws
/// there — even though the v0.4.6 revision swapped the animated
/// `Spinner` primitive for a static `IconName::Hourglass`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TerminalBadges {
    pub spinner: bool,
    pub bell: bool,
    pub failed: bool,
    pub dead: bool,
}

/// Base middle-elision margin (20px, the v0.4.4 bell-only reduction)
/// plus 20px per visible badge (16px icon + 4px gap).
pub fn elision_margin_for(b: TerminalBadges) -> u32 {
    const BASE: u32 = 20;
    const PER_BADGE: u32 = 20;
    let n = [b.spinner, b.bell, b.failed, b.dead]
        .iter()
        .filter(|v| **v)
        .count() as u32;
    BASE + n * PER_BADGE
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
        if !self.has_unread_bell {
            return None;
        }
        let size = 16.0;
        Some(Rect::new(
            self.rect.right() - Self::PAD_X - size,
            self.rect.y + (self.rect.height - size) / 2.0,
            size,
            size,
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
///
/// Pure — no D2D type touches this — but its only callers are `mod tests`
/// and the Windows-only `draw` impl in `win_impl`, so it is compiled only
/// where one of those exists; otherwise it is dead code under `-D warnings`.
#[cfg(any(test, target_os = "windows"))]
struct RowLook {
    fill: Option<(Rgb, f32)>,
    stroke: Option<(Rgb, f32)>,
    text_color: Rgb,
    text_style: TextStyle,
    alpha: f32,
}

#[cfg(any(test, target_os = "windows"))]
fn resolve_look(state: InteractionState, palette: &Palette) -> RowLook {
    match state {
        // Active wins over everything else: selection must stay
        // legible while the mouse is also over the row.
        InteractionState::Active => RowLook {
            fill: Some((palette.surface_sky_subtle, 1.0)),
            stroke: Some((palette.secondary_sky_soft, 1.0)),
            text_color: palette.on_teal,
            text_style: TextStyle::LabelLg,
            alpha: 1.0,
        },
        InteractionState::Hover => RowLook {
            fill: Some((palette.surface_mint_subtle, 0.6)),
            stroke: None,
            text_color: palette.on_surface,
            text_style: TextStyle::LabelMd,
            alpha: 1.0,
        },
        InteractionState::Pressed => RowLook {
            fill: Some((palette.surface_mint_subtle, 0.8)),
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
        let palette = Palette::mint_and_sky_studio_light();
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
        let palette = Palette::mint_and_sky_studio_light();
        let idle = resolve_look(InteractionState::Idle, &palette);
        let active = resolve_look(InteractionState::Active, &palette);
        assert_ne!(active.text_color, idle.text_color);
        assert_ne!(active.text_style, idle.text_style);
    }

    #[test]
    fn pressed_fill_alpha_is_greater_than_hover() {
        let palette = Palette::mint_and_sky_studio_light();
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
        let palette = Palette::mint_and_sky_studio_light();
        let disabled = resolve_look(InteractionState::Disabled, &palette);
        let idle = resolve_look(InteractionState::Idle, &palette);
        assert!(disabled.alpha < 1.0);
        assert_eq!(idle.alpha, 1.0);
    }

    #[test]
    fn active_is_the_only_state_with_a_stroke() {
        let palette = Palette::mint_and_sky_studio_light();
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
            spinner: false,
            bell: false,
            failed: false,
            dead: false,
        };
        let one = TerminalBadges {
            spinner: true,
            bell: false,
            failed: false,
            dead: false,
        };
        let three = TerminalBadges {
            spinner: true,
            bell: true,
            failed: true,
            dead: false,
        };
        assert!(elision_margin_for(one) > elision_margin_for(none));
        assert!(elision_margin_for(three) > elision_margin_for(one));
    }

    #[test]
    fn elision_margin_base_when_no_badges_visible() {
        let none = TerminalBadges {
            spinner: false,
            bell: false,
            failed: false,
            dead: false,
        };
        // base margin = 20px per v0.4.4
        assert_eq!(elision_margin_for(none), 20);
    }

    #[test]
    fn elision_margin_adds_20_per_badge() {
        // 16px icon + 4px gap = 20px per badge
        let one = TerminalBadges {
            spinner: true,
            bell: false,
            failed: false,
            dead: false,
        };
        assert_eq!(elision_margin_for(one), 40);
        let two = TerminalBadges {
            spinner: true,
            bell: true,
            failed: false,
            dead: false,
        };
        assert_eq!(elision_margin_for(two), 60);
    }

    #[test]
    fn with_badges_mirrors_bell_onto_has_unread_bell() {
        let i = TerminalListItem::new(Rect::new(0.0, 0.0, 220.0, TerminalListItem::HEIGHT_PX), "x")
            .with_badges(TerminalBadges {
                spinner: false,
                bell: true,
                failed: false,
                dead: false,
            });
        assert!(i.has_unread_bell);
        assert!(i.badges.bell);
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::legacy::{legacy, legacy_ctx};
    use crate::primitives::{FocusRing, Icon, IconName, RoundedRect, StrokeSpec, Text};
    use crate::ui_fonts::UiFonts;
    use noriba_render::Canvas;

    impl TerminalListItem {
        pub fn draw(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
            let ctx = legacy_ctx(canvas);
            let look = resolve_look(self.state, palette);

            if look.fill.is_some() || look.stroke.is_some() {
                legacy(
                    canvas,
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
                    .draw(&ctx),
                );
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
            legacy(
                canvas,
                Text::new(
                    text_rect,
                    self.name.clone(),
                    look.text_style,
                    look.text_color,
                )
                .with_alpha(look.alpha)
                .draw(&ctx, fonts.legacy()),
            );

            self.draw_badges(canvas, fonts, palette);

            if self.state == InteractionState::Focused {
                legacy(
                    canvas,
                    FocusRing::new(self.rect, Self::RADIUS).draw(&ctx, palette),
                );
            }
        }

        /// v0.4.6: right-to-left badge stack — DEAD, Failed, Bell,
        /// Hourglass (outermost to innermost) — each occupying a 16px
        /// icon + 4px gap slot, matching `elision_margin_for`'s
        /// per-badge accounting. The Hourglass replaced the animated
        /// `Spinner` primitive in the v0.4.6 revision.
        fn draw_badges(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
            let ctx = legacy_ctx(canvas);
            const ICON_SIZE: f32 = 16.0;
            const GAP: f32 = 4.0;
            let cy = self.rect.y + self.rect.height / 2.0;
            let mut right = self.rect.right() - Self::PAD_X;

            if self.badges.dead {
                let r = Rect::new(
                    right - ICON_SIZE,
                    cy - ICON_SIZE / 2.0,
                    ICON_SIZE,
                    ICON_SIZE,
                );
                legacy(
                    canvas,
                    Icon::new(r, IconName::Close, ICON_SIZE, palette.outline)
                        .draw(&ctx, fonts.legacy()),
                );
                right -= ICON_SIZE + GAP;
            }
            if self.badges.failed {
                let r = Rect::new(
                    right - ICON_SIZE,
                    cy - ICON_SIZE / 2.0,
                    ICON_SIZE,
                    ICON_SIZE,
                );
                legacy(
                    canvas,
                    Icon::new(r, IconName::Failed, ICON_SIZE, palette.danger)
                        .draw(&ctx, fonts.legacy()),
                );
                right -= ICON_SIZE + GAP;
            }
            if self.badges.bell {
                let r = Rect::new(
                    right - ICON_SIZE,
                    cy - ICON_SIZE / 2.0,
                    ICON_SIZE,
                    ICON_SIZE,
                );
                legacy(
                    canvas,
                    Icon::new(r, IconName::Bell, ICON_SIZE, Rgb::new(0xF5, 0x9E, 0x0B))
                        .draw(&ctx, fonts.legacy()),
                );
                right -= ICON_SIZE + GAP;
            }
            if self.badges.spinner {
                let r = Rect::new(
                    right - ICON_SIZE,
                    cy - ICON_SIZE / 2.0,
                    ICON_SIZE,
                    ICON_SIZE,
                );
                // Blue-500 matches `STATUS_RUNNING_COLOR` / the MainTerminal
                // header's Running label — keeps the "command in flight"
                // semantic color consistent across every surface, and
                // reads clearly on both the sky-tinted active row and the
                // idle chrome-free row without needing a per-state tweak.
                legacy(
                    canvas,
                    Icon::new(
                        r,
                        IconName::Hourglass,
                        ICON_SIZE,
                        Rgb::new(0x3B, 0x82, 0xF6),
                    )
                    .draw(&ctx, fonts.legacy()),
                );
            }
        }
    }
}
