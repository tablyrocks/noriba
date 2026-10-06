//! Window sizing / DPI geometry helpers. Moved out of
//! `platform/windows/mod.rs` verbatim during the v0.4.5 platform split —
//! `Window::create` (in `mod.rs`) is the primary consumer.

use noriba_config::settings::{WindowGeometry, WindowShowState};
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY, MONITORINFO,
    MonitorFromPoint, MonitorFromRect,
};
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::WindowsAndMessaging::{
    SW_SHOWMAXIMIZED, SW_SHOWMINIMIZED, SW_SHOWNORMAL, WINDOW_EX_STYLE, WINDOW_STYLE,
    WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED, WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
    WS_OVERLAPPED, WS_SYSMENU, WS_THICKFRAME,
};

/// Default window size at first open — 1280 DIPs wide × 800 tall. Task 5
/// (FIRST LIGHT) fixed value; user is free to resize afterwards.
pub const INITIAL_CLIENT_SIZE: (u32, u32) = (1280, 800);

/// Persisted window geometry restored at startup by [`Window::create`].
///
/// Constructed by the caller from whatever persistence layer holds the last
/// saved state; `window.rs` does not depend on `noriba-config` types directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PersistedWindow {
    pub normal_x: i32,
    pub normal_y: i32,
    pub normal_width: i32,
    pub normal_height: i32,
    pub maximized: bool,
}

/// Convert a device-independent pixel value to physical pixels using the given DPI scale.
pub fn dip_to_px(dip: f32, dpi_scale: f32) -> i32 {
    (dip * dpi_scale).round() as i32
}

/// Window style used by noriba's top-level window. Equivalent to
/// `WS_OVERLAPPEDWINDOW`: title bar, system menu, minimise/maximise
/// buttons, and a resize border so users can drag the edge. The P3
/// composition pipeline reflows sessions to fit their container on
/// every `WM_SIZE`, so window size is no longer derived from
/// `cols * cell * zoom`. Kept as a constant so both `CreateWindowExW`
/// and `AdjustWindowRectExForDpi` use identical style bits.
pub const FIXED_WINDOW_STYLE: WINDOW_STYLE = WINDOW_STYLE(
    WS_OVERLAPPED.0
        | WS_CAPTION.0
        | WS_SYSMENU.0
        | WS_MINIMIZEBOX.0
        | WS_MAXIMIZEBOX.0
        | WS_THICKFRAME.0,
);

/// Convert a desired *client area* size to the outer window rect Windows
/// wants for `CreateWindowExW` / `SetWindowPos`, accounting for the title
/// bar and (thin) borders our fixed-size style still carries. Kept as a
/// standalone function so `SetWindowPos` callers and `Window::create`
/// share the same arithmetic without duplicating the AdjustWindowRectEx
/// gymnastics.
///
/// The `has_menu` argument is passed to `AdjustWindowRectExForDpi`'s
/// `bMenu`: the production window has a menu bar since v0.4.24, test
/// windows do not. The result assumes a one-line menu bar; a window too
/// narrow for it wraps and gets a shorter client area, which the layout
/// reads from `WM_SIZE` anyway.
pub fn adjust_client_to_outer(
    client_w: u32,
    client_h: u32,
    dpi: u32,
    has_menu: bool,
) -> (i32, i32) {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: client_w as i32,
        bottom: client_h as i32,
    };
    unsafe {
        let _ = AdjustWindowRectExForDpi(
            &mut rect,
            FIXED_WINDOW_STYLE,
            has_menu,
            WINDOW_EX_STYLE(0),
            dpi,
        );
    }
    let outer_w = rect.right - rect.left;
    let outer_h = rect.bottom - rect.top;
    (outer_w.max(1), outer_h.max(1))
}

/// Read the user's "how many lines each wheel notch scrolls" setting
/// (`SPI_GETWHEELSCROLLLINES`, default 3). Returns 3 on failure so a
/// hostile shell environment can never leave scrolling silently dead.
/// When the OS reports `WHEEL_PAGESCROLL` (`u32::MAX`, meaning "scroll
/// a full page per notch"), clamp to `u32::MAX / 2` so downstream
/// `notches * lines` arithmetic cannot overflow — the caller then
/// treats the result as effectively "one screenful per notch".
pub fn wheel_scroll_lines() -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETWHEELSCROLLLINES, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    let mut lines: u32 = 3;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            Some(&mut lines as *mut u32 as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if ok.is_err() {
        return 3;
    }
    if lines == u32::MAX {
        return u32::MAX / 2;
    }
    lines.max(1)
}

