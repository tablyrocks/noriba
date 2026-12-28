//! Gallery viewer — the bin half of noriba-gallery.
//!
//! Opens a Win32 window, wires it to noriba-render's GraphicsDevice
//! and RenderSurface, drives a WM_PAINT loop that clears to Mint
//! canvas bg and (in Task 12) renders every primitive in captioned
//! sections that scroll vertically.

mod browser_section;
pub mod modal_sections;
mod remote_input_section;
mod remote_key_layout_mockup;
pub mod sections;
mod sidebar_v0516_section;
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub mod snapshot;
mod status_marks_section;
mod status_popup_section;
mod tooltip_section;
pub mod widget_sections;

#[cfg(target_os = "windows")]
pub mod window;
#[cfg(target_os = "windows")]
pub use window::run;

#[cfg(target_os = "macos")]
pub mod window_macos;
#[cfg(target_os = "macos")]
pub use window_macos::run;
