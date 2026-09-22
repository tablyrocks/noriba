//! Focus / minimize / power-source state cached from Win32 events
//! (WM_ACTIVATE, WM_SIZE, WM_POWERBROADCAST). Pure data — no OS calls.
//! Read by App::render's power-optimization gates and by the blink-tick
//! awake predicate. Written by lifecycle setters, which are called from
//! Runner's event handlers.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowState {
    /// Foreground (has keyboard focus). Cached from WM_ACTIVATE.
    /// `true` at boot so the first frame renders normally before any
    /// WM_ACTIVATE has landed.
    pub focused: bool,
    /// Iconified. Cached from WM_SIZE(SIZE_MINIMIZED / SIZE_RESTORED /
    /// SIZE_MAXIMIZED).
    pub minimized: bool,
    /// AC vs battery. Cached from WM_POWERBROADCAST + one startup
    /// GetSystemPowerStatus probe. `Unknown` until the probe runs.
    pub power_source: PowerSource,
}

impl WindowState {
    /// Boot defaults: focused=true, minimized=false, power_source=Unknown.
    pub const fn boot() -> Self {
        Self {
            focused: true,
            minimized: false,
            power_source: PowerSource::Unknown,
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
    fn boot_defaults_are_focused_active_no_minimize_unknown_power() {
        let ws = WindowState::boot();
        assert!(
            ws.focused,
            "boot: focused=true so first frame renders normally before WM_ACTIVATE"
        );
        assert!(!ws.minimized);
        assert_eq!(ws.power_source, PowerSource::Unknown);
    }

    #[test]
    fn default_matches_boot() {
        assert_eq!(WindowState::default(), WindowState::boot());
    }

    #[test]
    fn power_source_default_is_unknown() {
        assert_eq!(PowerSource::default(), PowerSource::Unknown);
    }
}
