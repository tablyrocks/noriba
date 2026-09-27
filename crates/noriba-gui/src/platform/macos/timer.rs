//! Frame / blink / animation ticks via `CAMetalDisplayLink` (macOS 14+,
//! `LSMinimumSystemVersion = 14.0`). `CVDisplayLink` is not used.

/// Start the display-link driven tick source.
pub fn start_display_link() {
    todo!("v0.5.0-mac.2: CAMetalDisplayLink tick source")
}

pub fn set_anim_tick_awake(_awake: bool) {}
pub fn set_blink_tick_awake(_awake: bool) {}
