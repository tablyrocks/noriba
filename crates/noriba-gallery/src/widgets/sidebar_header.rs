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
}

#[derive(Debug, Clone, Copy)]
pub struct SidebarHeader {
    pub rect: Rect,
    pub add_button_state: InteractionState,
}

impl SidebarHeader {
    /// Header band height. Sized so a 36px Md IconButton sits with 8px
    /// of breathing room above and below.
    pub const HEIGHT_PX: f32 = 52.0;
    /// Left inset of the "PROJECTS" label.
    pub const LABEL_PAD_X: f32 = 16.0;
    /// Right inset of the `+` button.
    pub const BUTTON_INSET_X: f32 = 12.0;

    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            add_button_state: InteractionState::Idle,
        }
    }

    pub fn with_add_button_state(mut self, state: InteractionState) -> Self {
        self.add_button_state = state;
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
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<SidebarHeaderHit> {
        let btn = self.add_button();
        let radius = Radius::Full.px(btn.rect.height);
        if hit_test_rounded_rect(&btn.rect, radius, point) {
            Some(SidebarHeaderHit::AddProject)
        } else {
            None
        }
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
    fn add_button_carries_the_headers_state() {
        let h = header().with_add_button_state(InteractionState::Pressed);
        assert_eq!(h.add_button().state, InteractionState::Pressed);
        assert_eq!(h.add_button().variant, IconButtonVariant::Filled);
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
    fn hit_test_over_the_label_returns_none() {
        let h = header();
        // Left side of the band, where "PROJECTS" sits.
        assert_eq!(h.hit_test((30.0, 46.0)), None);
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, RoundedRect, Text};
    use crate::tokens::{Palette, TextStyle};
    use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

    impl SidebarHeader {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            // 1) "PROJECTS" label. LabelLg (13px mono 600, +0.02em) is
            //    the closest token to the mockup's bold/tracking-wider
            //    small caps treatment.
            let style = TextStyle::LabelLg;
            let text_rect = Rect::new(
                self.rect.x + Self::LABEL_PAD_X,
                self.rect.y + (self.rect.height - style.line_height_px()) / 2.0,
                self.rect.width - Self::LABEL_PAD_X - Self::BUTTON_INSET_X,
                style.line_height_px(),
            );
            Text::new(text_rect, "PROJECTS", style, palette.on_teal).draw(ctx, fonts, dpi_scale)?;

            // 2) The `+` button.
            self.add_button().draw(ctx, fonts, palette, dpi_scale)?;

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
            .draw(ctx)?;

            Ok(())
        }
    }
}
