//! v0.5.0-mac.5a spec §2-1 / §2-2: power source + Low Power Mode.

use super::test_host;
use crate::platform::macos::event_loop::PendingInput;
use crate::platform::macos::power::{
    power_source_from_type, query_low_power_mode, query_power_source,
};
use crate::state::window_state::PowerSource;

#[test]
fn providing_power_source_type_maps_ac_and_battery_only() {
    // The kIOPM*PowerKey strings IOPSGetProvidingPowerSourceType returns.
    assert_eq!(power_source_from_type("AC Power"), PowerSource::Ac);
    assert_eq!(
        power_source_from_type("Battery Power"),
        PowerSource::Battery
    );
    // UPS and anything unrecognised stay on the safe AC side (100 ms ambient grid).
    assert_eq!(power_source_from_type("UPS Power"), PowerSource::Unknown);
    assert_eq!(power_source_from_type(""), PowerSource::Unknown);
    assert_eq!(power_source_from_type("ac power"), PowerSource::Unknown);
    assert_eq!(power_source_from_type("AC Power "), PowerSource::Unknown);
}

/// FFI smoke test: exercises IOKit's copy/release pairing repeatedly. The
/// value is host-dependent, so nothing is asserted beyond "no crash/leak".
#[test]
fn query_power_source_ffi_smoke() {
    for _ in 0..1_000 {
        let _ = query_power_source();
    }
}

/// FFI smoke test: exercises `NSProcessInfo.isLowPowerModeEnabled`
/// repeatedly; the value is host-dependent.
#[test]
fn query_low_power_mode_ffi_smoke() {
    for _ in 0..1_000 {
        let _ = query_low_power_mode();
    }
}

#[test]
fn mac_host_applies_power_source_and_low_power_mode() {
    let Some(mut host) = test_host() else { return };

    host.apply(PendingInput::PowerSource(PowerSource::Battery));
    assert_eq!(
        host.app.state().window_state.power_source,
        PowerSource::Battery
    );
    host.apply(PendingInput::Focus(false));
    assert_eq!(host.app.ambient_frame_interval_ms(), 250, "battery + bg");

    host.apply(PendingInput::PowerSource(PowerSource::Ac));
    assert_eq!(host.app.ambient_frame_interval_ms(), 100, "AC + bg");

    host.apply(PendingInput::LowPowerMode(true));
    assert!(host.app.state().window_state.low_power_mode);
    assert_eq!(host.app.ambient_frame_interval_ms(), 250, "AC + bg + LPM");

    host.apply(PendingInput::LowPowerMode(false));
    assert!(!host.app.state().window_state.low_power_mode);
    assert_eq!(host.app.ambient_frame_interval_ms(), 100);
}
