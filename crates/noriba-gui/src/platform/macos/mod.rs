//! macOS platform layer (AppKit + CAMetalLayer). Started as the
//! v0.5.0-mac.1a `todo!()` skeleton; filled in phase by phase (mac.3:
//! `Window` services, coalesced redraw, tick timers).
//!
//! Conventions carried over from the mac.0 PoC:
//! - objc2 0.6.4 family only; check crate-bundled examples in
//!   `~/.cargo/registry` rather than the (stale) GitHub examples.
//! - Every `unsafe` block carries a `// SAFETY:` comment.
//! - Avoid class-method overrides in `define_class!` (e.g. `+layerClass`
//!   does not take effect in objc2 0.6.4).

#[doc(hidden)]
pub mod browser;
mod deadline;
pub mod dnd;
pub mod event_loop;
mod frame_cause_window;
pub mod geometry;
pub mod ime;
mod ime_gate;
pub mod input;
pub mod locale;
pub mod menu;
mod modal;
mod open_path;
pub mod os_notify;
pub mod os_state;
pub mod os_theme;
pub mod power;
pub mod redraw;
pub mod side_effects;
pub mod single_instance;
pub mod status_item;
mod status_popup;
mod status_popup_view;
#[doc(hidden)]
pub mod test_synth;
pub mod timer;
#[doc(hidden)]
pub mod viewer;
mod webview_common;
pub mod window;

pub use geometry::dip_to_px;
pub use input::{MB_LEFT, MB_MIDDLE, MB_RIGHT, MOD_ALT, MOD_CMD, MOD_CTRL, MOD_SHIFT, MouseButton};
pub use open_path::platform_is_package;
pub use os_notify::set_instance_key as init_os_notifications;
pub use os_theme::{os_apps_use_dark, os_apps_use_dark_for, set_os_apps_use_dark_for_test};
pub use redraw::RedrawScheduler;
pub use timer::{
    anim_tick_is_awake, arm_sync_watchdog, cancel_sync_watchdog, clear_tick_callbacks,
    set_anim_tick_awake, set_blink_tick_awake, start_tick_threads,
};
pub use window::Window;

#[cfg(test)]
mod tests;
