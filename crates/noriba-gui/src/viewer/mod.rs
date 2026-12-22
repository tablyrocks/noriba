//! v0.5.0 file viewer, OS-neutral half (spec §2). The WebView itself lives
//! in `platform::{windows,macos}`; everything here is plain Rust.

pub mod crash;
pub mod ipc;
pub mod keys;
pub mod layout;
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub mod mouse;
pub mod page_script;
pub mod page_sync;
pub mod resource;
pub mod session_env;
pub mod state;
pub mod surface;
pub mod url;
pub mod watch;

/// Where WebView2 keeps its profile (spec §5.1): resolved once at startup
/// and handed to the App, like `hook_dir` (Windows `noriba-dirs` ignores env
/// overrides, so tests pass a temp folder instead).
pub fn webview_data_dir() -> Option<std::path::PathBuf> {
    noriba_config::paths::data_local_dir().map(|d| d.join("noriba").join("webview2"))
}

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
