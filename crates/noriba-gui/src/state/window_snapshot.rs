#![cfg(target_os = "windows")]

use noriba_config::settings::{WindowGeometry, WindowShowState};
use windows::Win32::UI::WindowsAndMessaging::{
    SW_SHOWMAXIMIZED, SW_SHOWMINIMIZED, SW_SHOWNORMAL, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED,
};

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;
    use windows::Win32::Foundation::{POINT, RECT};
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
}
