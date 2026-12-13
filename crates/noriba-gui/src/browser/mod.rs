//! #169 in-app web browser, OS-neutral half (spec §5). The web view itself
//! lives in `platform::{windows,macos}`; everything here is plain Rust.

pub mod dialog;
pub mod download_flood;
pub mod event;
pub mod focus;
pub mod link_route;
pub mod pane;
pub mod scheme_policy;
pub mod security;
pub mod state;
pub mod surface;
pub mod ua;

#[cfg(test)]
mod tests;

/// Spec §4 [login storage]: the release and the debug build keep separate
/// profiles, so a `cargo run` never touches the installed app's logins.
pub const BROWSER_STORE_RELEASE: &str = "97a22c36-f6e6-4622-9442-23ae28891400";
pub const BROWSER_STORE_DEBUG: &str = "c3b313cf-87ac-4488-9b43-dfef401bc36b";

/// The WKWebsiteDataStore identifier of this build (macOS).
pub fn browser_store_id() -> &'static str {
    if cfg!(debug_assertions) {
        BROWSER_STORE_DEBUG
    } else {
        BROWSER_STORE_RELEASE
    }
}

/// `%LOCALAPPDATA%\noriba\browser` (release) or `browser-debug`
/// (`debug_assertions`): where the Windows profile of the browser lives.
/// Never the viewer's `webview2` folder.
pub fn browser_data_dir() -> Option<std::path::PathBuf> {
    let name = if cfg!(debug_assertions) {
        "browser-debug"
    } else {
        "browser"
    };
    noriba_config::paths::data_local_dir().map(|d| d.join("noriba").join(name))
}
