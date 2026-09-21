#![cfg(target_os = "windows")]

//! Compatibility re-export — `normalize_placement` is a Win32-touching
//! `WINDOWPLACEMENT` conversion, so it lives in `platform/windows/geometry.rs`
//! per the v0.4.5 platform split (spec §3.2.3: pure Rust `state/`, Win32 in
//! `platform/`). Kept here so existing `state::window_snapshot::*` call
//! sites keep compiling verbatim.

pub use crate::platform::windows::normalize_placement;
