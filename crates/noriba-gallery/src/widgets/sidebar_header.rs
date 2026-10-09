//! Sidebar header band (spec §3.2 #4, v0.5.1 `«`). "PROJECTS" label on
//! the left, the settings gear, the Filled `+` and the `«` collapse
//! button on the right, and a 1px hairline along the bottom edge.
//!
//! The header paints no background of its own — see the plan's Task 4
//! note: the mockup's `#f0fdfa` tint has no palette token and a square
//! band would poke out of the Sidebar container's 20px rounded corners.

use crate::primitives::{
    IconName, InteractionState, Rect, RoundedRect, Text, hit_test_rounded_rect,
};
use crate::tokens::{Palette, Radius, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::{IconButton, IconButtonSize, IconButtonVariant};
use noriba_render::Canvas;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarHeaderHit {
    /// The `+` button — P3 maps this to "create a new project".
    AddProject,
    /// Task 5 (v0.4.0): The settings gear button — opens Terminal Settings.
    Settings,
    /// v0.5.1: the `«` button — collapses the sidebar into the rail.
    Collapse,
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

    /// Left edge of button slot `slot`, counted from the right end
    /// (0 = `«`, 1 = `+`, 2 = settings).
    fn slot_x(&self, slot: usize) -> f32 {
        let dim = IconButtonSize::Md.dim_px();
        self.rect.right() - Self::BUTTON_INSET_X - dim - slot as f32 * (dim + Self::BUTTON_GAP_PX)
    }

    fn slot_rect(&self, slot: usize) -> Rect {
        let dim = IconButtonSize::Md.dim_px();
        Rect::new(
            self.slot_x(slot),
            self.rect.y + (self.rect.height - dim) / 2.0,
            dim,
            dim,
        )
    }

    /// v0.5.1: the `«` collapse button at the right end.
    pub fn collapse_button(&self) -> IconButton {
        IconButton::new(self.slot_rect(0), IconName::DoubleArrowLeft)
            .with_size(IconButtonSize::Md)
            .with_variant(IconButtonVariant::Ghost)
            .with_label("Collapse Sidebar")
    }

    /// The `+` button, built on demand. Both `draw` and `hit_test` go
    /// through this so geometry can never drift between the two.
    pub fn add_button(&self) -> IconButton {
        IconButton::new(self.slot_rect(1), IconName::Add)
            .with_size(IconButtonSize::Md)
            .with_variant(IconButtonVariant::Filled)
            .with_state(self.add_button_state)
            .with_label("New Project")
    }

    /// The settings gear button (v0.4.0), left of the `+` button.
    pub fn settings_button(&self) -> IconButton {
        IconButton::new(self.slot_rect(2), IconName::Settings)
            .with_size(IconButtonSize::Md)
            .with_variant(IconButtonVariant::Ghost)
            .with_state(self.settings_button_state)
            .with_label("Terminal Settings (Ctrl+,)")
    }

    /// Where "PROJECTS" is drawn: from `LABEL_PAD_X` up to the settings
    /// button's slot.
    pub fn label_rect(&self) -> Rect {
        let style = TextStyle::LabelLg;
        let dim = IconButtonSize::Md.dim_px();
        let buttons_reserved = Self::BUTTON_INSET_X + dim * 3.0 + Self::BUTTON_GAP_PX * 2.0;
        Rect::new(
            self.rect.x + Self::LABEL_PAD_X,
            self.rect.y + (self.rect.height - style.line_height_px()) / 2.0,
            (self.rect.width - Self::LABEL_PAD_X - buttons_reserved).max(0.0),
            style.line_height_px(),
        )
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<SidebarHeaderHit> {
        for (button, hit) in [
            (self.collapse_button(), SidebarHeaderHit::Collapse),
            (self.add_button(), SidebarHeaderHit::AddProject),
            (self.settings_button(), SidebarHeaderHit::Settings),
        ] {
            let radius = Radius::Full.px(button.rect.height);
            if hit_test_rounded_rect(&button.rect, radius, point) {
                return Some(hit);
            }
        }
        None
    }
}

impl SidebarHeader {
    pub fn draw(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
        // 1) "PROJECTS" label. LabelLg (13px mono 600, +0.02em) is
        //    the closest token to the mockup's bold/tracking-wider
        //    small caps treatment.
        Text::new(
            self.label_rect(),
            "PROJECTS",
            TextStyle::LabelLg,
            palette.on_primary_soft,
        )
        .draw(canvas, fonts);

        // 2) The buttons: settings (ghost), add project (filled), collapse (ghost).
        self.settings_button().draw(canvas, fonts, palette);
        self.add_button().draw(canvas, fonts, palette);
        self.collapse_button().draw(canvas, fonts, palette);

        // 3) Bottom hairline. `Radius::Full` on a 1px-tall rect
        //    resolves to a 0.5px radius, i.e. a plain line — this is
        //    how the crate draws hairlines without a `Radius::None`
        //    token.
        RoundedRect {
            rect: Rect::new(self.rect.x, self.rect.bottom() - 1.0, self.rect.width, 1.0),
            radius: Radius::Full,
            fill: Some((palette.outline_variant, 1.0)),
            stroke: None,
        }
        .draw(canvas);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header() -> SidebarHeader {
        SidebarHeader::new(Rect::new(10.0, 20.0, 288.0, SidebarHeader::HEIGHT_PX))
    }

    #[test]
    fn collapse_button_is_right_aligned_and_add_and_settings_shift_one_slot() {
        let h = header();
        let collapse = h.collapse_button();
        let add = h.add_button();
        let set = h.settings_button();
        // 36px Md buttons, 12px inset from the right edge (10 + 288 = 298).
        assert_eq!(collapse.rect.width, 36.0);
        assert_eq!(collapse.rect.right(), 298.0 - 12.0);
        // (52 - 36) / 2 = 8 below the header's top edge.
        assert_eq!(collapse.rect.y, 20.0 + 8.0);
        assert_eq!(
            add.rect.right() + SidebarHeader::BUTTON_GAP_PX,
            collapse.rect.x
        );
        assert_eq!(set.rect.right() + SidebarHeader::BUTTON_GAP_PX, add.rect.x);
        assert_eq!(collapse.variant, IconButtonVariant::Ghost);
        assert_eq!(collapse.icon, IconName::DoubleArrowLeft);
    }

    #[test]
    fn hit_test_inside_collapse_button_returns_collapse() {
        let h = header();
        let b = h.collapse_button();
        let center = (
            b.rect.x + b.rect.width / 2.0,
            b.rect.y + b.rect.height / 2.0,
        );
        assert_eq!(h.hit_test(center), Some(SidebarHeaderHit::Collapse));
    }

    #[test]
    fn label_rect_ends_before_the_settings_button() {
        let h = header();
        assert!(h.label_rect().right() <= h.settings_button().rect.x);
        assert_eq!(h.label_rect().x, 10.0 + SidebarHeader::LABEL_PAD_X);
    }

    /// Spec §1.1: with three header buttons, "PROJECTS" must still fit at
    /// the minimum width. `FakeFontLoader` advances 0.6 em per character,
    /// which is JetBrains Mono's real advance (the font `LabelLg` uses);
    /// the `LabelLg` tracking is added on top.
    #[test]
    fn projects_label_fits_at_the_minimum_sidebar_width() {
        use crate::text_layout::TextMeasure;
        use crate::widgets::Sidebar;
        use noriba_render::FakeFontLoader;
        use std::rc::Rc;

        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
        let style = TextStyle::LabelLg;
        let needed =
            fonts.measure(style, "PROJECTS") + style.letter_spacing_em() * style.size_px() * 8.0;
        let at = |width: f32| {
            SidebarHeader::new(Rect::new(0.0, 0.0, width, SidebarHeader::HEIGHT_PX))
                .label_rect()
                .width
        };
        assert!(
            needed <= at(Sidebar::MIN_WIDTH_PX),
            "{needed} > {}",
            at(Sidebar::MIN_WIDTH_PX)
        );
        // Why the minimum moved: at the old 200px the label would elide.
        assert!(needed > at(200.0));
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
