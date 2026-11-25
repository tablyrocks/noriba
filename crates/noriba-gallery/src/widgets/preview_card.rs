//! A miniature terminal preview (spec §3.2 #10). Dark card, a 28px
//! header strip carrying the session name and a close button, a 0.45x
//! grid below it, and — while active — a teal→sky→mint accent bar
//! floating near the bottom edge.
//!
//! The accent bar is inset from the card's rounded corners rather than
//! spanning the full width: at `Radius::Default` (20px) a full-bleed bar
//! would be clipped into a wedge at each end.

use crate::primitives::{
    ElevationShadow, IconName, InteractionState, Rect, RoundedRect, StrokeSpec, Text,
    hit_test_rounded_rect,
};
use crate::tokens::{Palette, Radius, Rgb, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::status_badges::{
    BADGE_SIZE_PX, BadgeKind, DotSurface, STATUS_DOT_PX, StatusDot, draw_mark, draw_status_dot,
};
use crate::widgets::status_motion::{DotMotion, MotionPhase};
use crate::widgets::{
    IconButton, IconButtonSize, IconButtonVariant, TerminalBackdrop, TerminalBadges,
};
use noriba_render::{Bounds, Canvas, GradientStop, Paint, Point};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewCardHit {
    /// Anywhere on the card that isn't the close button — P3 maps this
    /// to "make this terminal active".
    Card,
    Close,
}

/// Role of a session status color; resolved against the palette when drawn
/// (the status code that picks it has no palette). Reused by
/// `MainTerminalContainer`'s header `StatusLabel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    Running,
    Success,
    Failed,
    Waiting,
    /// #158 (R10): a plain process's label, grey like `StatusDot::Process`,
    /// so blue means agent work on every surface.
    Neutral,
}

impl StatusTone {
    pub fn color(self, palette: &Palette) -> Rgb {
        match self {
            StatusTone::Running => palette.status_running,
            StatusTone::Success => palette.status_success,
            StatusTone::Failed => palette.status_failed,
            StatusTone::Waiting => palette.attention,
            StatusTone::Neutral => StatusDot::Process.color(palette, DotSurface::Panel),
        }
    }

    /// The tone's color on `on`: the `_on_header` variants keep 3:1 on the
    /// always-dark terminal header (#158).
    pub fn color_on(self, palette: &Palette, on: DotSurface) -> Rgb {
        match on {
            DotSurface::Panel => self.color(palette),
            DotSurface::TerminalHeader => match self {
                StatusTone::Running => palette.status_running_on_header,
                StatusTone::Success => palette.status_success_on_header,
                StatusTone::Failed => palette.status_failed_on_header,
                StatusTone::Waiting => palette.attention_on_header,
                StatusTone::Neutral => StatusDot::Process.color(palette, on),
            },
        }
    }
}

#[derive(Debug, Clone)]
pub struct PreviewCard {
    pub rect: Rect,
    pub session_name: String,
    pub state: InteractionState,
    pub is_dead: bool,
    pub has_unread_bell: bool,
    /// Unified badge stack, the single source of truth for the header
    /// badges. `with_badges` / `with_dead` / `with_unread_bell` keep the
    /// legacy `is_dead` / `has_unread_bell` fields above in sync.
    pub badges: TerminalBadges,
    /// #87: a remote card has no ✕ (the terminal is not ours to close).
    closable: bool,
    /// Explicit accent-bar alpha override (P3 Task 13's `GradientBarAnim`
    /// hands this in mid-transition). `None` falls back to the old
    /// discrete rule — 1.0 while `state == Active`, 0.0 otherwise — so
    /// every caller that never calls `with_gradient_alpha` (the gallery
    /// bin, this module's own tests) keeps its exact pre-Task-13 look.
    gradient_alpha: Option<f32>,
    /// #158: bounce phase of an appealing status dot; `None` = a still dot.
    motion: Option<MotionPhase>,
}

