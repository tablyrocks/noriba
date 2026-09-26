//! Pill-shaped button (spec §3.2 #1). Variant + state combine into
//! surface / text colors; layout is icon-then-label with 16px h-padding
//! and 8px inter-item gap. Content is horizontally centered inside
//! the pill.

use crate::primitives::{IconName, InteractionState, Rect};
use crate::text_layout::TextMeasure;
use crate::tokens::TextStyle;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillButtonVariant {
    /// Filled primary — teal fill, on-teal text. The main CTA look.
    Primary,
    /// Outline — teal border on transparent, teal text.
    Secondary,
    /// No fill, no border — text-only pill (still hit-tests as the whole
    /// pill so the tap target stays comfortable).
    Ghost,
}

#[derive(Debug, Clone)]
pub struct PillButton {
    pub rect: Rect,
    pub label: String,
    pub leading_icon: Option<IconName>,
    pub variant: PillButtonVariant,
    pub state: InteractionState,
    pub text_style: TextStyle,
}

impl PillButton {
    pub fn new(rect: Rect, label: impl Into<String>) -> Self {
        Self {
            rect,
            label: label.into(),
            leading_icon: None,
            variant: PillButtonVariant::Primary,
            state: InteractionState::Idle,
            text_style: TextStyle::BodyMd,
        }
    }

    pub fn with_variant(mut self, v: PillButtonVariant) -> Self {
        self.variant = v;
        self
    }

    pub fn with_leading_icon(mut self, name: IconName) -> Self {
        self.leading_icon = Some(name);
        self
    }

    pub fn with_state(mut self, s: InteractionState) -> Self {
        self.state = s;
        self
    }

    pub fn with_text_style(mut self, s: TextStyle) -> Self {
        self.text_style = s;
        self
    }

    /// Whole-pill click target — buttons never expose sub-regions.
    pub fn hit_rect(&self) -> Rect {
        self.rect
    }

    /// Effective content padding on the inside edge of the pill (spec §6.3
    /// pill philosophy — comfortable tap target > tight text-hugging).
    pub(crate) fn horizontal_pad(&self) -> f32 {
        16.0
    }

    pub(crate) fn icon_label_gap(&self) -> f32 {
        8.0
    }

    /// Leading-icon glyph size. A const (rather than a local in `draw`)
    /// so `preferred_width` and `draw` can never disagree.
    pub const LEADING_ICON_SIZE_PX: f32 = 18.0;

