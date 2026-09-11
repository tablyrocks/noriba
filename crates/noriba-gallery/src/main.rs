//! noriba-gallery bin — widget development sandbox entrypoint.

#![cfg_attr(not(target_os = "windows"), allow(unused_imports))]

use anyhow::Result;

#[cfg(target_os = "windows")]
fn main() -> Result<()> {
    tracing_subscriber::fmt().init();
    tracing::info!("noriba-gallery v{} starting", noriba_gallery::VERSION);
    noriba_gallery::viewer::run()?;
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn main() -> Result<()> {
    eprintln!("noriba-gallery is Windows-only; build target is not Windows.");
    std::process::exit(1);
}
