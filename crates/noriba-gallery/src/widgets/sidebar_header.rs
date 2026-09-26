//! Sidebar header band (spec §3.2 #4). "PROJECTS" label on the left,
//! a Filled `+` IconButton on the right, and a 1px hairline along the
//! bottom edge.
//!
//! The header paints no background of its own — see the plan's Task 4
//! note: the mockup's `#f0fdfa` tint has no palette token and a square
//! band would poke out of the Sidebar container's 20px rounded corners.

use crate::primitives::{IconName, InteractionState, Rect, hit_test_rounded_rect};
use crate::tokens::Radius;
use crate::widgets::{IconButton, IconButtonSize, IconButtonVariant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarHeaderHit {
    /// The `+` button — P3 maps this to "create a new project".
    AddProject,
    /// Task 5 (v0.4.0): The settings gear button — opens Terminal Settings.
    Settings,
}

#[derive(Debug, Clone, Copy)]
pub struct SidebarHeader {
    pub rect: Rect,
    pub add_button_state: InteractionState,
    pub settings_button_state: InteractionState,
}

impl SidebarHeader {
    /// Header band height. Sized so a 36px Md IconButton sits with 8px
    /// of breathing room above and below.
    pub const HEIGHT_PX: f32 = 52.0;
    /// Left inset of the "PROJECTS" label.
    pub const LABEL_PAD_X: f32 = 16.0;
    /// Right inset of the `+` button.
    pub const BUTTON_INSET_X: f32 = 12.0;
    /// Gap between settings gear button and `+` button.
    pub const BUTTON_GAP_PX: f32 = 4.0;

    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            add_button_state: InteractionState::Idle,
            settings_button_state: InteractionState::Idle,
        }
    }

    pub fn with_add_button_state(mut self, state: InteractionState) -> Self {
        self.add_button_state = state;
        self
    }

    pub fn with_settings_button_state(mut self, state: InteractionState) -> Self {
        self.settings_button_state = state;
        self
    }

    /// The `+` button, built on demand. Both `draw` and `hit_test` go
    /// through this so geometry can never drift between the two.
    pub fn add_button(&self) -> IconButton {
        let dim = IconButtonSize::Md.dim_px();
        let r = Rect::new(
            self.rect.right() - Self::BUTTON_INSET_X - dim,
            self.rect.y + (self.rect.height - dim) / 2.0,
            dim,
            dim,
        );
        IconButton::new(r, IconName::Add)
            .with_size(IconButtonSize::Md)
            .with_variant(IconButtonVariant::Filled)
            .with_state(self.add_button_state)
            .with_label("New Project")
    }

    /// The settings gear button (v0.4.0), placed to the left of the `+` button.
    pub fn settings_button(&self) -> IconButton {
        let dim = IconButtonSize::Md.dim_px();
        let r = Rect::new(
            self.rect.right() - Self::BUTTON_INSET_X - dim - Self::BUTTON_GAP_PX - dim,
            self.rect.y + (self.rect.height - dim) / 2.0,
            dim,
            dim,
        );
        IconButton::new(r, IconName::Settings)
            .with_size(IconButtonSize::Md)
            .with_variant(IconButtonVariant::Ghost)
            .with_state(self.settings_button_state)
            .with_label("Terminal Settings (Ctrl+,)")
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<SidebarHeaderHit> {
        let btn = self.add_button();
        let radius = Radius::Full.px(btn.rect.height);
        if hit_test_rounded_rect(&btn.rect, radius, point) {
            return Some(SidebarHeaderHit::AddProject);
        }
        let settings_btn = self.settings_button();
        let settings_radius = Radius::Full.px(settings_btn.rect.height);
        if hit_test_rounded_rect(&settings_btn.rect, settings_radius, point) {
            return Some(SidebarHeaderHit::Settings);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header() -> SidebarHeader {
        SidebarHeader::new(Rect::new(10.0, 20.0, 288.0, SidebarHeader::HEIGHT_PX))
    }

    #[test]
    fn add_button_is_right_aligned_and_vertically_centered() {
        let b = header().add_button();
        // 36px Md button, 12px inset from the right edge (10 + 288 = 298).
        assert_eq!(b.rect.width, 36.0);
        assert_eq!(b.rect.height, 36.0);
        assert_eq!(b.rect.right(), 298.0 - 12.0);
        // (52 - 36) / 2 = 8 below the header's top edge.
        assert_eq!(b.rect.y, 20.0 + 8.0);
    }

    #[test]
    fn settings_button_is_left_of_add_button_and_vertically_centered() {
        let h = header();
        let add = h.add_button();
        let set = h.settings_button();
        assert_eq!(set.rect.width, 36.0);
        assert_eq!(set.rect.height, 36.0);
        assert_eq!(set.rect.right() + SidebarHeader::BUTTON_GAP_PX, add.rect.x);
        assert_eq!(set.rect.y, add.rect.y);
        assert_eq!(set.variant, IconButtonVariant::Ghost);
        assert_eq!(set.label.as_deref(), Some("Terminal Settings (Ctrl+,)"));
    }

    #[test]
    fn add_button_carries_the_headers_state() {
        let h = header().with_add_button_state(InteractionState::Pressed);
        assert_eq!(h.add_button().state, InteractionState::Pressed);
        assert_eq!(h.add_button().variant, IconButtonVariant::Filled);
    }

    #[test]
    fn settings_button_carries_the_headers_state() {
        let h = header().with_settings_button_state(InteractionState::Hover);
        assert_eq!(h.settings_button().state, InteractionState::Hover);
    }

    #[test]
    fn hit_test_inside_add_button_returns_add_project() {
        let h = header();
        let b = h.add_button();
        let center = (
            b.rect.x + b.rect.width / 2.0,
            b.rect.y + b.rect.height / 2.0,
        );
        assert_eq!(h.hit_test(center), Some(SidebarHeaderHit::AddProject));
    }

    #[test]
    fn hit_test_inside_settings_button_returns_settings() {
        let h = header();
        let b = h.settings_button();
        let center = (
            b.rect.x + b.rect.width / 2.0,
            b.rect.y + b.rect.height / 2.0,
        );
        assert_eq!(h.hit_test(center), Some(SidebarHeaderHit::Settings));
    }

    #[test]
    fn hit_test_over_the_label_returns_none() {
        let h = header();
        // Left side of the band, where "PROJECTS" sits.
        assert_eq!(h.hit_test((30.0, 46.0)), None);
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::legacy::{legacy, legacy_ctx};
    use crate::primitives::{RoundedRect, Text};
    use crate::tokens::{Palette, TextStyle};
    use crate::ui_fonts::UiFonts;
    use noriba_render::Canvas;

    impl SidebarHeader {
        pub fn draw(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
            let ctx = legacy_ctx(canvas);
            // 1) "PROJECTS" label. LabelLg (13px mono 600, +0.02em) is
            //    the closest token to the mockup's bold/tracking-wider
            //    small caps treatment.
            let style = TextStyle::LabelLg;
            let dim = IconButtonSize::Md.dim_px();
            let buttons_reserved = Self::BUTTON_INSET_X + dim * 2.0 + Self::BUTTON_GAP_PX;
            let text_rect = Rect::new(
                self.rect.x + Self::LABEL_PAD_X,
                self.rect.y + (self.rect.height - style.line_height_px()) / 2.0,
                self.rect.width - Self::LABEL_PAD_X - buttons_reserved,
                style.line_height_px(),
            );
            legacy(
                canvas,
                Text::new(text_rect, "PROJECTS", style, palette.on_teal).draw(&ctx, fonts.legacy()),
            );

            // 2) The buttons: settings (ghost) and add project (filled).
            self.settings_button().draw(canvas, fonts, palette);
            self.add_button().draw(canvas, fonts, palette);

            // 3) Bottom hairline. `Radius::Full` on a 1px-tall rect
            //    resolves to a 0.5px radius, i.e. a plain line — this is
            //    how the crate draws hairlines without a `Radius::None`
            //    token.
            legacy(
                canvas,
                RoundedRect {
                    rect: Rect::new(self.rect.x, self.rect.bottom() - 1.0, self.rect.width, 1.0),
                    radius: Radius::Full,
                    fill: Some((palette.outline_variant, 1.0)),
                    stroke: None,
                }
                .draw(&ctx),
            );
        }
    }
}
