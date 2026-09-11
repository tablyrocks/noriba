//! Composed widgets — spec §3.2. Each widget is a small owned struct
//! (geometry + config + InteractionState) that draws itself by
//! composing P1 primitives. Widgets do not own D2D handles; brushes
//! are minted per-draw from the shared `Palette`.
//!
//! Hit-testing is per-widget (each file defines its own `<Widget>Hit`
//! enum where meaningful); P3 will translate these into its app-wide
//! `WidgetId` scheme (spec §5.3).
//!
//! Windows-gated modules are marked with `#[cfg(target_os = "windows")]`
//! only where they hold Direct2D-typed fields. Pure-data widget structs
//! (rect, config, state) compile everywhere so unit tests keep running
//! on non-Windows CI.

pub mod badge;
pub mod icon_button;
pub mod main_terminal_container;
pub mod pill_button;
pub mod preview_card;
pub mod preview_carousel;
pub mod project_header;
pub mod project_node;
pub mod scaled_terminal_renderer;
pub mod sidebar;
pub mod sidebar_header;
pub mod splitter;
pub mod terminal_list_item;

pub use badge::Badge;
pub use icon_button::{IconButton, IconButtonSize, IconButtonVariant};
pub use main_terminal_container::{MainTerminalContainer, MainTerminalContainerHit};
pub use pill_button::{PillButton, PillButtonVariant};
pub use preview_card::{PreviewCard, PreviewCardHit};
pub use preview_carousel::{PreviewCarousel, PreviewCarouselHit};
pub use project_header::{ProjectHeader, ProjectHeaderHit, ShellKind};
pub use project_node::{ProjectNode, ProjectNodeHit};
pub use scaled_terminal_renderer::{FakeGridSample, ScaledTerminalRenderer};
pub use sidebar::{Sidebar, SidebarHit};
pub use sidebar_header::{SidebarHeader, SidebarHeaderHit};
pub use splitter::{Splitter, SplitterDragState};
pub use terminal_list_item::TerminalListItem;

use crate::tokens::{FontFamily, TextStyle};

/// Shared "clip to the header strip, paint the whole card" idiom used by
/// both `PreviewCard` and `MainTerminalContainer` to give a header band
/// square-cornered edges on the sides that meet the body while keeping
/// the card's own rounded corners at the top.
///
/// Windows-only: every consumer lives in a `win_impl` block, so without
/// the `cfg` this would be dead code (and its D2D-typed imports unused)
/// on a non-Windows build.
#[cfg(target_os = "windows")]
pub(crate) fn draw_clipped_header_band(
    ctx: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
    card_rect: crate::primitives::Rect,
    header_rect: crate::primitives::Rect,
    radius: crate::tokens::Radius,
    color: crate::tokens::Rgb,
) -> Result<(), crate::primitives::DrawError> {
    use crate::primitives::RoundedRect;
    use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
    use windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE;

    let clip = D2D_RECT_F {
        left: header_rect.x,
        top: header_rect.y,
        right: header_rect.right(),
        bottom: header_rect.bottom(),
    };
    // PushAxisAlignedClip / PopAxisAlignedClip return `()`, not a Result.
    unsafe { ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
    // Collect the result rather than `?`-ing out, so the clip is always
    // popped — even when the paint call fails — instead of being left
    // stacked on the shared device context for the rest of the frame.
    let result = RoundedRect {
        rect: card_rect,
        radius,
        fill: Some((color, 1.0)),
        stroke: None,
    }
    .draw(ctx);
    unsafe { ctx.PopAxisAlignedClip() };
    result
}

/// Rough text advance estimate, in px.
///
/// DirectWrite is the only source of truth for real metrics, but widgets
/// need a width *before* they can position siblings, and building an
/// `IDWriteTextLayout` every frame just to centre a 3-character label is
/// not worth it. Ratios are average-advance / em for the two bundled
/// families; Material Symbols glyphs are square so their ratio is 1.0.
pub(crate) fn approx_text_width(style: TextStyle, text: &str) -> f32 {
    let ratio = match style.family() {
        // Monospace: this is the exact advance, not an estimate.
        FontFamily::JetBrainsMono => 0.60,
        FontFamily::PlusJakartaSans => 0.52,
        FontFamily::MaterialSymbols => 1.0,
    };
    style.size_px() * ratio * text.chars().count() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_scales_linearly_with_character_count() {
        let one = approx_text_width(TextStyle::LabelMd, "a");
        let four = approx_text_width(TextStyle::LabelMd, "aaaa");
        assert!((four - one * 4.0).abs() < f32::EPSILON);
    }

    #[test]
    fn mono_advance_is_wider_than_sans_at_comparable_sizes() {
        // LabelLg is 13px mono, BodyMd is 14px sans — the mono glyph is
        // still the wider of the two.
        assert!(
            approx_text_width(TextStyle::LabelLg, "MMM")
                > approx_text_width(TextStyle::BodyMd, "MMM")
        );
    }

    #[test]
    fn empty_text_has_zero_width() {
        assert_eq!(approx_text_width(TextStyle::BodyMd, ""), 0.0);
    }
}
