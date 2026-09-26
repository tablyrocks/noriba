//! Gallery viewer — the bin half of noriba-gallery.
//!
//! Opens a Win32 window, wires it to noriba-render's GraphicsDevice
//! and RenderSurface, drives a WM_PAINT loop that clears to Mint
//! canvas bg and (in Task 12) renders every primitive in captioned
//! sections that scroll vertically.

#![cfg(target_os = "windows")]

pub mod modal_sections;
pub mod sections;
pub mod snapshot;
pub mod widget_sections;
pub mod window;

pub use window::run;
