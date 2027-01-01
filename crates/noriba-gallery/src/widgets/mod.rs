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
pub mod browser_confirm_body;
pub mod browser_header;
pub mod icon_button;
pub mod main_terminal_container;
pub mod main_terminal_held;
pub mod modal_frame;
pub mod pill_button;
pub mod preview_card;
pub mod preview_carousel;
mod preview_row;
pub mod project_header;
pub mod project_rail;
pub mod remote_input_panel;
pub mod scaled_terminal_renderer;
pub mod sidebar;
pub mod sidebar_list_pane;
pub mod sidebar_panel;
pub mod splitter;
pub mod status_badges;
pub mod status_label;
pub mod status_motion;
pub mod status_popup;
pub mod terminal_backdrop;
pub mod terminal_badges;
pub mod terminal_list_item;
pub mod tooltip;
pub mod viewer_container;

pub use badge::Badge;
pub use browser_confirm_body::{BrowserConfirmBody, draw_browser_confirm_body};
pub use browser_header::{
    BrowserHeader, BrowserTargets, FittedUrl, HeaderSecurity, HeaderUrl, PaneFace,
    draw_pane_switch, fit_header_url,
};
pub use icon_button::{IconButton, IconButtonSize, IconButtonVariant};
pub use main_terminal_container::{
    HeaderAction, MainTerminalContainer, MainTerminalContainerHit, PreviewsButton,
};
pub use main_terminal_held::{held_tooltip, parked_tooltip};
pub use modal_frame::ModalFrame;
pub use pill_button::{PillButton, PillButtonVariant};
pub use preview_card::{PreviewCard, PreviewCardHit, StatusTone};
pub use preview_carousel::{PreviewCarousel, PreviewCarouselHit};
pub use preview_row::{PreviewDragView, PreviewRow};
pub use project_header::{ProjectHeader, ProjectHeaderHit};
pub use project_rail::{
    ProjectRail, ProjectRailHit, RailDragView, RailStatusIndicator, RailTile, tile_label,
    wait_dot_text,
};
pub use remote_input_panel::{
    REMOTE_INPUT_KEY_LABELS, REMOTE_INPUT_SEND_LABEL, RemoteInputPanelLayout, RemoteInputPopover,
};
pub use scaled_terminal_renderer::ScaledTerminalRenderer;
pub use sidebar::{Sidebar, SidebarHit};
pub use sidebar_list_pane::{MAX_LABEL_LINES, SidebarListHit, SidebarListPane, wrap_label};
pub use sidebar_panel::{PanelSection, SidebarPanel, SidebarPanelHit, heading_text};
pub use splitter::{Splitter, SplitterDragState};
pub use status_badges::{
    BADGE_SIZE_PX, BadgeKind, DotSurface, GlyphFont, SPINNER_PX, SPINNER_STROKE_PX,
    SPINNER_SWEEP_DEG, SPINNER_TRACK_ALPHA, STATUS_DOT_PX, StatusDot, bounced_dot_bounds,
    draw_mark, draw_status_dot, draw_working_spinner,
};
pub use status_label::{LabelPart, StatusLabel, dead_status_text, draw_status_label};
pub use status_motion::*;
pub use terminal_backdrop::{BackdropTone, TerminalBackdrop};
pub use terminal_badges::{TerminalBadges, WaitKind, elision_margin_for};
pub use terminal_list_item::TerminalListItem;
pub use tooltip::{Tooltip, TooltipSide};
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
