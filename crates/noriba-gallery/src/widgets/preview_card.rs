//! A miniature terminal preview (spec §3.2 #10). Dark card, a 28px
//! header strip carrying the session name and a close button, a 0.45x
//! grid below it, and — while active — a teal→sky→mint accent bar
//! floating near the bottom edge.
//!
//! The accent bar is inset from the card's rounded corners rather than
//! spanning the full width: at `Radius::Default` (20px) a full-bleed bar
//! would be clipped into a wedge at each end.

use crate::primitives::{IconName, InteractionState, Rect, hit_test_rounded_rect};
use crate::tokens::{Radius, TextStyle};
use crate::widgets::{
    IconButton, IconButtonSize, IconButtonVariant, TerminalBackdrop, TerminalBadges,
};

// `resolve_border` (below) is the only consumer of `StrokeSpec` + `Palette`
// in this half of the file. It is itself gated to
// `cfg(any(test, target_os = "windows"))` — mirror that here so the
// imports don't trip `unused_imports` on a non-Windows, non-test build.
#[cfg(any(test, target_os = "windows"))]
use crate::primitives::StrokeSpec;
#[cfg(any(test, target_os = "windows"))]
use crate::tokens::Palette;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewCardHit {
    /// Anywhere on the card that isn't the close button — P3 maps this
    /// to "make this terminal active".
    Card,
    Close,
}

/// Status colors reused by `MainTerminalContainer`'s header
/// `StatusLabel` and by v0.4.6 completion toasts. Originally introduced
/// alongside the `PreviewCard` status overlay strip, which was removed
/// in the v0.4.6 revision so the strip never occludes terminal output;
/// the color constants stay here because their remaining consumers still
/// want a single source of truth for "running / success / failure" hues.
pub const STATUS_RUNNING_COLOR: (u8, u8, u8, u8) = (0x3B, 0x82, 0xF6, 0xFF); // blue-500
pub const STATUS_SUCCESS_COLOR: (u8, u8, u8, u8) = (0x22, 0xC5, 0x5E, 0xFF); // green-500
pub const STATUS_FAILED_COLOR: (u8, u8, u8, u8) = (0xEF, 0x44, 0x44, 0xFF); // red-500

#[derive(Debug, Clone)]
pub struct PreviewCard {
    pub rect: Rect,
    pub session_name: String,
    pub state: InteractionState,
    pub is_dead: bool,
    pub has_unread_bell: bool,
    /// v0.4.6: unified badge stack (spinner + failed here; `dead`/`bell`
    /// are mirrored onto the legacy fields above by `with_badges` so the
    /// existing `dead_badge_rect` / `unread_bell_rect` text+icon treatments
    /// keep working unchanged).
    pub badges: TerminalBadges,
    /// Explicit accent-bar alpha override (P3 Task 13's `GradientBarAnim`
    /// hands this in mid-transition). `None` falls back to the old
    /// discrete rule — 1.0 while `state == Active`, 0.0 otherwise — so
    /// every caller that never calls `with_gradient_alpha` (the gallery
    /// bin, this module's own tests) keeps its exact pre-Task-13 look.
    gradient_alpha: Option<f32>,
}

impl PreviewCard {
    /// Fixed card height (spec §4.3).
    pub const HEIGHT_PX: f32 = 112.0;
    pub const HEADER_HEIGHT_PX: f32 = 28.0;
    pub const HEADER_PAD_X: f32 = 10.0;
    pub const GRADIENT_BAR_HEIGHT_PX: f32 = 4.0;
    pub const GRADIENT_BAR_INSET_X: f32 = 16.0;
    pub const GRADIENT_BAR_BOTTOM_GAP: f32 = 6.0;
    pub const DEAD_BADGE_WIDTH: f32 = 42.0;
    pub const DEAD_BADGE_HEIGHT: f32 = 18.0;
    pub const RADIUS: Radius = Radius::Default;
    pub const NAME_STYLE: TextStyle = TextStyle::LabelSm;

    pub fn new(rect: Rect, session_name: impl Into<String>) -> Self {
        Self {
            rect,
            session_name: session_name.into(),
            state: InteractionState::Idle,
            is_dead: false,
            has_unread_bell: false,
            badges: TerminalBadges::default(),
            gradient_alpha: None,
        }
    }

