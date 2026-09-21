//! OS abstraction layer. Today: Windows only (`platform::windows`).
//! Reserved future slot: `platform::macos`. See spec §3.

#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(target_os = "windows")]
pub use windows::*;
