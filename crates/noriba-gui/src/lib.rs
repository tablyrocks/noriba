//! noriba-gui library surface — the shared module set that both
//! `main.rs` (the bin) and `tests/*.rs` (integration tests) pull from.
//! The bin file wires up the event loop; everything referenced from
//! tests must go through this file.

#![cfg(target_os = "windows")]

pub mod animation;
pub mod app;
pub mod cli;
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
pub mod shadows;
pub mod shell_integration; // v0.4.6
pub mod shortcut;
pub mod state;
pub mod wheel;
pub mod widget_id;
pub mod widget_tree;
pub mod window;