    pub fn with_state(mut self, state: InteractionState) -> Self {
        self.state = state;
        self
    }

    pub fn with_dead(mut self, is_dead: bool) -> Self {
        self.is_dead = is_dead;
        self
    }

    pub fn with_unread_bell(mut self, has_unread_bell: bool) -> Self {
        self.has_unread_bell = has_unread_bell;
        self
    }

    /// v0.4.6: sets the full badge stack at once. Also mirrors
    /// `badges.dead` / `badges.bell` onto `is_dead` / `has_unread_bell` so
    /// the existing (pre-v0.4.6) DEAD text badge and bell icon geometry
    /// stay driven by a single source of truth.
    pub fn with_badges(mut self, badges: TerminalBadges) -> Self {
        self.is_dead = badges.dead;
        self.has_unread_bell = badges.bell;
        self.badges = badges;
        self
    }

    /// Drive the accent bar's alpha from an animation rather than the
    /// discrete `state == Active` rule — 0.0..1.0, clamped. Used during
    /// an active-terminal transition so the outgoing card's bar can
    /// fade out even though its `state` has already flipped away from
    /// `Active` for this frame.
    pub fn with_gradient_alpha(mut self, alpha: f32) -> Self {
        self.gradient_alpha = Some(alpha.clamp(0.0, 1.0));
        self
    }

    fn effective_gradient_alpha(&self) -> f32 {
        self.gradient_alpha
            .unwrap_or(if self.state == InteractionState::Active {
                1.0
            } else {
                0.0
            })
    }

    pub fn header_rect(&self) -> Rect {
        Rect::new(
            self.rect.x,
            self.rect.y,
            self.rect.width,
            Self::HEADER_HEIGHT_PX,
        )
    }

    pub fn body_rect(&self) -> Rect {
        Rect::new(
            self.rect.x,
            self.rect.y + Self::HEADER_HEIGHT_PX,
            self.rect.width,
            (self.rect.height - Self::HEADER_HEIGHT_PX).max(0.0),
        )
    }

    /// `Some` while the accent bar has any visible alpha — normally
    /// only while the card is the active terminal (spec §3.2 #10 — the
    /// gradient bar IS the active affordance), but also mid-fade when
    /// `with_gradient_alpha` was used to animate a hand-off.
    pub fn gradient_bar_rect(&self) -> Option<Rect> {
        if self.effective_gradient_alpha() <= 0.0 {
            return None;
        }
        Some(Rect::new(
            self.rect.x + Self::GRADIENT_BAR_INSET_X,
            self.rect.bottom() - Self::GRADIENT_BAR_BOTTOM_GAP - Self::GRADIENT_BAR_HEIGHT_PX,
            (self.rect.width - Self::GRADIENT_BAR_INSET_X * 2.0).max(0.0),
            Self::GRADIENT_BAR_HEIGHT_PX,
        ))
    }

    pub fn dead_badge_rect(&self) -> Option<Rect> {
        if !self.is_dead {
            return None;
        }
        let close_r = self.close_button().rect;
        let right = close_r.x - 6.0;
        let top =
            self.header_rect().y + (self.header_rect().height - Self::DEAD_BADGE_HEIGHT) / 2.0;
        Some(Rect::new(
            right - Self::DEAD_BADGE_WIDTH,
            top,
            Self::DEAD_BADGE_WIDTH,
            Self::DEAD_BADGE_HEIGHT,
        ))
    }

    /// v0.4.6: right-to-left header badge order is DEAD, Failed, Bell,
    /// Hourglass (outermost to innermost) — matching `TerminalListItem`'s
    /// `draw_badges` priority. The Hourglass slot occupies the same
    /// geometry the animated `Spinner` primitive used before the v0.4.6
    /// revision; the `spinner_badge_rect` accessor name is kept for
    /// its badge-slot semantics.
    pub fn failed_badge_rect(&self) -> Option<Rect> {
        if !self.badges.failed {
            return None;
        }
        let close_r = self.close_button().rect;
        let right = if let Some(dead) = self.dead_badge_rect() {
            dead.x - 6.0
        } else {
            close_r.x - 6.0
        };
        let top = self.header_rect().y + (self.header_rect().height - 16.0) / 2.0;
        Some(Rect::new(right - 16.0, top, 16.0, 16.0))
    }

