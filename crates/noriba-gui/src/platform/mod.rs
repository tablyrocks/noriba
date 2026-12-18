//! OS abstraction layer: `platform::windows` (Win32) and
//! `platform::macos` (AppKit skeleton, v0.5.0-mac.1a). See v0.4.5 spec §3.

pub(crate) mod frame_cause;
pub use frame_cause::FrameCause;

pub mod identity;
pub use identity::{ToastIdentity, instance_key, this_instance_key, toast_identity};

pub mod single_instance;
pub use single_instance::{
    SingleInstanceGuard, SingleInstanceStatus, acquire_single_instance,
    acquire_single_instance_with_key, activation_key, exe_hash_key, instance_key_for_exe,
    set_activation_key_for_test,
};

#[cfg(target_os = "windows")]
pub mod windows;
#[cfg(target_os = "windows")]
pub use windows::*;

#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

/// Whether `path` is an app bundle / package. Only macOS has packages;
/// the macOS layer answers for itself.
#[cfg(not(target_os = "macos"))]
#[cfg(not(target_os = "windows"))]
pub fn platform_is_package(_path: &std::path::Path) -> bool {
    false
}

/// Fallback for detecting whether OS applications use dark mode on unsupported platforms.
#[cfg(not(target_os = "macos"))]
#[cfg(not(target_os = "windows"))]
pub fn os_apps_use_dark() -> bool {
    false
}
