//! Compatibility shim — every previous `crate::window::X` re-exports from
//! `crate::platform::windows::X` after the v0.4.5 platform layer split.
//! New code should import from `crate::platform` directly; this shim
//! exists so integration tests and older modules keep compiling
//! verbatim.

#[cfg(target_os = "windows")]
pub use crate::platform::windows::*;

#[cfg(target_os = "macos")]
pub use crate::platform::macos::*;