    pub fn unread_bell_rect(&self) -> Option<Rect> {
        if !self.has_unread_bell {
            return None;
        }
        let close_r = self.close_button().rect;
        let right = if let Some(failed) = self.failed_badge_rect() {
            failed.x - 6.0
        } else if let Some(badge) = self.dead_badge_rect() {
            badge.x - 6.0
        } else {
            close_r.x - 6.0
        };
        let top = self.header_rect().y + (self.header_rect().height - 16.0) / 2.0;
        Some(Rect::new(right - 16.0, top, 16.0, 16.0))
    }

    pub fn spinner_badge_rect(&self) -> Option<Rect> {
        if !self.badges.spinner {
            return None;
        }
        let close_r = self.close_button().rect;
        let right = if let Some(bell) = self.unread_bell_rect() {
            bell.x - 6.0
        } else if let Some(failed) = self.failed_badge_rect() {
            failed.x - 6.0
        } else if let Some(badge) = self.dead_badge_rect() {
            badge.x - 6.0
        } else {
            close_r.x - 6.0
        };
        let top = self.header_rect().y + (self.header_rect().height - 16.0) / 2.0;
        Some(Rect::new(right - 16.0, top, 16.0, 16.0))
    }

    /// Where the live grid (or fake backdrop) should be painted. The
    /// v0.4.6 revision dropped the header-status strip that used to
    /// shrink this rect from the top, so it is now always equal to
    /// `body_rect`; the method is kept as a distinct accessor because
    /// call sites (`paint_card_grid`, `backdrop`) still name the grid
    /// area independently of the header.
    pub fn grid_area_rect(&self) -> Rect {
        self.body_rect()
    }

    pub fn close_button(&self) -> IconButton {
        let header = self.header_rect();
        let dim = IconButtonSize::Sm.dim_px();
        IconButton::new(
            Rect::new(
                header.right() - Self::HEADER_PAD_X - dim,
                header.y + (header.height - dim) / 2.0,
                dim,
                dim,
            ),
            IconName::Close,
        )
        .with_size(IconButtonSize::Sm)
        .with_variant(IconButtonVariant::Ghost)
    }

