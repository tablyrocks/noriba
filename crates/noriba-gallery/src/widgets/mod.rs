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
pub mod pill_button;
pub mod project_node;
pub mod sidebar;
pub mod sidebar_header;
pub mod terminal_list_item;

pub use badge::Badge;
pub use icon_button::{IconButton, IconButtonSize, IconButtonVariant};
pub use pill_button::{PillButton, PillButtonVariant};
pub use project_node::{ProjectNode, ProjectNodeHit};
pub use sidebar::{Sidebar, SidebarHit};
pub use sidebar_header::{SidebarHeader, SidebarHeaderHit};
pub use terminal_list_item::TerminalListItem;
