//! `App`'s cached OS window state setters and the blink-tick predicate
//! (v0.4.7 / v0.5.0-mac.5a), split out of `lifecycle.rs` in v0.5.0-mac.5b.

use crate::state::window_state::PowerSource;

use super::super::App;

#[cfg(test)]
thread_local! {
    /// The value this thread last handed to the platform blink tick (the real
    /// tick source is process-global, so parallel tests cannot read it).
    static LAST_BLINK_TICK_AWAKE: std::cell::Cell<Option<bool>> =
        const { std::cell::Cell::new(None) };
}

#[cfg(test)]
impl App {
    /// The value this thread's last `refresh_blink_tick_awake` computed.
    pub(crate) fn last_blink_tick_awake() -> Option<bool> {
        LAST_BLINK_TICK_AWAKE.with(|c| c.get())
    }
}

impl App {
    /// v0.4.7: composite predicate deciding whether the blink thread
    /// should be awake. All five conditions AND-composed; any false = park.
    /// v0.5.17: a remote terminal draws no blinking cursor, so it only counts
    /// as something that blinks while the reply panel (whose field caret
    /// blinks) is open.
    /// Exposed as `#[doc(hidden)] pub` for test access; internal callers use
    /// this via `refresh_blink_tick_awake`.
    #[doc(hidden)]
    pub fn should_blink_tick(&self) -> bool {
        self.cursor_blinking
            && self.state.window_state.focused
            && !self.state.window_state.is_hidden()
            && self.state.modal_stack.is_empty()
            && self.state.active_terminal.is_some()
            && (!self.active_is_remote() || self.state.remote_input.is_some())
    }

    /// v0.4.7: compute `should_blink_tick` and drive the blink thread.
    /// Called from every AppState mutation that could flip the predicate.
    pub fn refresh_blink_tick_awake(&self) {
        #[cfg(test)]
        LAST_BLINK_TICK_AWAKE.with(|c| c.set(Some(self.should_blink_tick())));
        #[cfg(target_os = "windows")]
        crate::platform::windows::set_blink_tick_awake(self.should_blink_tick());
        #[cfg(target_os = "macos")]
        crate::platform::macos::timer::set_blink_tick_awake(self.should_blink_tick());
    }

    /// v0.4.7: apply a focus change from WM_ACTIVATE. Idempotent — a
    /// repeated call with the same value is a no-op (no condvar touch,
    /// no invalidate). Non-Windows builds behave identically for tests.
    pub fn set_window_focus(&mut self, focused: bool) {
        if self.state.window_state.focused == focused {
            return;
        }
        self.state.window_state.focused = focused;
        if focused {
            self.restart_download_guards();
            self.note_user_selected();
        }
        if !focused {
            self.drop_link_hover_on_focus_loss();
            self.clear_tooltip();
            self.cancel_rail_drag();
            self.settle_viewer_fit();
        }
        self.refresh_blink_tick_awake();
        // Cursor visual (filled ↔ hollow) changes with focus, so redraw.
        self.invalidate();
        // v0.4.23: a minimized Windows window gets no WM_PAINT, so report now.
        self.sync_focus_reports();
    }

    /// v0.4.7: apply a minimize / restore change from WM_SIZE. Idempotent
    /// on both edges — SIZE_RESTORED fires on any resize, so the "already
    /// restored" case MUST be a no-op (Review Focus #2). Restore path
    /// calls `invalidate()` so the first visible frame paints promptly;
    /// minimize path does not (a paint would be wasted work).
    pub fn set_window_minimized(&mut self, minimized: bool) {
        if self.state.window_state.minimized == minimized {
            return;
        }
        self.state.window_state.minimized = minimized;
        if minimized {
            self.clear_tooltip();
            self.release_viewer_fit();
        }
        self.refresh_blink_tick_awake();
        self.refresh_anim_tick_awake();
        if !minimized {
            self.restart_download_guards();
            self.invalidate();
        }
    }

    /// v0.5.0-mac.5b: apply an occlusion change (`windowDidChangeOcclusionState:`).
    /// Idempotent. Becoming visible invalidates fully so output that
    /// arrived while hidden is painted (spec 3-5).
    pub fn set_window_occluded(&mut self, occluded: bool) {
        if self.state.window_state.occluded == occluded {
            return;
        }
        self.state.window_state.occluded = occluded;
        self.refresh_blink_tick_awake();
        self.refresh_anim_tick_awake();
        if !occluded {
            self.restart_download_guards();
            self.invalidate();
        }
    }

    /// Whether nothing drawn could be seen (minimized or occluded).
    pub fn is_window_hidden(&self) -> bool {
        self.state.window_state.is_hidden()
    }

    /// v0.4.7: apply a power-source change from WM_POWERBROADCAST (Windows),
    /// the IOKit power-source notification (macOS, v0.5.0-mac.5a) or the
    /// startup probe. No `refresh_blink_tick_awake` — blink rate is
    /// power-independent (spec §1.2). `ambient_frame_interval_ms` reads
    /// this fresh at each render, no cache invalidation needed.
    pub fn set_power_source(&mut self, src: PowerSource) {
        self.state.window_state.power_source = src;
    }

    /// v0.5.0-mac.5a: apply a macOS Low Power Mode change
    /// (`NSProcessInfoPowerStateDidChangeNotification` or the startup
    /// probe). Idempotent; like `set_power_source` it touches neither the
    /// blink thread nor the view — only the ambient cadence reads it.
    /// Never called on Windows, where the flag stays `false`.
    pub fn set_window_low_power_mode(&mut self, on: bool) {
        self.state.window_state.low_power_mode = on;
    }

    /// #148 / #158: interval of the ambient grid, which carries background
    /// output, preview refreshes and the header label's deadline (it took
    /// over v0.4.7's deferred spinner tick). Foreground OR not power-saving OR
    /// opt-out -> 100 ms; background AND (battery OR Low Power Mode) AND
    /// opt-in -> 250 ms (decision in `WindowState::motion_frame_interval_ms`).
    pub fn ambient_frame_interval_ms(&self) -> u64 {
        self.state
            .window_state
            .motion_frame_interval_ms(self.settings.power.battery_defer_background_ticks)
    }
}
