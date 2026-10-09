//! Modal dialog buttons (spec §9.2 ModalButton).
//! Three variants: Primary (accent fill), Secondary (outline), Destructive (danger fill).
//! Pure data — no D2D — so hit-test and color logic are testable on any platform.

use crate::primitives::{InteractionState, Rect};
use crate::tokens::{Palette, Rgb};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalButtonKind {
    Primary,
    Secondary,
    Destructive,
}

#[derive(Debug, Clone)]
pub struct ModalButton {
    pub rect: Rect,
    pub label: String,
    pub kind: ModalButtonKind,
    pub enabled: bool,
    pub focused: bool,
    pub interaction: InteractionState,
}

impl ModalButton {
    pub fn hit_test(&self, x: f32, y: f32) -> bool {
        self.enabled
            && x >= self.rect.x
            && x <= self.rect.x + self.rect.width
            && y >= self.rect.y
            && y <= self.rect.y + self.rect.height
    }

    pub fn fill_color(&self, palette: &Palette) -> Rgb {
        match self.kind {
            ModalButtonKind::Primary => palette.primary,
            ModalButtonKind::Secondary => palette.surface,
            ModalButtonKind::Destructive => palette.danger,
        }
    }

    pub fn text_color(&self, palette: &Palette) -> Rgb {
        match self.kind {
            ModalButtonKind::Primary => palette.on_primary,
            ModalButtonKind::Destructive => palette.on_danger,
            ModalButtonKind::Secondary => palette.on_surface,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modal_button_hit_test_inside_and_outside() {
        let btn = ModalButton {
            rect: Rect::new(10.0, 20.0, 100.0, 40.0),
            label: "OK".into(),
            kind: ModalButtonKind::Primary,
            enabled: true,
            focused: false,
            interaction: InteractionState::default(),
        };
        assert!(btn.hit_test(50.0, 30.0));
        assert!(!btn.hit_test(5.0, 30.0));
        assert!(!btn.hit_test(50.0, 5.0));
        assert!(!btn.hit_test(200.0, 100.0));
    }

    #[test]
    fn modal_button_disabled_ignores_hit_test() {
        let btn = ModalButton {
            rect: Rect::new(10.0, 20.0, 100.0, 40.0),
            label: "OK".into(),
            kind: ModalButtonKind::Primary,
            enabled: false,
            focused: false,
            interaction: InteractionState::default(),
        };
        assert!(!btn.hit_test(50.0, 30.0));
    }

    #[test]
    fn modal_button_destructive_uses_danger_color() {
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        let btn = ModalButton {
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            label: "Delete".into(),
            kind: ModalButtonKind::Destructive,
            enabled: true,
            focused: false,
            interaction: InteractionState::default(),
        };
        assert_eq!(btn.fill_color(&palette).r, palette.danger.r);
    }
}
