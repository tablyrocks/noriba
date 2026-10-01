#![cfg(target_os = "windows")]
//! QA WIN-010: the restored window geometry. Pure planning (`resolve_restore`,
//! `restore_placement`) and, on a shown no-activate test window, the
//! `SetWindowPlacement` -> `GetWindowPlacement` round trip.

use noriba_config::settings::{WindowGeometry, WindowShowState};
use noriba_gui::window::{
    INITIAL_CLIENT_SIZE, PersistedWindow, Window, compute_primary_center_default, resolve_restore,
    restore_placement,
};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GetForegroundWindow, SW_SHOWMAXIMIZED, SW_SHOWNORMAL,
};

fn geometry(x: i32, y: i32, w: i32, h: i32, show_state: WindowShowState) -> WindowGeometry {
    WindowGeometry {
        normal_x: x,
        normal_y: y,
        normal_width: w,
        normal_height: h,
        show_state,
    }
}

#[test]
fn on_screen_geometry_is_kept() {
    let pw = resolve_restore(Some(geometry(
        100,
        120,
        900,
        640,
        WindowShowState::Maximized,
    )));
    assert_eq!(
        pw,
        Some(PersistedWindow {
            normal_x: 100,
            normal_y: 120,
            normal_width: 900,
            normal_height: 640,
            maximized: true,
        })
    );
    assert_eq!(resolve_restore(None), None);
}

#[test]
fn offscreen_and_degenerate_geometry_fall_back_to_the_primary_centre() {
    let centre = compute_primary_center_default();
    for g in [
        geometry(99_999, 120, 900, 640, WindowShowState::Normal),
        geometry(100, 120, 0, 640, WindowShowState::Normal),
        geometry(100, 120, 900, -5, WindowShowState::Maximized),
    ] {
        assert_eq!(resolve_restore(Some(g.clone())), Some(centre), "{g:?}");
    }
}

#[test]
fn primary_centre_default_is_centred_in_the_work_area() {
    let pw = compute_primary_center_default();
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let hmon = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    assert!(unsafe { GetMonitorInfoW(hmon, &mut mi) }.as_bool());
    let work = mi.rcWork;
    assert_eq!(
        (pw.normal_width, pw.normal_height),
        (INITIAL_CLIENT_SIZE.0 as i32, INITIAL_CLIENT_SIZE.1 as i32)
    );
    let cx = pw.normal_x + pw.normal_width / 2;
    let cy = pw.normal_y + pw.normal_height / 2;
    assert!((cx - (work.left + work.right) / 2).abs() <= 1);
    assert!((cy - (work.top + work.bottom) / 2).abs() <= 1);
    assert!(!pw.maximized);
}

#[test]
fn restore_placement_builds_the_v0_3_4_windowplacement() {
    let pw = PersistedWindow {
        normal_x: 10,
        normal_y: 20,
        normal_width: 300,
        normal_height: 200,
        maximized: true,
    };
    let wp = restore_placement(&pw);
    assert_eq!(wp.showCmd, SW_SHOWMAXIMIZED.0 as u32);
    let r = wp.rcNormalPosition;
    assert_eq!((r.left, r.top, r.right, r.bottom), (10, 20, 310, 220));
    assert_eq!((wp.ptMinPosition.x, wp.ptMaxPosition.y), (-1, -1));
    let wp = restore_placement(&PersistedWindow {
        maximized: false,
        ..pw
    });
    assert_eq!(wp.showCmd, SW_SHOWNORMAL.0 as u32);
}

// Task 0 spike line 7: SetWindowPlacement keeps the foreground.

fn round_trip(maximized: bool) -> WindowGeometry {
    let before = unsafe { GetForegroundWindow() };
    let window = Window::create_test_with_real_proc_shown().expect("shown test window");
    let pw = PersistedWindow {
        normal_x: 100,
        normal_y: 120,
        normal_width: 900,
        normal_height: 640,
        maximized,
    };
    let cmd = window.apply_restore_placement(&pw);
    assert_eq!(
        cmd,
        if maximized {
            SW_SHOWMAXIMIZED
        } else {
            SW_SHOWNORMAL
        }
    );
    let g = window.geometry().expect("GetWindowPlacement");
    assert_eq!(
        unsafe { GetForegroundWindow() },
        before,
        "the test window never takes the foreground"
    );
    unsafe {
        let _ = DestroyWindow(window.hwnd());
    }
    g
}

#[test]
fn normal_placement_round_trips_through_a_real_window() {
    assert_eq!(
        round_trip(false),
        geometry(100, 120, 900, 640, WindowShowState::Normal)
    );
}

#[test]
fn maximized_placement_round_trips_through_a_real_window() {
    assert_eq!(
        round_trip(true),
        geometry(100, 120, 900, 640, WindowShowState::Maximized)
    );
}
