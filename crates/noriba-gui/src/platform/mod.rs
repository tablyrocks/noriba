//! OS abstraction layer: `platform::windows` (Win32) and
//! `platform::macos` (AppKit skeleton, v0.5.0-mac.1a). See v0.4.5 spec §3.

#[cfg(target_os = "windows")]
pub mod windows;
#[cfg(target_os = "windows")]
pub use windows::*;

#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;
