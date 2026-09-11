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

#[derive(Debug, Clone)]
pub struct TerminalListItem {
    pub rect: Rect,
    pub name: String,
    pub state: InteractionState,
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
        }
    }

    pub fn with_state(mut self, state: InteractionState) -> Self {
        self.state = state;
        self
    }

    pub fn is_active(&self) -> bool {
        self.state == InteractionState::Active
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
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, FocusRing, RoundedRect, StrokeSpec, Text};
    use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

    impl TerminalListItem {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            let look = resolve_look(self.state, palette);

            if look.fill.is_some() || look.stroke.is_some() {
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
                .draw(ctx)?;
            }

            // Single-line label. The layout rect is exactly one
            // line-height tall so DirectWrite clips rather than wraps a
            // long session name (the mockup uses `truncate`; real
            // ellipsis trimming is a P3 concern).
            let lh = look.text_style.line_height_px();
            let text_rect = Rect::new(
                self.rect.x + Self::PAD_X,
                self.rect.y + (self.rect.height - lh) / 2.0,
                (self.rect.width - Self::PAD_X * 2.0).max(0.0),
                lh,
            );
            Text::new(
                text_rect,
                self.name.clone(),
                look.text_style,
                look.text_color,
            )
            .with_alpha(look.alpha)
            .draw(ctx, fonts, dpi_scale)?;

            if self.state == InteractionState::Focused {
                FocusRing::new(self.rect, Self::RADIUS).draw(ctx, palette)?;
            }
            Ok(())
        }
    }
}
