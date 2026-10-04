//! OS abstraction layer: `platform::windows` (Win32) and
//! `platform::macos` (AppKit skeleton, v0.5.0-mac.1a). See v0.4.5 spec §3.

pub mod single_instance;
pub use single_instance::{
    SingleInstanceGuard, SingleInstanceStatus, acquire_single_instance, exe_hash_key,
};

#[cfg(target_os = "windows")]
pub mod windows;
#[cfg(target_os = "windows")]
pub use windows::*;

#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;
