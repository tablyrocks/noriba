//! v0.5.0 file viewer, OS-neutral half (spec §2). The WebView itself lives
//! in `platform::{windows,macos}`; everything here is plain Rust.

pub mod layout;
pub mod state;
