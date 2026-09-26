//! Icon-only pill button (spec §3.2 #2). Used for chevrons, close /
//! delete / edit actions, and carousel navigation. Ghost variant is
//! the default (chrome-free until hovered); Filled variant paints a
//! teal-soft chip underneath for prominence (e.g. the sidebar `+` CTA).

use crate::primitives::{IconName, InteractionState, Rect};
use crate::tokens::Rgb;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconButtonSize {
    /// 28px square — tight lists, project row actions.
    Sm,
    /// 36px square — top-of-panel CTAs.
    Md,
}

impl IconButtonSize {
    pub fn dim_px(self) -> f32 {
        match self {
            Self::Sm => 28.0,
            Self::Md => 36.0,
        }
    }

    /// Icon glyph size inside the button. Leaves ~5px of padding on
    /// each side for Sm and ~6px for Md.
    pub fn icon_size_px(self) -> f32 {
        match self {
            Self::Sm => 18.0,
            Self::Md => 24.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconButtonVariant {
    /// No background chip in Idle — hover fills mint-subtle.
    Ghost,
    /// Teal-soft chip even at Idle — used when the button is a primary
    /// affordance (the sidebar `+ New Project` header button).
    Filled,
}

#[derive(Debug, Clone)]
pub struct IconButton {
    pub rect: Rect,
    pub icon: IconName,
    pub size: IconButtonSize,
    pub variant: IconButtonVariant,
    pub state: InteractionState,
    /// Overrides the default icon color. `None` means the variant's
    /// natural color (Ghost → on_surface_variant, Filled → primary_teal).
    pub tint: Option<Rgb>,
    /// Optional tooltip or accessible label (e.g. "Terminal Settings (Ctrl+,)").
    pub label: Option<String>,
}

impl IconButton {
    pub fn new(rect: Rect, icon: IconName) -> Self {
        Self {
            rect,
            icon,
            size: IconButtonSize::Sm,
            variant: IconButtonVariant::Ghost,
            state: InteractionState::Idle,
            tint: None,
            label: None,
        }
    }

    pub fn with_size(mut self, s: IconButtonSize) -> Self {
        self.size = s;
        self
    }

    pub fn with_variant(mut self, v: IconButtonVariant) -> Self {
        self.variant = v;
        self
    }

    pub fn with_state(mut self, s: InteractionState) -> Self {
        self.state = s;
        self
    }

    pub fn with_tint(mut self, c: Rgb) -> Self {
        self.tint = Some(c);
        self
    }

    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn hit_rect(&self) -> Rect {
        self.rect
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_defaults_sm_ghost_idle_no_tint() {
        let b = IconButton::new(Rect::new(0.0, 0.0, 28.0, 28.0), IconName::Add);
        assert_eq!(b.size, IconButtonSize::Sm);
        assert_eq!(b.variant, IconButtonVariant::Ghost);
        assert_eq!(b.state, InteractionState::Idle);
        assert!(b.tint.is_none());
        assert_eq!(b.icon, IconName::Add);
    }

    #[test]
    fn size_dim_and_icon_size_match_spec() {
        assert_eq!(IconButtonSize::Sm.dim_px(), 28.0);
        assert_eq!(IconButtonSize::Md.dim_px(), 36.0);
        assert_eq!(IconButtonSize::Sm.icon_size_px(), 18.0);
        assert_eq!(IconButtonSize::Md.icon_size_px(), 24.0);
    }

    #[test]
    fn with_tint_stores_color() {
        let b = IconButton::new(Rect::new(0.0, 0.0, 28.0, 28.0), IconName::Delete)
            .with_tint(Rgb::new(0xBA, 0x1A, 0x1A));
        assert_eq!(b.tint, Some(Rgb::new(0xBA, 0x1A, 0x1A)));
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::legacy::{legacy, legacy_ctx};
    use crate::primitives::{FocusRing, Icon, RoundedRect};
    use crate::tokens::{Palette, Radius};
    use crate::ui_fonts::UiFonts;
    use noriba_render::Canvas;

    /// Fill under the icon based on variant + state. Kept small since
    /// icon buttons have no border in the mockup.
    fn resolve_fill(
        variant: IconButtonVariant,
        state: InteractionState,
        palette: &Palette,
    ) -> Option<(crate::tokens::Rgb, f32)> {
        if state == InteractionState::Disabled {
            return match variant {
                IconButtonVariant::Filled => Some((palette.primary_teal_soft, 0.4)),
                IconButtonVariant::Ghost => None,
            };
        }
        match (variant, state) {
            (IconButtonVariant::Filled, InteractionState::Pressed) => {
                Some((palette.primary_teal_soft, 1.0))
            }
            (IconButtonVariant::Filled, _) => Some((palette.primary_teal_soft, 0.85)),
            (IconButtonVariant::Ghost, InteractionState::Hover) => {
                Some((palette.surface_mint_subtle, 0.7))
            }
            (IconButtonVariant::Ghost, InteractionState::Pressed) => {
                Some((palette.surface_mint_subtle, 1.0))
            }
            (IconButtonVariant::Ghost, _) => None,
        }
    }

    fn resolve_content_color(
        variant: IconButtonVariant,
        state: InteractionState,
        tint: Option<crate::tokens::Rgb>,
        palette: &Palette,
    ) -> (crate::tokens::Rgb, f32) {
        let alpha = if state == InteractionState::Disabled {
            0.4
        } else {
            1.0
        };
        let color = tint.unwrap_or(match variant {
            IconButtonVariant::Ghost => palette.on_surface_variant,
            IconButtonVariant::Filled => palette.primary_teal,
        });
        (color, alpha)
    }

    impl IconButton {
        pub fn draw(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
            let ctx = legacy_ctx(canvas);
            // 1) Background chip.
            if let Some(fill) = resolve_fill(self.variant, self.state, palette) {
                legacy(
                    canvas,
                    RoundedRect {
                        rect: self.rect,
                        radius: Radius::Full,
                        fill: Some(fill),
                        stroke: None,
                    }
                    .draw(&ctx),
                );
            }

            // 2) Icon glyph, vertically + horizontally centered inside rect.
            let (color, alpha) =
                resolve_content_color(self.variant, self.state, self.tint, palette);
            let icon_dim = self.size.icon_size_px();
            let icon_rect = Rect::new(
                self.rect.x + (self.rect.width - icon_dim) / 2.0,
                self.rect.y + (self.rect.height - icon_dim) / 2.0,
                icon_dim,
                icon_dim,
            );
            let mut icon = Icon::new(icon_rect, self.icon, icon_dim, color);
            icon.alpha = alpha;
            legacy(canvas, icon.draw(&ctx, fonts.legacy()));

            // 3) Focus ring on top.
            if self.state == InteractionState::Focused {
                legacy(
                    canvas,
                    FocusRing::new(self.rect, Radius::Full).draw(&ctx, palette),
                );
            }
        }
    }
}