    /// Width that fits the pill's content without clipping: padding on
    /// both sides, the optional icon and its gap, and the label.
    pub fn preferred_width(&self, m: &dyn TextMeasure) -> f32 {
        let icon = if self.leading_icon.is_some() {
            Self::LEADING_ICON_SIZE_PX + self.icon_label_gap()
        } else {
            0.0
        };
        self.horizontal_pad() * 2.0 + icon + m.measure(self.text_style, &self.label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_layout::FixedAdvance;

    #[test]
    fn new_defaults_are_primary_idle_no_icon_body_md() {
        let b = PillButton::new(Rect::new(0.0, 0.0, 120.0, 36.0), "OK");
        assert_eq!(b.variant, PillButtonVariant::Primary);
        assert_eq!(b.state, InteractionState::Idle);
        assert!(b.leading_icon.is_none());
        assert_eq!(b.text_style, TextStyle::BodyMd);
        assert_eq!(b.label, "OK");
    }

    #[test]
    fn builders_chain_and_override_defaults() {
        let b = PillButton::new(Rect::new(0.0, 0.0, 160.0, 36.0), "New Project")
            .with_variant(PillButtonVariant::Secondary)
            .with_leading_icon(IconName::Add)
            .with_state(InteractionState::Hover)
            .with_text_style(TextStyle::LabelLg);
        assert_eq!(b.variant, PillButtonVariant::Secondary);
        assert_eq!(b.leading_icon, Some(IconName::Add));
        assert_eq!(b.state, InteractionState::Hover);
        assert_eq!(b.text_style, TextStyle::LabelLg);
    }

    #[test]
    fn hit_rect_is_full_pill() {
        let r = Rect::new(10.0, 20.0, 120.0, 36.0);
        let b = PillButton::new(r, "x");
        assert_eq!(b.hit_rect(), r);
    }

    #[test]
    fn preferred_width_of_an_empty_label_is_just_the_padding() {
        let m = FixedAdvance::new(10.0);
        let b = PillButton::new(Rect::new(0.0, 0.0, 0.0, 32.0), "");
        assert_eq!(b.preferred_width(&m), b.horizontal_pad() * 2.0);
    }

    #[test]
    fn preferred_width_accounts_for_the_leading_icon() {
        let m = FixedAdvance::new(10.0);
        let plain = PillButton::new(Rect::new(0.0, 0.0, 0.0, 32.0), "PS5");
        let with_icon = plain.clone().with_leading_icon(IconName::Add);
        // Tolerance, not equality: the two widths accumulate their terms
        // in a different order, so f32 rounding can leave a 1-ULP gap.
        let delta = with_icon.preferred_width(&m) - plain.preferred_width(&m);
        assert!(
            (delta - (PillButton::LEADING_ICON_SIZE_PX + plain.icon_label_gap())).abs() < 0.01,
            "delta was {delta}"
        );
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::legacy::{legacy, legacy_ctx};
    use crate::primitives::{FocusRing, Icon, RoundedRect, StrokeSpec, Text};
    use crate::tokens::{Palette, Radius, Rgb};
    use crate::ui_fonts::UiFonts;
    use noriba_render::Canvas;

    /// Fill/text/border color triple resolved from variant + state.
    /// Pulled out so the palette wiring is easy to eyeball against
    /// spec §6.5 (state overlays) and §6.1 (color tokens).
    struct Colors {
        fill: Option<(Rgb, f32)>,
        border: Option<(Rgb, f32, f32)>, // (color, alpha, width_px)
        content: (Rgb, f32),             // text + icon color
    }

    fn resolve_colors(
        variant: PillButtonVariant,
        state: InteractionState,
        palette: &Palette,
    ) -> Colors {
        // Disabled dims everything uniformly (spec §6.5).
        let disabled_alpha = if state == InteractionState::Disabled {
            0.4
        } else {
            1.0
        };
        match variant {
            PillButtonVariant::Primary => Colors {
                fill: Some((palette.primary_teal, disabled_alpha)),
                border: None,
                content: (palette.surface_card, disabled_alpha),
            },
            PillButtonVariant::Secondary => Colors {
                fill: None,
                border: Some((palette.primary_teal, disabled_alpha, 1.5)),
                content: (palette.primary_teal, disabled_alpha),
            },
            PillButtonVariant::Ghost => Colors {
                fill: None,
                border: None,
                content: (palette.on_surface, disabled_alpha),
            },
        }
    }

    /// Hover / Pressed overlay alpha (spec §6.5). Returns 0 when no
    /// overlay applies (Idle / Focused / Active / Disabled).
    fn hover_overlay_alpha(state: InteractionState) -> f32 {
        match state {
            InteractionState::Hover => 0.5, // spec §6.5 says 0.4-0.6 → pick midpoint
            InteractionState::Pressed => 0.8,
            _ => 0.0,
        }
    }

    impl PillButton {
        pub fn draw(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
            let ctx = legacy_ctx(canvas);
            let colors = resolve_colors(self.variant, self.state, palette);

            // 1) Base pill (fill and/or outline).
            legacy(
                canvas,
                RoundedRect {
                    rect: self.rect,
                    radius: Radius::Full,
                    fill: colors.fill,
                    stroke: colors.border.map(|(c, a, w)| StrokeSpec {
                        color: c,
                        alpha: a,
                        width_px: w,
                    }),
                }
                .draw(&ctx),
            );

            // 2) Hover / Pressed overlay — spec §6.5 mint-subtle wash on
            //    top of the base. Kept as a separate rounded rect (rather
            //    than blending into `fill`) so it composites over both
            //    filled and outline variants uniformly.
            let overlay_a = hover_overlay_alpha(self.state);
            if overlay_a > 0.0 {
                legacy(
                    canvas,
                    RoundedRect {
                        rect: self.rect,
                        radius: Radius::Full,
                        fill: Some((palette.surface_mint_subtle, overlay_a)),
                        stroke: None,
                    }
                    .draw(&ctx),
                );
            }

            // 3) Layout icon + label. Vertically centered; horizontally
            //    centered as a group.
            let (content_color, content_alpha) = colors.content;
            let pad = self.horizontal_pad();
            let gap = self.icon_label_gap();
            let icon_size = Self::LEADING_ICON_SIZE_PX;
            let label_w = fonts.measure(self.text_style, &self.label);
            let icon_w = if self.leading_icon.is_some() {
                icon_size + gap
            } else {
                0.0
            };
            // `.max(0.0)`: a pill narrower than its own padding would
            // otherwise produce a negative content width, which centres the
            // group outside the pill and hands DirectWrite an inverted rect.
            let group_w = (icon_w + label_w).min(self.rect.width - pad * 2.0).max(0.0);
            let mut x = self.rect.x + (self.rect.width - group_w) / 2.0;
            let cy = self.rect.y + self.rect.height / 2.0;

            if let Some(icon_name) = self.leading_icon {
                let icon_rect = Rect::new(x, cy - icon_size / 2.0, icon_size, icon_size);
                let mut icon = Icon::new(icon_rect, icon_name, icon_size, content_color);
                icon.alpha = content_alpha;
                legacy(canvas, icon.draw(&ctx, fonts.legacy()));
                x += icon_size + gap;
            }

            let text_rect = Rect::new(
                x,
                cy - self.text_style.line_height_px() / 2.0,
                (self.rect.right() - x - pad).max(0.0),
                self.text_style.line_height_px(),
            );
            legacy(
                canvas,
                Text::new(
                    text_rect,
                    self.label.clone(),
                    self.text_style,
                    content_color,
                )
                .with_alpha(content_alpha)
                .draw(&ctx, fonts.legacy()),
            );

            // 4) Focus ring on top of everything else.
            if self.state == InteractionState::Focused {
                legacy(
                    canvas,
                    FocusRing::new(self.rect, Radius::Full).draw(&ctx, palette),
                );
            }
        }
    }
}
