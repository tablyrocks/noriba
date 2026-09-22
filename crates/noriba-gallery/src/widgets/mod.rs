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
pub mod modal_frame;
pub mod pill_button;
pub mod preview_card;
pub mod preview_carousel;
pub mod project_header;
pub mod project_node;
pub mod scaled_terminal_renderer;
pub mod sidebar;
pub mod sidebar_header;
pub mod splitter;
pub mod terminal_backdrop;
pub mod terminal_list_item;
pub mod toast;

pub use badge::Badge;
pub use icon_button::{IconButton, IconButtonSize, IconButtonVariant};
pub use main_terminal_container::{MainTerminalContainer, MainTerminalContainerHit, StatusLabel};
pub use modal_frame::ModalFrame;
pub use pill_button::{PillButton, PillButtonVariant};
pub use preview_card::{
    PreviewCard, PreviewCardHit, PreviewStatusOverlay, STATUS_FAILED_COLOR, STATUS_RUNNING_COLOR,
    STATUS_SUCCESS_COLOR,
};
pub use preview_carousel::{PreviewCarousel, PreviewCarouselHit};
pub use project_header::{ProjectHeader, ProjectHeaderHit, ShellKind};
pub use project_node::{ProjectNode, ProjectNodeHit};
pub use scaled_terminal_renderer::ScaledTerminalRenderer;
pub use sidebar::{Sidebar, SidebarHit};
pub use sidebar_header::{SidebarHeader, SidebarHeaderHit};
pub use splitter::{Splitter, SplitterDragState};
pub use terminal_backdrop::{BackdropTone, TerminalBackdrop};
pub use terminal_list_item::{TerminalBadges, TerminalListItem, elision_margin_for};
pub use toast::*;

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