    pub fn backdrop(&self) -> TerminalBackdrop {
        TerminalBackdrop::new(self.grid_area_rect(), TextStyle::LabelSm)
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<PreviewCardHit> {
        let close = self.close_button().rect;
        if hit_test_rounded_rect(&close, Radius::Full.px(close.height), point) {
            return Some(PreviewCardHit::Close);
        }
        if hit_test_rounded_rect(&self.rect, Self::RADIUS.px(self.rect.height), point) {
            return Some(PreviewCardHit::Card);
        }
        None
    }
}

/// Border treatment per state. Active gets the sky ring from the
/// mockup; hover warms the border to teal; idle is the quiet
/// terminal border.
///
/// Pure — no D2D type touches this — but its only callers are `mod tests`
/// and the Windows-only `draw` impl in `win_impl`, so it is compiled only
/// where one of those exists; otherwise it is dead code under `-D warnings`.
#[cfg(any(test, target_os = "windows"))]
fn resolve_border(state: InteractionState, palette: &Palette) -> StrokeSpec {
    match state {
        InteractionState::Active => StrokeSpec {
            color: palette.secondary_sky,
            alpha: 1.0,
            width_px: 2.0,
        },
        InteractionState::Hover | InteractionState::Pressed => StrokeSpec {
            color: palette.primary_teal_soft,
            alpha: 0.8,
            width_px: 1.0,
        },
        _ => StrokeSpec {
            color: palette.terminal_border,
            alpha: 1.0,
            width_px: 1.0,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> PreviewCard {
        PreviewCard::new(
            Rect::new(0.0, 0.0, 180.0, PreviewCard::HEIGHT_PX),
            "Next.js :3000",
        )
    }

    #[test]
    fn header_and_body_tile_the_card_without_overlap() {
        let c = card();
        assert_eq!(c.header_rect().y, c.rect.y);
        assert_eq!(c.header_rect().bottom(), c.body_rect().y);
        assert_eq!(c.body_rect().bottom(), c.rect.bottom());
    }

    #[test]
    fn close_button_sits_at_the_right_of_the_header() {
        let c = card();
        let b = c.close_button().rect;
        assert_eq!(b.right(), 180.0 - PreviewCard::HEADER_PAD_X);
        assert!(b.y >= c.header_rect().y);
        assert!(b.bottom() <= c.header_rect().bottom());
    }

    #[test]
    fn gradient_bar_appears_only_while_active() {
        assert!(card().gradient_bar_rect().is_none());
        assert!(
            card()
                .with_state(InteractionState::Hover)
                .gradient_bar_rect()
                .is_none()
        );
        assert!(
            card()
                .with_state(InteractionState::Active)
                .gradient_bar_rect()
                .is_some()
        );
    }

    #[test]
    fn gradient_bar_is_inset_clear_of_the_rounded_corners() {
        let c = card().with_state(InteractionState::Active);
        let bar = c.gradient_bar_rect().unwrap();
        let radius = PreviewCard::RADIUS.px(c.rect.height);
        assert!(bar.x >= c.rect.x);
        assert!(bar.right() <= c.rect.right());
        assert!(PreviewCard::GRADIENT_BAR_INSET_X < radius);
        assert_eq!(
            bar.bottom(),
            c.rect.bottom() - PreviewCard::GRADIENT_BAR_BOTTOM_GAP
        );
    }

    #[test]
    fn gradient_bar_visible_with_explicit_alpha_even_when_idle() {
        assert!(
            card()
                .with_gradient_alpha(0.5)
                .gradient_bar_rect()
                .is_some()
        );
    }

    #[test]
    fn gradient_bar_hidden_with_explicit_zero_alpha_even_when_active() {
        assert!(
            card()
                .with_state(InteractionState::Active)
                .with_gradient_alpha(0.0)
                .gradient_bar_rect()
                .is_none()
        );
    }

    #[test]
    fn gradient_alpha_clamps_to_0_1() {
        assert!(
            card()
                .with_gradient_alpha(5.0)
                .gradient_bar_rect()
                .is_some()
        );
        assert!(
            card()
                .with_gradient_alpha(-5.0)
                .gradient_bar_rect()
                .is_none()
        );
    }

    #[test]
    fn backdrop_fills_the_body() {
        let c = card();
        let b = c.backdrop();
        assert_eq!(b.rect, c.body_rect());
    }

    #[test]
    fn hit_test_prefers_close_then_card_then_misses() {
        let c = card();
        let b = c.close_button().rect;
        assert_eq!(
            c.hit_test((b.x + b.width / 2.0, b.y + b.height / 2.0)),
            Some(PreviewCardHit::Close)
        );
        assert_eq!(c.hit_test((60.0, 70.0)), Some(PreviewCardHit::Card));
        assert_eq!(c.hit_test((-5.0, 70.0)), None);
    }

    #[test]
    fn active_border_is_wider_than_idle() {
        let palette = Palette::mint_and_sky_studio_light();
        let active = resolve_border(InteractionState::Active, &palette);
        let idle = resolve_border(InteractionState::Idle, &palette);
        assert!(active.width_px > idle.width_px);
    }

    #[test]
    fn active_border_color_differs_from_idle() {
        let palette = Palette::mint_and_sky_studio_light();
        let active = resolve_border(InteractionState::Active, &palette);
        let idle = resolve_border(InteractionState::Idle, &palette);
        assert_ne!(active.color, idle.color);
    }

    #[test]
    fn hover_and_pressed_resolve_to_the_same_stroke() {
        let palette = Palette::mint_and_sky_studio_light();
        let hover = resolve_border(InteractionState::Hover, &palette);
        let pressed = resolve_border(InteractionState::Pressed, &palette);
        assert_eq!(hover.color, pressed.color);
        assert_eq!(hover.alpha, pressed.alpha);
        assert_eq!(hover.width_px, pressed.width_px);
    }

    #[test]
    fn idle_focused_and_disabled_resolve_to_the_same_stroke() {
        let palette = Palette::mint_and_sky_studio_light();
        let idle = resolve_border(InteractionState::Idle, &palette);
        let focused = resolve_border(InteractionState::Focused, &palette);
        let disabled = resolve_border(InteractionState::Disabled, &palette);
        assert_eq!(idle.color, focused.color);
        assert_eq!(idle.alpha, focused.alpha);
        assert_eq!(idle.width_px, focused.width_px);
        assert_eq!(idle.color, disabled.color);
        assert_eq!(idle.alpha, disabled.alpha);
        assert_eq!(idle.width_px, disabled.width_px);
    }

    #[test]
    fn dead_badge_rect_appears_only_when_dead_and_sits_left_of_close_button() {
        let mut c = card();
        assert!(c.dead_badge_rect().is_none());

        c = c.with_dead(true);
        let badge = c
            .dead_badge_rect()
            .expect("badge present when is_dead is true");
        let close = c.close_button().rect;

        assert_eq!(badge.width, PreviewCard::DEAD_BADGE_WIDTH);
        assert_eq!(badge.height, PreviewCard::DEAD_BADGE_HEIGHT);
        assert!(badge.right() < close.x);
        assert!(badge.y >= c.header_rect().y);
        assert!(badge.bottom() <= c.header_rect().bottom());
    }

    #[test]
    fn unread_bell_defaults_to_false() {
        let c = card();
        assert!(!c.has_unread_bell);
        assert!(c.unread_bell_rect().is_none());
    }

    #[test]
    fn unread_bell_builder_sets_flag_and_computes_rect() {
        let c = card().with_unread_bell(true);
        assert!(c.has_unread_bell);
        let bell = c.unread_bell_rect().expect("bell rect");
        assert_eq!(bell.width, 16.0);
        assert_eq!(bell.height, 16.0);
        let close = c.close_button().rect;
        assert!(bell.right() <= close.x);
    }
}

/// Pure geometry and badge-stack tests for the v0.4.6 header. The
/// original v0.4.6 status-overlay strip was removed in the v0.4.6
/// revision (the strip occluded terminal output — see the module docs);
/// what remains here is the `grid_area_rect == body_rect` invariant and
/// the extended header badge stack (DEAD > Failed > Bell > Hourglass).
#[cfg(test)]
mod v0_4_6_tests {
    use super::*;

    fn card() -> PreviewCard {
        PreviewCard::new(
            Rect::new(0.0, 0.0, 180.0, PreviewCard::HEIGHT_PX),
            "session",
        )
    }

    #[test]
    fn grid_area_rect_always_equals_body_rect() {
        let c = card();
        assert_eq!(c.grid_area_rect(), c.body_rect());
    }

    #[test]
    fn with_badges_mirrors_dead_and_bell_onto_legacy_fields() {
        let c = card().with_badges(TerminalBadges {
            spinner: false,
            bell: true,
            failed: false,
            dead: true,
        });
        assert!(c.is_dead);
        assert!(c.has_unread_bell);
        assert!(c.badges.dead);
        assert!(c.badges.bell);
    }

    #[test]
    fn failed_badge_sits_left_of_dead_badge() {
        let c = card().with_badges(TerminalBadges {
            spinner: false,
            bell: false,
            failed: true,
            dead: true,
        });
        let failed = c.failed_badge_rect().expect("failed badge present");
        let dead = c.dead_badge_rect().expect("dead badge present");
        assert!(failed.right() < dead.x);
    }

    #[test]
    fn spinner_badge_sits_left_of_bell_badge() {
        let c = card().with_badges(TerminalBadges {
            spinner: true,
            bell: true,
            failed: false,
            dead: false,
        });
        let spinner = c.spinner_badge_rect().expect("spinner badge present");
        let bell = c.unread_bell_rect().expect("bell badge present");
        assert!(spinner.right() < bell.x);
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::legacy::{legacy, legacy_ctx, to_bounds};
    use crate::primitives::{ElevationShadow, Icon, IconName, RoundedRect, Text};
    use crate::tokens::Rgb;
    use crate::ui_fonts::UiFonts;
    use noriba_render::{Canvas, GradientStop, Paint, Point};

    impl PreviewCard {
        fn draw_gradient_bar(
            &self,
            canvas: &mut dyn Canvas,
            palette: &Palette,
            bar: Rect,
            alpha: f32,
        ) {
            canvas.fill_rounded_rect(
                to_bounds(bar),
                bar.height / 2.0,
                &Paint::LinearGradient {
                    start: Point::new(bar.x, bar.y),
                    end: Point::new(bar.right(), bar.y),
                    stops: vec![
                        GradientStop {
                            offset: 0.0,
                            color: palette.primary_teal.with_alpha(alpha),
                        },
                        GradientStop {
                            offset: 0.5,
                            color: palette.secondary_sky.with_alpha(alpha),
                        },
                        GradientStop {
                            offset: 1.0,
                            color: palette.tertiary_mint.with_alpha(alpha),
                        },
                    ],
                },
            );
        }

        /// Shadow + card fill — everything painted BEFORE the body (real
        /// grid or fake backdrop). Split out so `noriba-gui`'s P3 draw
        /// walk can inject the real scaled grid between this and
        /// `draw_above_body`; see `MainTerminalContainer::draw_below_body`
        /// for the sibling split and why it exists.
        pub fn draw_below_body(
            &self,
            canvas: &mut dyn Canvas,
            _fonts: &UiFonts,
            palette: &Palette,
            glow: &ElevationShadow,
        ) {
            let ctx = legacy_ctx(canvas);
            legacy(canvas, glow.draw(&ctx, self.rect));
            legacy(
                canvas,
                RoundedRect {
                    rect: self.rect,
                    radius: Self::RADIUS,
                    fill: Some((palette.terminal_bg, 1.0)),
                    stroke: None,
                }
                .draw(&ctx),
            );
        }

        /// Header band + name + close button, hover wash, border, and the
        /// active accent bar — everything painted AFTER the body, over
        /// whatever grid `draw_below_body`'s caller drew in between.
        pub fn draw_above_body(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
            let ctx = legacy_ctx(canvas);
            // Header band + its contents, over the grid. Draws the
            // header strip WITHOUT square corners: clip to the strip,
            // then paint a rounded rect the size of the whole card, so
            // the card's own 20px corners survive at the top.
            crate::widgets::draw_clipped_header_band(
                canvas,
                self.rect,
                self.header_rect(),
                Self::RADIUS,
                palette.terminal_header,
            );
            let header = self.header_rect();
            let name_color = if self.state == InteractionState::Active {
                palette.primary_teal_soft
            } else {
                palette.terminal_fg
            };
            let lh = Self::NAME_STYLE.line_height_px();
            let close = self.close_button();
            let text_right = if let Some(spinner) = self.spinner_badge_rect() {
                spinner.x - Self::HEADER_PAD_X
            } else if let Some(bell) = self.unread_bell_rect() {
                bell.x - Self::HEADER_PAD_X
            } else if let Some(failed) = self.failed_badge_rect() {
                failed.x - Self::HEADER_PAD_X
            } else if let Some(badge) = self.dead_badge_rect() {
                badge.x - Self::HEADER_PAD_X
            } else {
                close.rect.x - Self::HEADER_PAD_X
            };
            legacy(
                canvas,
                Text::new(
                    Rect::new(
                        header.x + Self::HEADER_PAD_X,
                        header.y + (header.height - lh) / 2.0,
                        (text_right - (header.x + Self::HEADER_PAD_X)).max(0.0),
                        lh,
                    ),
                    self.session_name.clone(),
                    Self::NAME_STYLE,
                    name_color,
                )
                .draw(&ctx, fonts.legacy()),
            );
            close
                .with_tint(palette.terminal_fg)
                .draw(canvas, fonts, palette);

            if let Some(bell_rect) = self.unread_bell_rect() {
                legacy(
                    canvas,
                    Icon::new(bell_rect, IconName::Bell, 16.0, Rgb::new(0xF5, 0x9E, 0x0B))
                        .draw(&ctx, fonts.legacy()),
                );
            }

            if let Some(badge) = self.dead_badge_rect() {
                let red = Rgb::new(239, 68, 68);
                legacy(
                    canvas,
                    RoundedRect {
                        rect: badge,
                        radius: Radius::Xs,
                        fill: Some((red, 0.2)),
                        stroke: Some(StrokeSpec {
                            color: red,
                            alpha: 0.4,
                            width_px: 1.0,
                        }),
                    }
                    .draw(&ctx),
                );

                legacy(
                    canvas,
                    Text::new(
                        Rect::new(
                            badge.x,
                            badge.y + (badge.height - TextStyle::LabelXs.line_height_px()) / 2.0,
                            badge.width,
                            TextStyle::LabelXs.line_height_px(),
                        ),
                        "DEAD",
                        TextStyle::LabelXs,
                        red,
                    )
                    .centered()
                    .draw(&ctx, fonts.legacy()),
                );
            }

            if let Some(failed_rect) = self.failed_badge_rect() {
                legacy(
                    canvas,
                    Icon::new(failed_rect, IconName::Failed, 16.0, palette.danger)
                        .draw(&ctx, fonts.legacy()),
                );
            }

            if let Some(spinner_rect) = self.spinner_badge_rect() {
                // Blue-500 matches `STATUS_RUNNING_COLOR` / the MainTerminal
                // header's Running label. The card header sits on
                // `palette.terminal_header` (a dark strip), where the
                // previous subdued `on_surface_variant` treatment was
                // washing out — this saturated blue reads clearly on
                // both the dark header AND the light sidebar row so
                // both surfaces share one color.
                legacy(
                    canvas,
                    Icon::new(
                        spinner_rect,
                        IconName::Hourglass,
                        16.0,
                        Rgb::new(0x3B, 0x82, 0xF6),
                    )
                    .draw(&ctx, fonts.legacy()),
                );
            }

            // Hover wash — the mockup's `brightness-110`, approximated
            // as a low-alpha white veil (D2D has no brightness filter
            // outside an effect graph, which is too heavy per frame).
            if matches!(
                self.state,
                InteractionState::Hover | InteractionState::Pressed
            ) {
                legacy(
                    canvas,
                    RoundedRect {
                        rect: self.rect,
                        radius: Self::RADIUS,
                        fill: Some((palette.surface_card, 0.06)),
                        stroke: None,
                    }
                    .draw(&ctx),
                );
            }

            // Border, then the active accent bar on top of everything.
            legacy(
                canvas,
                RoundedRect {
                    rect: self.rect,
                    radius: Self::RADIUS,
                    fill: None,
                    stroke: Some(resolve_border(self.state, palette)),
                }
                .draw(&ctx),
            );
            if let Some(bar) = self.gradient_bar_rect() {
                self.draw_gradient_bar(canvas, palette, bar, self.effective_gradient_alpha());
            }
        }

        /// Convenience wrapper used by the gallery bin, which has no real
        /// grid to inject — it draws the same fake `TerminalBackdrop` P2
        /// always drew between the two halves.
        pub fn draw(
            &self,
            canvas: &mut dyn Canvas,
            fonts: &UiFonts,
            palette: &Palette,
            shadow: &ElevationShadow,
        ) {
            self.draw_below_body(canvas, fonts, palette, shadow);
            self.backdrop().draw(canvas, fonts, palette);
            self.draw_above_body(canvas, fonts, palette);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use noriba_render::{Bounds, DrawCmd, RecordingCanvas};

        #[test]
        fn gradient_bar_is_one_rounded_teal_sky_mint_gradient_fill() {
            let palette = Palette::mint_and_sky_studio_light();
            let card = PreviewCard::new(Rect::new(10.0, 20.0, 180.0, 120.0), "x");
            let bar = Rect::new(12.0, 136.0, 150.0, 3.0);
            let alpha = 0.37;
            let mut canvas = RecordingCanvas::new(1.0);

            card.draw_gradient_bar(&mut canvas, &palette, bar, alpha);

            assert_eq!(
                canvas.cmds,
                vec![DrawCmd::FillRoundedRect {
                    bounds: Bounds {
                        left: 12.0,
                        top: 136.0,
                        right: 162.0,
                        bottom: 139.0,
                    },
                    radius: 1.5,
                    paint: Paint::LinearGradient {
                        start: Point::new(12.0, 136.0),
                        end: Point::new(162.0, 136.0),
                        stops: vec![
                            GradientStop {
                                offset: 0.0,
                                color: palette.primary_teal.with_alpha(alpha),
                            },
                            GradientStop {
                                offset: 0.5,
                                color: palette.secondary_sky.with_alpha(alpha),
                            },
                            GradientStop {
                                offset: 1.0,
                                color: palette.tertiary_mint.with_alpha(alpha),
                            },
                        ],
                    },
                }]
            );
        }
    }
}
