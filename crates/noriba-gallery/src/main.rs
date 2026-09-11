//! noriba-gallery bin — widget development sandbox.
//!
//! Phase 1 Task 1 scaffold: opens a bare Win32 window that clears to
//! Mint canvas background (#F4FAF8) via Direct2D and does nothing else.
//! Later tasks populate a scrollable canvas with primitives.

#![cfg_attr(not(target_os = "windows"), allow(unused_imports))]

use anyhow::Result;

#[cfg(target_os = "windows")]
fn main() -> Result<()> {
    tracing_subscriber::fmt().init();
    tracing::info!("noriba-gallery v{} starting", noriba_gallery::VERSION);
    // Real window loop lands in Task 11. For now just prove the crate
    // builds and starts.
    tracing::info!("Task 1 scaffold — no window yet, exiting normally");
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn main() -> Result<()> {
    eprintln!("noriba-gallery is Windows-only; build target is not Windows.");
    std::process::exit(1);
}
