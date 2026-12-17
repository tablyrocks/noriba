//! Device-loss classification: which HRESULTs mean the D3D / D2D device is
//! gone and must be rebuilt (spec §5.3), and the `Recovery` state a backend
//! keeps while it rebuilds one.

use windows::Win32::Foundation::D2DERR_RECREATE_TARGET;
use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_DEVICE_HUNG, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET,
    DXGI_ERROR_DRIVER_INTERNAL_ERROR,
};
use windows::core::HRESULT;

use crate::RenderError;

/// Device-loss bookkeeping of a `D2dBackend` (spec §5.2 / §5.3).
#[derive(Default)]
pub(crate) struct Recovery {
    /// Why the device is considered lost; `None` while it is healthy. Set by
    /// `ensure_device`, cleared only by a fully successful rebuild.
    pub(crate) lost: Option<String>,
    /// Number of completed rebuilds (0 for the device the backend started with).
    pub(crate) generation: u64,
    /// Failed hardware rebuild attempts since the last success (logged).
    pub(crate) hardware_failures: u32,
    /// Test injection: the next `ensure_device` sees `DXGI_ERROR_DEVICE_RESET`.
    pub(crate) simulate_loss: bool,
    /// Test injection: the next `n` device creations fail with `DeviceLost`.
    pub(crate) fail_creations: u32,
}

/// True for exactly the five HRESULTs that mean the graphics device was
/// lost (TDR, removal, reset, driver fault, or a stale D2D target).
pub(crate) fn is_device_loss(code: HRESULT) -> bool {
    [
        D2DERR_RECREATE_TARGET,
        DXGI_ERROR_DEVICE_REMOVED,
        DXGI_ERROR_DEVICE_HUNG,
        DXGI_ERROR_DEVICE_RESET,
        DXGI_ERROR_DRIVER_INTERNAL_ERROR,
    ]
    .contains(&code)
}

/// Maps a failed call to `RenderError::DeviceLost` when its HRESULT is a
/// loss code, else to `RenderError::Hr` carrying the error text.
pub(crate) fn lost_or_hr(what: &str, e: windows::core::Error) -> RenderError {
    let code = e.code();
    if is_device_loss(code) {
        RenderError::DeviceLost(format!("{what}: 0x{:08X}", code.0 as u32))
    } else {
        RenderError::Hr(format!("{what}: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(v: u32) -> HRESULT {
        HRESULT(v as i32)
    }

    #[test]
    fn each_loss_code_is_a_device_loss() {
        for v in [
            0x8899000Cu32,
            0x887A0005,
            0x887A0006,
            0x887A0007,
            0x887A0020,
        ] {
            assert!(is_device_loss(code(v)), "0x{v:08X} must be a loss");
        }
    }

    #[test]
    fn other_failures_are_not_device_loss() {
        // E_FAIL, E_OUTOFMEMORY, D2DERR_WRONG_STATE.
        for v in [0x80004005u32, 0x8007000E, 0x88990001] {
            assert!(!is_device_loss(code(v)), "0x{v:08X} must not be a loss");
        }
    }

    #[test]
    fn lost_or_hr_maps_loss_to_device_lost() {
        let lost = windows::core::Error::from(code(0x8899000C));
        match lost_or_hr("EndDraw", lost) {
            RenderError::DeviceLost(s) => assert!(s.contains("0x8899000C"), "got {s}"),
            other => panic!("expected DeviceLost, got {other:?}"),
        }
        let other = windows::core::Error::from(code(0x80004005));
        match lost_or_hr("EndDraw", other) {
            RenderError::Hr(s) => assert!(s.starts_with("EndDraw: "), "got {s}"),
            other => panic!("expected Hr, got {other:?}"),
        }
    }
}
