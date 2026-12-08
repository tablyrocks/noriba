//! noriba-gui library surface — the shared module set that both
//! `main.rs` (the bin) and `tests/*.rs` (integration tests) pull from.
//! `main_windows.rs` wires up the event loop on Windows (dispatched from
//! `main.rs`'s `#[cfg(target_os = "windows")]` entry point); everything
//! referenced from tests must go through this file.

pub mod animation;
pub mod browser; // #169
// `noriba-gui` only supports Windows and macOS (`window`/`wheel`/`shadows`
// and `state/modal` (`use crate::app::App`) are ungated, so the crate does
// not build on any other target anyway). This gate exists because `App`
// depends on `PlatformBackend` (`noriba_render::d2d::D2dBackend` on
// Windows, `noriba_render::metal::MetalBackend` on macOS), which is only
// defined on those two OSes — gate the module itself rather than let an
// unsupported target fail deep inside `app/mod.rs` on an undefined type.
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub mod app;
pub mod attention; // v0.4.23
pub mod cli;
#[cfg(target_os = "windows")]
pub mod clipboard;
pub mod cocoa_geometry;
pub mod composition;
pub mod crash;
pub mod cwd_sync;
pub mod dirty_region;
pub mod dispatch;
#[allow(dead_code)]
pub mod drop;
pub mod hit_test;
pub mod input;
pub mod layout;
pub mod locale; // v0.5.0-mac.6
pub mod messaging; // v0.5.4
pub mod modal_surface;
pub mod os_notify; // v0.5.2
pub mod passcode_store; // #332
pub mod platform;
pub mod session;
pub mod shadows;
pub mod shell_integration; // v0.4.6
pub mod shell_probe; // #359
pub mod shortcut;
pub mod state;
pub mod status_item; // #144
#[doc(hidden)]
pub mod test_runner; // v0.4.18
pub mod viewer; // v0.5.0
pub mod wheel;
pub mod widget_id;
pub mod widget_tree;
pub mod window;