/// Convert a Win32 [`WINDOWPLACEMENT`] snapshot into the persist-facing
/// [`WindowGeometry`], normalising minimised state into either
/// `Normal` or `Maximized` so a re-launch never opens minimised.
///
/// - `SW_SHOWMINIMIZED` + [`WPF_RESTORETOMAXIMIZED`] → [`WindowShowState::Maximized`]
/// - `SW_SHOWMINIMIZED` alone → [`WindowShowState::Normal`]
/// - `SW_SHOWMAXIMIZED` → [`WindowShowState::Maximized`]
/// - anything else → [`WindowShowState::Normal`]
pub fn normalize_placement(wp: WINDOWPLACEMENT) -> WindowGeometry {
    let mut show_cmd = wp.showCmd;
    if show_cmd == SW_SHOWMINIMIZED.0 as u32 {
        show_cmd = if wp.flags.0 & WPF_RESTORETOMAXIMIZED.0 != 0 {
            SW_SHOWMAXIMIZED.0 as u32
        } else {
            SW_SHOWNORMAL.0 as u32
        };
    }
    let show_state = if show_cmd == SW_SHOWMAXIMIZED.0 as u32 {
        WindowShowState::Maximized
    } else {
        WindowShowState::Normal
    };
    WindowGeometry {
        normal_x: wp.rcNormalPosition.left,
        normal_y: wp.rcNormalPosition.top,
        normal_width: wp.rcNormalPosition.right - wp.rcNormalPosition.left,
        normal_height: wp.rcNormalPosition.bottom - wp.rcNormalPosition.top,
        show_state,
    }
}

/// Convert the persist-facing `WindowGeometry` (settings.toml schema)
/// into `window`'s `PersistedWindow` (the `Window::create` restore
/// contract) — kept as a standalone conversion so `window.rs` does not
/// need to depend on `noriba-config` types directly.
pub fn persisted_window_from_geometry(g: WindowGeometry) -> PersistedWindow {
    PersistedWindow {
        normal_x: g.normal_x,
        normal_y: g.normal_y,
        normal_width: g.normal_width,
        normal_height: g.normal_height,
        maximized: matches!(g.show_state, WindowShowState::Maximized),
    }
}

/// Whether `pw`'s normal-position rect intersects any monitor. A saved
/// geometry that fails this (display unplugged, hand-edited settings
/// file with an absurd offset) must not be handed to `SetWindowPlacement`
/// as-is — the window would open somewhere the user can never reach or
/// see.
pub fn is_geometry_on_screen(pw: &PersistedWindow) -> bool {
    // An empty/degenerate rect is treated by `MonitorFromRect` as
    // intersecting the upper-left monitor, so reject it before ever
    // calling into Win32 — a hand-edited settings.toml with
    // normal_width/height <= 0 must fall back to the primary-center default.
    if pw.normal_width <= 0 || pw.normal_height <= 0 {
        return false;
    }
    let rect = RECT {
        left: pw.normal_x,
        top: pw.normal_y,
        right: pw.normal_x + pw.normal_width,
        bottom: pw.normal_y + pw.normal_height,
    };
    // `is_invalid` returns true when the monitor handle is null (no intersection).
    let hmon = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) };
    !hmon.is_invalid()
}

/// The off-screen-fallback default: `INITIAL_CLIENT_SIZE`, centered on
/// the primary monitor's work area (excludes the taskbar). Falls back to
/// a zero-origin rect of the same size if `GetMonitorInfoW` itself fails
/// — better than propagating an error this deep into startup.
pub fn compute_primary_center_default() -> PersistedWindow {
    let hmon = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // If GetMonitorInfoW fails, fall back to a safe zero-origin default rect.
    let ok = unsafe { GetMonitorInfoW(hmon, &mut mi) }.as_bool();
    let (cx, cy) = if ok {
        (
            (mi.rcWork.left + mi.rcWork.right) / 2,
            (mi.rcWork.top + mi.rcWork.bottom) / 2,
        )
    } else {
        (
            INITIAL_CLIENT_SIZE.0 as i32 / 2,
            INITIAL_CLIENT_SIZE.1 as i32 / 2,
        )
    };
    let w = INITIAL_CLIENT_SIZE.0 as i32;
    let h = INITIAL_CLIENT_SIZE.1 as i32;
    PersistedWindow {
        normal_x: cx - w / 2,
        normal_y: cy - h / 2,
        normal_width: w,
        normal_height: h,
        maximized: false,
    }
}

