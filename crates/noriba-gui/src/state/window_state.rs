//! Focus / minimize / power state cached from OS events (Windows:
//! WM_ACTIVATE, WM_SIZE, WM_POWERBROADCAST; macOS: NSWindowDelegate key /
//! miniaturize callbacks, the IOKit power-source run-loop source and
//! `NSProcessInfoPowerStateDidChangeNotification`). Pure data — no OS
//! calls. Read by App::render's power-optimization gates and by the
//! blink-tick awake predicate. Written by lifecycle setters, which are
//! called from the platform layers' event handlers.

/// v0.4.6 spinner tick cadence (ms) for the Running elapsed-second counter.
pub const SPINNER_TICK_MS: u64 = 66;
/// v0.4.7 deferred cadence (ms) while in the background and power-saving.
pub const SPINNER_TICK_DEFERRED_MS: u64 = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowState {
    /// Foreground (has keyboard focus). Cached from WM_ACTIVATE.
    /// `true` at boot so the first frame renders normally before any
    /// WM_ACTIVATE has landed.
    pub focused: bool,
    /// Iconified. Cached from WM_SIZE(SIZE_MINIMIZED / SIZE_RESTORED /
    /// SIZE_MAXIMIZED).
    pub minimized: bool,
    /// AC vs battery. Cached from WM_POWERBROADCAST (Windows) / the IOKit
    /// power-source notification (macOS) plus one startup probe.
    /// `Unknown` until the probe runs.
    pub power_source: PowerSource,
    /// macOS Low Power Mode (`NSProcessInfo.isLowPowerModeEnabled`),
    /// an axis independent of `power_source` (v0.5.0-mac.5a spec §2-2).
    /// Always `false` on Windows.
    pub low_power_mode: bool,
    /// Fully covered / on another Space / screen locked (macOS
    /// `NSWindowOcclusionState` without `Visible`, v0.5.0-mac.5b). `false`
    /// at boot so the first frame renders; always `false` on Windows.
    pub occluded: bool,
}

impl WindowState {
    /// Boot defaults: focused=true, minimized=false, power_source=Unknown,
    /// low_power_mode=false.
    pub const fn boot() -> Self {
        Self {
            focused: true,
            minimized: false,
            power_source: PowerSource::Unknown,
            low_power_mode: false,
            occluded: false,
        }
    }

    /// Nothing drawn could be seen: minimized or occluded. Gates Phase B
    /// of `App::render` and parks the blink / anim tick threads.
    pub fn is_hidden(&self) -> bool {
        self.minimized || self.occluded
    }

    /// Spinner tick interval for the v0.4.6 Running-elapsed counter.
    /// Background AND power-saving (battery OR Low Power Mode) AND
    /// `defer_background_ticks` (`[power] battery_defer_background_ticks`)
    /// -> [`SPINNER_TICK_DEFERRED_MS`]; anything else ->
    /// [`SPINNER_TICK_MS`]. `PowerSource::Unknown` counts as AC (safe
    /// default for RDP / Server SKUs / UPS).
    pub fn spinner_tick_interval_ms(&self, defer_background_ticks: bool) -> u64 {
        let background = !self.focused;
        let power_saving = self.power_source == PowerSource::Battery || self.low_power_mode;
        if background && power_saving && defer_background_ticks {
            SPINNER_TICK_DEFERRED_MS
        } else {
            SPINNER_TICK_MS
        }
    }
}

impl Default for WindowState {
    fn default() -> Self {
        Self::boot()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PowerSource {
    #[default]
    Unknown,
    Ac,
    Battery,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_when_minimized_or_occluded() {
        let mut s = WindowState::boot();
        assert!(!s.is_hidden());
        s.occluded = true;
        assert!(s.is_hidden());
        s.occluded = false;
        s.minimized = true;
        assert!(s.is_hidden());
    }

    #[test]
    fn boot_defaults_are_focused_active_no_minimize_unknown_power() {
        let ws = WindowState::boot();
        assert!(
            ws.focused,
            "boot: focused=true so first frame renders normally before WM_ACTIVATE"
        );
        assert!(!ws.minimized);
        assert_eq!(ws.power_source, PowerSource::Unknown);
        assert!(!ws.low_power_mode, "boot: Low Power Mode off until probed");
    }

    #[test]
    fn default_matches_boot() {
        assert_eq!(WindowState::default(), WindowState::boot());
    }

    #[test]
    fn power_source_default_is_unknown() {
        assert_eq!(PowerSource::default(), PowerSource::Unknown);
    }

    fn ws(focused: bool, power_source: PowerSource, low_power_mode: bool) -> WindowState {
        WindowState {
            focused,
            minimized: false,
            power_source,
            low_power_mode,
            occluded: false,
        }
    }

    /// v0.5.0-mac.5a spec §2-2: the 500 ms defer applies only when the
    /// window is in the background AND the machine is power-saving
    /// (on battery OR in Low Power Mode) AND the opt-out is not taken.
    #[test]
    fn spinner_tick_interval_full_matrix() {
        use PowerSource::{Ac, Battery, Unknown};
        // (focused, power, low_power, defer) -> expected
        let cases = [
            // Foreground always keeps the v0.4.6 cadence (UX priority).
            (true, Ac, false, true, SPINNER_TICK_MS),
            (true, Ac, true, true, SPINNER_TICK_MS),
            (true, Battery, false, true, SPINNER_TICK_MS),
            (true, Battery, true, true, SPINNER_TICK_MS),
            (true, Unknown, true, true, SPINNER_TICK_MS),
            // Background, not power-saving.
            (false, Ac, false, true, SPINNER_TICK_MS),
            (false, Unknown, false, true, SPINNER_TICK_MS),
            // Background + battery (v0.4.7 behaviour).
            (false, Battery, false, true, SPINNER_TICK_DEFERRED_MS),
            // Background + Low Power Mode, whatever the power source.
            (false, Ac, true, true, SPINNER_TICK_DEFERRED_MS),
            (false, Unknown, true, true, SPINNER_TICK_DEFERRED_MS),
            (false, Battery, true, true, SPINNER_TICK_DEFERRED_MS),
            // Opt-out respected on every power-saving combination.
            (false, Battery, false, false, SPINNER_TICK_MS),
            (false, Ac, true, false, SPINNER_TICK_MS),
            (false, Battery, true, false, SPINNER_TICK_MS),
        ];
        for (focused, power, low_power, defer, expected) in cases {
            assert_eq!(
                ws(focused, power, low_power).spinner_tick_interval_ms(defer),
                expected,
                "focused={focused} power={power:?} low_power={low_power} defer={defer}"
            );
        }
    }

    #[test]
    fn spinner_constants_match_the_v0_4_7_cadence() {
        assert_eq!(SPINNER_TICK_MS, 66);
        assert_eq!(SPINNER_TICK_DEFERRED_MS, 500);
    }
}
