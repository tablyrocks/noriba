//! v0.5.0 file viewer, OS-neutral half (spec §2). The WebView itself lives
//! in `platform::{windows,macos}`; everything here is plain Rust.

pub mod ipc;
pub mod keys;
pub mod layout;
pub mod session_env;
pub mod state;
pub mod surface;
pub mod url;
pub mod watch;

/// The origin the viewer page is served from (relative image URLs resolve
/// against it): the WebView2 virtual host on Windows, the custom scheme
/// on macOS.
pub fn page_origin() -> &'static str {
    if cfg!(windows) {
        noriba_viewer::shell::WINDOWS_ORIGIN
    } else {
        noriba_viewer::shell::MACOS_ORIGIN
    }
}
