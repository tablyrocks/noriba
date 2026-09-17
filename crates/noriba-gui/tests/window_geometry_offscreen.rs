#![cfg(target_os = "windows")]

// Re-import the private helpers from main.rs by duplicating them here — this
// file is a smoke test that exercises the Win32 side of the fallback logic
// without requiring main.rs to expose them publicly.

use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY, MONITORINFO,
    MonitorFromPoint, MonitorFromRect,
};

fn rect_is_on_screen(x: i32, y: i32, w: i32, h: i32) -> bool {
    let rect = RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    };
    let hmon = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) };
    !hmon.is_invalid()
}

// Mirrors `is_geometry_on_screen` in main.rs, including its degenerate-size
// guard: `MonitorFromRect` treats an empty rect as intersecting the
// upper-left monitor, so a zero/negative-sized rect must be rejected before
// ever reaching `MonitorFromRect`.
fn geometry_is_on_screen(x: i32, y: i32, w: i32, h: i32) -> bool {
    if w <= 0 || h <= 0 {
        return false;
    }
    rect_is_on_screen(x, y, w, h)
}

#[test]
fn wildly_offscreen_rect_reports_not_on_screen() {
    // 99_999px past origin: no reasonable monitor arrangement covers this.
    assert!(!rect_is_on_screen(99_999, 99_999, 100, 100));
}

#[test]
fn primary_monitor_center_rect_reports_on_screen() {
    let hmon = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let ok = unsafe { GetMonitorInfoW(hmon, &mut mi) }.as_bool();
    assert!(
        ok,
        "primary monitor info must be available on any CI runner"
    );

    // A 200x200 rect centered on rcWork must intersect the primary monitor.
    let cx = (mi.rcWork.left + mi.rcWork.right) / 2;
    let cy = (mi.rcWork.top + mi.rcWork.bottom) / 2;
    assert!(rect_is_on_screen(cx - 100, cy - 100, 200, 200));
}

#[test]
fn zero_size_geometry_reports_not_on_screen() {
    // A hand-edited settings.toml with normal_width/height = 0 must not be
    // treated as on-screen, even though MonitorFromRect alone would return
    // the upper-left monitor for this degenerate rect at the origin.
    assert!(!geometry_is_on_screen(0, 0, 0, 0));
}

#[test]
fn negative_size_geometry_reports_not_on_screen() {
    assert!(!geometry_is_on_screen(100, 100, -10, 50));
}
