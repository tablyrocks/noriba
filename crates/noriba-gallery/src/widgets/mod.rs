//! Composed widgets — spec §3.2. Each widget is a small owned struct
//! (geometry + config + InteractionState) that draws itself by
//! composing P1 primitives. Widgets do not own D2D handles; brushes
//! are minted per-draw from the shared `Palette`.
//!
//! Hit-testing is per-widget (each file defines its own `<Widget>Hit`
//! enum where meaningful); P3 will translate these into its app-wide
//! `WidgetId` scheme (spec §5.3).
//!
//! Widgets draw through `noriba_render::Canvas` and compile on every
//! target, including `ScaledTerminalRenderer::draw`, which nests the
//! backend-neutral `GridPainter`.

pub mod badge;
pub mod icon_button;
pub mod main_terminal_container;
pub mod modal_frame;
pub mod pill_button;
pub mod preview_card;
pub mod preview_carousel;
pub mod project_header;
pub mod project_node;
pub mod project_rail;
pub mod scaled_terminal_renderer;
pub mod sidebar;
pub mod sidebar_header;
pub mod sidebar_panel;
pub mod sidebar_rail;
pub mod splitter;
pub mod status_badges;
pub mod terminal_backdrop;
pub mod terminal_list_item;
pub mod toast;
pub mod viewer_container;

pub use badge::Badge;
pub use icon_button::{IconButton, IconButtonSize, IconButtonVariant};
pub use main_terminal_container::{MainTerminalContainer, MainTerminalContainerHit, StatusLabel};
pub use modal_frame::ModalFrame;
pub use pill_button::{PillButton, PillButtonVariant};
pub use preview_card::{PreviewCard, PreviewCardHit, StatusTone};
pub use preview_carousel::{PreviewCarousel, PreviewCarouselHit};
pub use project_header::{ProjectHeader, ProjectHeaderHit};
pub use project_node::{ProjectNode, ProjectNodeHit};
pub use project_rail::{ProjectRail, ProjectRailHit, RailTile, tile_label, wait_dot_text};
pub use scaled_terminal_renderer::ScaledTerminalRenderer;
pub use sidebar::{Sidebar, SidebarHit};
pub use sidebar_header::{SidebarHeader, SidebarHeaderHit};
pub use sidebar_panel::{PanelSection, SidebarPanel, SidebarPanelHit, heading_text};
pub use sidebar_rail::{
    RailCell, RailProject, RailTerminal, SidebarRail, SidebarRailHit, initial_of, terminal_glyph,
};
pub use splitter::{Splitter, SplitterDragState};
pub use status_badges::{
    BADGE_SIZE_PX, BadgeKind, draw_badge, draw_emoji_badge, draw_os_badge, os_badge_panes,
};
pub use terminal_backdrop::{BackdropTone, TerminalBackdrop};
pub use terminal_list_item::{TerminalBadges, TerminalListItem, elision_margin_for};
pub use toast::*;
pub use viewer_container::ViewerContainer;

/// Shared "clip to the header strip, paint the whole card" idiom used by
/// both `PreviewCard` and `MainTerminalContainer` to give a header band
/// square-cornered edges on the sides that meet the body while keeping
/// the card's own rounded corners at the top.
pub(crate) fn draw_clipped_header_band(
    canvas: &mut dyn noriba_render::Canvas,
    card_rect: crate::primitives::Rect,
    header_rect: crate::primitives::Rect,
    radius: crate::tokens::Radius,
    color: crate::tokens::Rgb,
) {
    use crate::primitives::RoundedRect;
    use noriba_render::{Bounds, ClipShape};

    canvas.push_clip(ClipShape::Rect {
        bounds: Bounds::from(header_rect),
        antialiased: true,
    });
    RoundedRect {
        rect: card_rect,
        radius,
        fill: Some((color, 1.0)),
        stroke: None,
    }
    .draw(canvas);
    canvas.pop_clip();
}
