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
use crate::device::DeviceKind;

/// Failed hardware attempts after which the next rebuild uses WARP.
pub(crate) const HARDWARE_ATTEMPTS_BEFORE_WARP: u32 = 5;
/// While on WARP, how long to wait before trying the hardware driver again.
pub(crate) const HARDWARE_RETRY_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);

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
    /// Failed WARP creations / rebuilds since the last WARP success (logged).
    pub(crate) warp_failures: u32,
    /// When the hardware driver was last tried (a rebuild attempt or the
    /// retry from WARP); the 60 s retry interval counts from here.
    pub(crate) last_hardware_try: Option<std::time::Instant>,
    /// Test injection: added to `Instant::now()` by `now`.
    pub(crate) clock_offset: std::time::Duration,
    /// Test injection: the next `end_frame` acts as if `EndDraw` returned
    /// `D2DERR_RECREATE_TARGET`.
    pub(crate) fail_end_draw: bool,
    /// Test injection: the next rebuild fails after its device was created.
    pub(crate) fail_rebuild_step: bool,
    /// Test injection: the next `ensure_device` sees `DXGI_ERROR_DEVICE_RESET`.
    pub(crate) simulate_loss: bool,
    /// Test injection: the next `n` device creations fail with `DeviceLost`.
    pub(crate) fail_creations: u32,
}

impl Recovery {
    /// The clock the policy reads: the real one plus the test offset.
    pub(crate) fn now(&self) -> std::time::Instant {
        std::time::Instant::now() + self.clock_offset
    }

    /// The driver the next rebuild uses: WARP once five hardware attempts
    /// in a row have failed, else hardware. A hardware choice is an attempt,
    /// so it starts the 60 s retry interval at `now`.
    pub(crate) fn next_kind(&mut self, now: std::time::Instant) -> DeviceKind {
        if self.hardware_failures >= HARDWARE_ATTEMPTS_BEFORE_WARP {
            DeviceKind::Warp
        } else {
            self.last_hardware_try = Some(now);
            DeviceKind::Hardware
        }
    }

    /// True while on WARP and the 60 s since the last hardware attempt have
    /// passed, so `ensure_device` should try the hardware driver again.
    pub(crate) fn hardware_retry_due(&self, now: std::time::Instant) -> bool {
        self.last_hardware_try
            .is_none_or(|t| now.saturating_duration_since(t) >= HARDWARE_RETRY_INTERVAL)
    }

    /// The single place the failure counters change: a hardware success
    /// clears the hardware count, a failure adds to it; WARP has its own.
    pub(crate) fn note_result(&mut self, kind: DeviceKind, ok: bool) {
        let count = match kind {
            DeviceKind::Hardware => &mut self.hardware_failures,
            DeviceKind::Warp => &mut self.warp_failures,
        };
        if ok {
            *count = 0;
        } else {
            *count += 1;
        }
    }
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
    use std::time::{Duration, Instant};

    #[test]
    fn next_kind_is_warp_from_the_sixth_attempt() {
        let mut r = Recovery::default();
        let now = Instant::now();
        for attempt in 1..=5 {
            assert_eq!(r.next_kind(now), DeviceKind::Hardware, "attempt {attempt}");
            r.note_result(DeviceKind::Hardware, false);
        }
        assert_eq!(r.hardware_failures, 5);
        assert_eq!(r.next_kind(now), DeviceKind::Warp, "sixth attempt");
    }

    #[test]
    fn hardware_success_resets_the_failure_count() {
        let mut r = Recovery::default();
        for _ in 0..4 {
            r.note_result(DeviceKind::Hardware, false);
        }
        r.note_result(DeviceKind::Hardware, true);
        assert_eq!(r.hardware_failures, 0);
        // A WARP result never touches the hardware count.
        r.note_result(DeviceKind::Hardware, false);
        r.note_result(DeviceKind::Warp, true);
        assert_eq!(r.hardware_failures, 1);
    }

    #[test]
    fn hardware_retry_is_due_after_sixty_seconds() {
        let mut r = Recovery::default();
        let t0 = Instant::now();
        assert!(r.hardware_retry_due(t0), "no attempt yet");
        r.last_hardware_try = Some(t0);
        assert!(!r.hardware_retry_due(t0 + Duration::from_secs(59)));
        assert!(r.hardware_retry_due(t0 + Duration::from_secs(60)));
    }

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