/// The placement to restore at startup from settings.toml (v0.3.4): the saved
/// geometry, or the primary-monitor centred default when it no longer
/// intersects any monitor (display unplugged, hand-edited file).
pub fn resolve_restore(g: Option<WindowGeometry>) -> Option<PersistedWindow> {
    g.map(persisted_window_from_geometry).map(|pw| {
        if is_geometry_on_screen(&pw) {
            pw
        } else {
            tracing::info!(
                "saved window geometry is off-screen, falling back to primary monitor center"
            );
            compute_primary_center_default()
        }
    })
}

/// The `WINDOWPLACEMENT` `Window::create` applies for a restored window.
pub fn restore_placement(pw: &PersistedWindow) -> WINDOWPLACEMENT {
    WINDOWPLACEMENT {
        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
        flags: windows::Win32::UI::WindowsAndMessaging::WINDOWPLACEMENT_FLAGS(0),
        showCmd: if pw.maximized {
            SW_SHOWMAXIMIZED.0 as u32
        } else {
            SW_SHOWNORMAL.0 as u32
        },
        ptMinPosition: windows::Win32::Foundation::POINT { x: -1, y: -1 },
        ptMaxPosition: windows::Win32::Foundation::POINT { x: -1, y: -1 },
        rcNormalPosition: RECT {
            left: pw.normal_x,
            top: pw.normal_y,
            right: pw.normal_x + pw.normal_width,
            bottom: pw.normal_y + pw.normal_height,
        },
    }
}

#[cfg(test)]
mod normalize_placement_tests {
    use super::*;
    use std::mem::size_of;
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::WINDOWPLACEMENT_FLAGS;

    fn placement(show_cmd: u32, flags: u32) -> WINDOWPLACEMENT {
        WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            flags: WINDOWPLACEMENT_FLAGS(flags),
            showCmd: show_cmd,
            ptMinPosition: POINT { x: -1, y: -1 },
            ptMaxPosition: POINT { x: -1, y: -1 },
            rcNormalPosition: RECT {
                left: 100,
                top: 200,
                right: 100 + 1200,
                bottom: 200 + 800,
            },
        }
    }

    #[test]
    fn normalize_showcmd_minimized_with_max_flag_becomes_maximized() {
        let wp = placement(SW_SHOWMINIMIZED.0 as u32, WPF_RESTORETOMAXIMIZED.0);
        let geo = normalize_placement(wp);
        assert_eq!(geo.show_state, WindowShowState::Maximized);
    }

    #[test]
    fn normalize_showcmd_minimized_without_flag_becomes_normal() {
        let wp = placement(SW_SHOWMINIMIZED.0 as u32, 0);
        let geo = normalize_placement(wp);
        assert_eq!(geo.show_state, WindowShowState::Normal);
    }

    #[test]
    fn normalize_showcmd_normal_passthrough() {
        let wp = placement(SW_SHOWNORMAL.0 as u32, 0);
        let geo = normalize_placement(wp);
        assert_eq!(geo.show_state, WindowShowState::Normal);
    }

    #[test]
    fn normalize_showcmd_maximized_passthrough() {
        let wp = placement(SW_SHOWMAXIMIZED.0 as u32, 0);
        let geo = normalize_placement(wp);
        assert_eq!(geo.show_state, WindowShowState::Maximized);
    }

    #[test]
    fn rect_to_window_geometry_field_mapping() {
        let wp = placement(SW_SHOWNORMAL.0 as u32, 0);
        let geo = normalize_placement(wp);
        assert_eq!(geo.normal_x, 100);
        assert_eq!(geo.normal_y, 200);
        assert_eq!(geo.normal_width, 1200);
        assert_eq!(geo.normal_height, 800);
    }

    #[test]
    fn a_menu_bar_adds_the_menu_height_at_every_dpi() {
        use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
        use windows::Win32::UI::WindowsAndMessaging::SM_CYMENU;
        for dpi in [96u32, 144, 192] {
            let (w0, h0) = adjust_client_to_outer(800, 600, dpi, false);
            let (w1, h1) = adjust_client_to_outer(800, 600, dpi, true);
            assert_eq!(w0, w1, "dpi {dpi}");
            let menu_h = unsafe { GetSystemMetricsForDpi(SM_CYMENU, dpi) };
            assert!(
                (h1 - h0 - menu_h).abs() <= 1,
                "dpi {dpi}: grew by {} for a {menu_h}px menu",
                h1 - h0
            );
        }
    }
}