impl PreviewCard {
    /// Fixed card height (spec §4.3).
    pub const HEIGHT_PX: f32 = 112.0;
    pub const HEADER_HEIGHT_PX: f32 = 28.0;
    pub const HEADER_PAD_X: f32 = 10.0;
    pub const GRADIENT_BAR_HEIGHT_PX: f32 = 4.0;
    pub const GRADIENT_BAR_INSET_X: f32 = 16.0;
    pub const GRADIENT_BAR_BOTTOM_GAP: f32 = 6.0;
    pub const RADIUS: Radius = Radius::Default;
    pub const NAME_STYLE: TextStyle = TextStyle::LabelSm;
    /// Gap between the status dot and the name; the dot's slot is reserved without a dot so names align.
    pub const STATUS_GAP_PX: f32 = 8.0;

    pub fn new(rect: Rect, session_name: impl Into<String>) -> Self {
        Self {
            rect,
            session_name: session_name.into(),
            state: InteractionState::Idle,
            is_dead: false,
            has_unread_bell: false,
            badges: TerminalBadges::default(),
            closable: true,
            gradient_alpha: None,
            motion: None,
        }
    }

    pub fn with_state(mut self, state: InteractionState) -> Self {
        self.state = state;
        self
    }

    /// #87: `false` hides the ✕ and its hit area; the badges then use its slot.
    pub fn with_closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    pub fn is_closable(&self) -> bool {
        self.closable
    }

    pub fn with_dead(mut self, is_dead: bool) -> Self {
        self.is_dead = is_dead;
        self.badges.dead = is_dead;
        self
    }

    pub fn with_unread_bell(mut self, has_unread_bell: bool) -> Self {
        self.has_unread_bell = has_unread_bell;
        self.badges.bell = has_unread_bell;
        self
    }

    /// v0.4.6: sets the full badge stack at once. Also mirrors
    /// `badges.dead` / `badges.bell` onto the legacy `is_dead` /
    /// `has_unread_bell` fields.
    pub fn with_badges(mut self, badges: TerminalBadges) -> Self {
        self.is_dead = badges.dead;
        self.has_unread_bell = badges.bell;
        self.badges = badges;
        self
    }

    /// #158: the bounce phase of this frame; only an appealing dot (Waiting, Done, Error) hops.
    pub fn with_motion(mut self, motion: Option<MotionPhase>) -> Self {
        self.motion = motion;
        self
    }

    /// Centre of the status dot, left of the name in the header; `None` without a dot.
    pub fn status_dot_center(&self) -> Option<(f32, f32)> {
        self.badges.status_dot()?;
        let header = self.header_rect();
        Some((
            header.x + Self::HEADER_PAD_X + STATUS_DOT_PX / 2.0,
            header.y + header.height / 2.0,
        ))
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

    /// v0.4.23: header mark slots right to left from the close button
    /// (16px each, 6px apart; see `TerminalBadges::stack`).
    pub fn badge_rects(&self) -> Vec<(BadgeKind, Rect)> {
        let header = self.header_rect();
        let top = header.y + (header.height - BADGE_SIZE_PX) / 2.0;
        let close = self.close_button().rect;
        let mut right = if self.closable {
            close.x - 6.0
        } else {
            close.right()
        };
        self.badges
            .stack()
            .into_iter()
            .map(|kind| {
                let r = Rect::new(right - BADGE_SIZE_PX, top, BADGE_SIZE_PX, BADGE_SIZE_PX);
                right = r.x - 6.0;
                (kind, r)
            })
            .collect()
    }

    pub fn badge_rect(&self, kind: BadgeKind) -> Option<Rect> {
        self.badge_rects()
            .into_iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, r)| r)
    }

    pub fn dead_badge_rect(&self) -> Option<Rect> {
        self.badge_rect(BadgeKind::Dead)
    }

    pub fn unread_bell_rect(&self) -> Option<Rect> {
        self.badge_rect(BadgeKind::Bell)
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
        if self.closable && hit_test_rounded_rect(&close, Radius::Full.px(close.height), point) {
            return Some(PreviewCardHit::Close);
        }
        if hit_test_rounded_rect(&self.rect, Self::RADIUS.px(self.rect.height), point) {
            return Some(PreviewCardHit::Card);
        }
        None
    }
}

