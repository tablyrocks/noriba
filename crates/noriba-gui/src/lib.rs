//! noriba-gui library surface — the shared module set that both
//! `main.rs` (the bin) and `tests/*.rs` (integration tests) pull from.
//! `main_windows.rs` wires up the event loop on Windows (dispatched from
//! `main.rs`'s `#[cfg(target_os = "windows")]` entry point); everything
//! referenced from tests must go through this file.

pub mod animation;
#[cfg(target_os = "windows")]
pub mod app;
pub mod cli;
#[cfg(target_os = "windows")]
pub mod clipboard;
pub mod composition;
pub mod crash;
pub mod cwd_sync;
pub mod dispatch;
#[allow(dead_code)]
pub mod drop;
pub mod hit_test;
pub mod input;
pub mod layout;
pub mod platform;
pub mod session;
#[cfg(target_os = "windows")]
pub mod shadows;
pub mod shell_integration; // v0.4.6
pub mod shortcut;
pub mod state;
#[cfg(target_os = "windows")]
pub mod wheel;
pub mod widget_id;
pub mod widget_tree;
#[cfg(target_os = "windows")]
pub mod window;