/// Border treatment per state. Active gets the secondary ring; hover warms
/// the border to `primary_soft`; idle is the quiet terminal border. A wait does not
/// touch the border (#158): the status dot says it.
fn resolve_border(state: InteractionState, palette: &Palette) -> StrokeSpec {
    match state {
        InteractionState::Active => StrokeSpec {
            color: palette.secondary,
            alpha: 1.0,
            width_px: 2.0,
        },
        InteractionState::Hover | InteractionState::Pressed => StrokeSpec {
            color: palette.primary_soft,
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

/// Session name colour per state. The active card's name is drawn in
/// `terminal_accent_1` — the accent role made for the terminal surface,
/// so it stays readable on `terminal_header` in every theme (the
/// `terminal_accent_1` / `terminal_header` contrast pair proves it);
/// `primary_soft` is a dark tint in the dark themes and vanished there.
/// Every other state uses the plain `terminal_fg`.
fn resolve_name_color(state: InteractionState, palette: &Palette) -> Rgb {
    if state == InteractionState::Active {
        palette.terminal_accent_1
    } else {
        palette.terminal_fg
    }
}

impl PreviewCard {
    fn draw_gradient_bar(&self, canvas: &mut dyn Canvas, palette: &Palette, bar: Rect, alpha: f32) {
        canvas.fill_rounded_rect(
            Bounds::from(bar),
            bar.height / 2.0,
            &Paint::LinearGradient {
                start: Point::new(bar.x, bar.y),
                end: Point::new(bar.right(), bar.y),
                stops: vec![
                    GradientStop {
                        offset: 0.0,
                        color: palette.primary.with_alpha(alpha),
                    },
                    GradientStop {
                        offset: 0.5,
                        color: palette.secondary.with_alpha(alpha),
                    },
                    GradientStop {
                        offset: 1.0,
                        color: palette.tertiary.with_alpha(alpha),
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
        glow.draw(canvas, self.rect);
        RoundedRect {
            rect: self.rect,
            radius: Self::RADIUS,
            fill: Some((palette.terminal_bg, 1.0)),
            stroke: None,
        }
        .draw(canvas);
    }

    /// Header band + name + close button, hover wash, border, and the
    /// active accent bar — everything painted AFTER the body, over
    /// whatever grid `draw_below_body`'s caller drew in between.
    pub fn draw_above_body(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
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
        let name_color = resolve_name_color(self.state, palette);
        let lh = Self::NAME_STYLE.line_height_px();
        let close = self.close_button();
        let name_left = header.x + Self::HEADER_PAD_X + STATUS_DOT_PX + Self::STATUS_GAP_PX;
        let text_right = self.badge_rects().last().map_or(
            if self.closable {
                close.rect.x
            } else {
                close.rect.right()
            },
            |(_, r)| r.x,
        ) - Self::HEADER_PAD_X;
        Text::new(
            Rect::new(
                name_left,
                header.y + (header.height - lh) / 2.0,
                (text_right - name_left).max(0.0),
                lh,
            ),
            self.session_name.clone(),
            Self::NAME_STYLE,
            name_color,
        )
        .draw(canvas, fonts);
        if self.closable {
            close
                .with_tint(palette.terminal_fg)
                .draw(canvas, fonts, palette);
        }

        if let (Some(dot), Some(center)) = (self.badges.status_dot(), self.status_dot_center()) {
            let motion = DotMotion {
                bounce: self.motion,
                spin: None,
            };
            draw_status_dot(
                canvas,
                palette,
                center,
                dot,
                DotSurface::TerminalHeader,
                motion,
            );
        }
        for (kind, rect) in self.badge_rects() {
            draw_mark(canvas, fonts, rect, kind, palette.terminal_fg);
        }

        // Hover wash — the mockup's `brightness-110`, approximated
        // as a low-alpha white veil (D2D has no brightness filter
        // outside an effect graph, which is too heavy per frame).
        if matches!(
            self.state,
            InteractionState::Hover | InteractionState::Pressed
        ) {
            RoundedRect {
                rect: self.rect,
                radius: Self::RADIUS,
                fill: Some((palette.surface, 0.06)),
                stroke: None,
            }
            .draw(canvas);
        }

        // Border, then the active accent bar on top of everything.
        RoundedRect {
            rect: self.rect,
            radius: Self::RADIUS,
            fill: None,
            stroke: Some(resolve_border(self.state, palette)),
        }
        .draw(canvas);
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
mod draw_tests {
    use super::*;
    use noriba_render::{Bounds, DrawCmd, RecordingCanvas};

    #[test]
    fn gradient_bar_is_one_rounded_teal_sky_mint_gradient_fill() {
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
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
                            color: palette.primary.with_alpha(alpha),
                        },
                        GradientStop {
                            offset: 0.5,
                            color: palette.secondary.with_alpha(alpha),
                        },
                        GradientStop {
                            offset: 1.0,
                            color: palette.tertiary.with_alpha(alpha),
                        },
                    ],
                },
            }]
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::WaitKind;
    use crate::widgets::status_badges::StatusDot;

    #[test]
    fn the_neutral_tone_matches_the_process_dot_on_every_surface() {
        use crate::widgets::DotSurface;
        use noriba_config::{AppTheme, ThemeConcept, ThemeMode};
        for concept in ThemeConcept::ALL {
            for mode in [ThemeMode::Light, ThemeMode::Dark] {
                let theme = AppTheme { concept, mode };
                let palette = Palette::for_theme(theme);
                for on in [DotSurface::Panel, DotSurface::TerminalHeader] {
                    assert_eq!(
                        StatusTone::Neutral.color_on(&palette, on),
                        StatusDot::Process.color(&palette, on),
                        "{theme:?} {on:?}"
                    );
                }
                assert_eq!(
                    StatusTone::Neutral.color(&palette),
                    palette.on_surface_variant
                );
            }
        }
    }

    fn card() -> PreviewCard {
        PreviewCard::new(
            Rect::new(0.0, 0.0, 180.0, PreviewCard::HEIGHT_PX),
            "Next.js :3000",
        )
    }

    #[test]
    fn a_card_that_is_not_closable_has_no_close_hit_and_badges_use_its_slot() {
        let c = card().with_closable(false).with_badges(TerminalBadges {
            remote: Some(BadgeKind::RemoteMac),
            ..TerminalBadges::default()
        });
        let close = c.close_button().rect;
        let centre = (close.x + close.width / 2.0, close.y + close.height / 2.0);
        assert_eq!(c.hit_test(centre), Some(PreviewCardHit::Card));
        assert_eq!(
            c.badge_rect(BadgeKind::RemoteMac).unwrap().right(),
            close.right()
        );
        let closable = card();
        assert_eq!(closable.hit_test(centre), Some(PreviewCardHit::Close));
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
    fn active_name_uses_the_terminal_accent_and_other_states_the_terminal_fg() {
        use noriba_config::{AppTheme, ThemeConcept, ThemeMode};
        for concept in ThemeConcept::ALL {
            for mode in [ThemeMode::Light, ThemeMode::Dark] {
                let palette = Palette::for_theme(AppTheme { concept, mode });
                assert_eq!(
                    resolve_name_color(InteractionState::Active, &palette),
                    palette.terminal_accent_1
                );
                for state in [
                    InteractionState::Idle,
                    InteractionState::Hover,
                    InteractionState::Pressed,
                ] {
                    assert_eq!(resolve_name_color(state, &palette), palette.terminal_fg);
                }
            }
        }
    }

    #[test]
    fn active_border_is_wider_than_idle() {
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        let active = resolve_border(InteractionState::Active, &palette);
        let idle = resolve_border(InteractionState::Idle, &palette);
        assert!(active.width_px > idle.width_px);
    }

    #[test]
    fn active_border_color_differs_from_idle() {
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        let active = resolve_border(InteractionState::Active, &palette);
        let idle = resolve_border(InteractionState::Idle, &palette);
        assert_ne!(active.color, idle.color);
    }

    #[test]
    fn hover_and_pressed_resolve_to_the_same_stroke() {
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        let hover = resolve_border(InteractionState::Hover, &palette);
        let pressed = resolve_border(InteractionState::Pressed, &palette);
        assert_eq!(hover.color, pressed.color);
        assert_eq!(hover.alpha, pressed.alpha);
        assert_eq!(hover.width_px, pressed.width_px);
    }

    #[test]
    fn idle_focused_and_disabled_resolve_to_the_same_stroke() {
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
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
    fn dead_badge_is_a_16px_slot_left_of_the_close_button() {
        let c = card();
        assert!(c.dead_badge_rect().is_none());
        let c = c.with_dead(true);
        let badge = c.dead_badge_rect().expect("dead badge");
        assert_eq!((badge.width, badge.height), (16.0, 16.0));
        assert_eq!(badge.right(), c.close_button().rect.x - 6.0);
    }

    #[test]
    fn the_status_states_stay_out_of_the_glyph_stack() {
        let c = card().with_badges(TerminalBadges {
            attention: Some(WaitKind::Permission),
            bell: true,
            failed: true,
            running: true,
            dead: true,
            ..TerminalBadges::default()
        });
        assert_eq!(c.badges.stack(), vec![BadgeKind::Dead]);
        assert!(c.unread_bell_rect().is_none());
        assert_eq!(c.badges.status_dot(), Some(StatusDot::Waiting));
    }

    #[test]
    fn a_waiting_card_keeps_the_idle_border() {
        let p = Palette::for_theme(noriba_config::AppTheme::default());
        // The wait no longer reaches `resolve_border`: only the state picks the border.
        let waiting = card().with_badges(TerminalBadges {
            attention: Some(WaitKind::Done),
            ..TerminalBadges::default()
        });
        let (got, idle) = (
            resolve_border(waiting.state, &p),
            resolve_border(InteractionState::Idle, &p),
        );
        assert_eq!(
            (got.color, got.alpha, got.width_px),
            (idle.color, idle.alpha, idle.width_px)
        );
        let active = resolve_border(InteractionState::Active, &p);
        assert_eq!(active.color, p.secondary);
        assert_eq!(active.width_px, 2.0);
    }

    fn draw_cmds(card: &PreviewCard, palette: &Palette) -> Vec<noriba_render::DrawCmd> {
        use noriba_render::{FakeFontLoader, RecordingCanvas};
        use std::rc::Rc;
        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
        let mut canvas = RecordingCanvas::new(1.0);
        card.draw_above_body(&mut canvas, &fonts, palette);
        canvas.cmds
    }

    #[test]
    fn the_card_dot_sits_left_of_the_name_and_glyphs_use_terminal_fg() {
        use noriba_render::DrawCmd;
        let p = Palette::cool_dark();
        let c = PreviewCard::new(Rect::new(0.0, 0.0, 240.0, PreviewCard::HEIGHT_PX), "codex")
            .with_badges(TerminalBadges {
                attention: Some(WaitKind::Done),
                dead: true,
                ..TerminalBadges::default()
            });
        let header = c.header_rect();
        let centre = c.status_dot_center().expect("dot");
        assert_eq!(centre.0, header.x + PreviewCard::HEADER_PAD_X + 4.0);
        assert_eq!(centre.1, header.y + header.height / 2.0);
        let cmds = draw_cmds(&c, &p);
        let name = cmds
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::Text { text, bounds, .. } if *text == c.session_name => Some(*bounds),
                _ => None,
            })
            .expect("name");
        assert_eq!(name.left, header.x + PreviewCard::HEADER_PAD_X + 16.0);
        // Marks are the texts that are neither the name nor the close icon.
        let close_font = c.close_button().rect;
        let marks: Vec<_> = cmds
            .iter()
            .filter_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    color,
                    bounds,
                    ..
                } if *text != c.session_name
                    && !(bounds.left >= close_font.x - 1.0
                        && bounds.right <= close_font.right() + 1.0) =>
                {
                    Some(*color)
                }
                _ => None,
            })
            .collect();
        assert_eq!(marks.len(), c.badges.stack().len());
        assert!(
            marks
                .iter()
                .all(|col| *col == p.terminal_fg.with_alpha(1.0))
        );
    }

    #[test]
    fn a_process_card_dot_is_visible_on_the_dark_header() {
        use noriba_render::{DrawCmd, Paint};
        let p = Palette::for_theme(noriba_config::AppTheme {
            concept: noriba_config::ThemeConcept::Sky,
            mode: noriba_config::ThemeMode::Light,
        });
        let c = card().with_badges(TerminalBadges {
            process: true,
            ..TerminalBadges::default()
        });
        let want = StatusDot::Process
            .color(&p, DotSurface::TerminalHeader)
            .with_alpha(1.0);
        let dot = draw_cmds(&c, &p).into_iter().any(|cmd| match cmd {
            DrawCmd::FillRoundedRect {
                bounds,
                paint: Paint::Solid(color),
                ..
            } => bounds.right - bounds.left == STATUS_DOT_PX && color == want,
            _ => false,
        });
        assert!(dot);
    }

    #[test]
    fn a_bouncing_card_dot_moves_and_nothing_else() {
        use crate::widgets::status_motion::MotionPhase;
        let p = Palette::cool_dark();
        let waiting = card().with_badges(TerminalBadges {
            attention: Some(WaitKind::Permission),
            dead: true,
            ..TerminalBadges::default()
        });
        let moved = waiting.clone().with_motion(Some(MotionPhase(0.1)));
        assert_eq!(waiting.badge_rects(), moved.badge_rects());
        assert_eq!(waiting.status_dot_center(), moved.status_dot_center());
        assert_ne!(draw_cmds(&waiting, &p), draw_cmds(&moved, &p));
        // Running spins instead of hopping (#272), so a bounce phase leaves it alone; an agent in idle standby stays still.
        let running = card().with_badges(TerminalBadges {
            running: true,
            ..TerminalBadges::default()
        });
        assert_eq!(
            draw_cmds(&running, &p),
            draw_cmds(&running.clone().with_motion(Some(MotionPhase(0.1))), &p)
        );
        let idle = card().with_badges(TerminalBadges {
            agent_idle: true,
            ..TerminalBadges::default()
        });
        assert_eq!(
            draw_cmds(&idle, &p),
            draw_cmds(&idle.clone().with_motion(Some(MotionPhase(0.1))), &p)
        );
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
/// how the unified badges mirror dead and bell onto the legacy fields (#158:
/// the status is the dot, the stack holds only monochrome glyph marks).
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
            viewer_unseen: false,
            running: false,
            agent_idle: false,
            process: false,
            attention: None,
            bell: true,
            failed: false,
            dead: true,
            messaging_badge: None,
            remote: None,
            stale: false,
        });
        assert!(c.is_dead);
        assert!(c.has_unread_bell);
        assert!(c.badges.dead);
        assert!(c.badges.bell);
    }
}
