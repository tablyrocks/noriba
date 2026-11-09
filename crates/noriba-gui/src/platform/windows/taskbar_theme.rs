//! #158 (spec §4.5): the taskbar's light / dark mode, which picks the tray icon's colours, and
//! the `WM_SETTINGCHANGE` that says it changed.

use std::sync::atomic::{AtomicI32, Ordering};

use windows::Win32::Foundation::LPARAM;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::w;

/// Test hook override for `os_apps_use_dark()`.
/// -1: no override (real registry query)
///  0: force light (false)
///  1: force dark (true)
static TEST_APPS_USE_DARK: AtomicI32 = AtomicI32::new(-1);

/// The `WM_SETTINGCHANGE` area name Windows sends when the light / dark mode changes.
const IMMERSIVE_COLOR_SET: &str = "ImmersiveColorSet";

/// Whether Windows applications use dark mode.
///
/// Reads HKCU `...\Themes\Personalize` `AppsUseLightTheme` (DWORD).
/// If `AppsUseLightTheme == 0`, dark mode is enabled.
/// If the value is missing or an error occurs, falls back to `taskbar_uses_dark()`.
pub fn app_uses_dark() -> bool {
    let test_override = TEST_APPS_USE_DARK.load(Ordering::Relaxed);
    if test_override >= 0 {
        return test_override != 0;
    }

    let mut value = 0u32;
    let mut bytes = size_of::<u32>() as u32;
    // SAFETY: both names are static NUL-terminated wide strings; the call writes at most
    // `bytes` (4) bytes into `value`.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut bytes),
        )
    };
    app_dark_from(read.is_ok().then_some(value))
}

/// Computes whether app mode is dark given an optional `AppsUseLightTheme` registry value.
/// If `AppsUseLightTheme` is present, 0 means dark mode, non-zero means light.
/// If missing, falls back to `taskbar_uses_dark()`.
pub(super) fn app_dark_from(apps_use_light_theme: Option<u32>) -> bool {
    match apps_use_light_theme {
        Some(v) => v == 0,
        None => taskbar_uses_dark(),
    }
}

/// Sets an override for `app_uses_dark()` during automated tests.
/// Passing `None` clears the override.
#[doc(hidden)]
pub fn set_os_apps_use_dark_for_test(dark: Option<bool>) {
    let val = match dark {
        None => -1,
        Some(false) => 0,
        Some(true) => 1,
    };
    TEST_APPS_USE_DARK.store(val, Ordering::Relaxed);
}

/// Whether the taskbar is dark: HKCU `...\Themes\Personalize` `SystemUsesLightTheme` is 0.
pub fn taskbar_uses_dark() -> bool {
    let mut value = 0u32;
    let mut bytes = size_of::<u32>() as u32;
    // SAFETY: both names are static NUL-terminated wide strings; the call writes at most
    // `bytes` (4) bytes into `value`.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut bytes),
        )
    };
    dark_from(read.is_ok().then_some(value))
}

/// The taskbar mode of a `SystemUsesLightTheme` value; a missing value is dark (the Windows 11
/// default taskbar).
fn dark_from(system_uses_light_theme: Option<u32>) -> bool {
    system_uses_light_theme.is_none_or(|v| v == 0)
}

/// Whether a `WM_SETTINGCHANGE` `lParam` names the light / dark mode (`"ImmersiveColorSet"`).
///
/// # Safety
/// `lparam` is null or points at a NUL-terminated UTF-16 string, as `WM_SETTINGCHANGE` passes.
pub(super) unsafe fn names_immersive_color_set(lparam: LPARAM) -> bool {
    let ptr = lparam.0 as *const u16;
    if ptr.is_null() {
        return false;
    }
    let mut expected = IMMERSIVE_COLOR_SET.encode_utf16().chain([0]);
    let mut i = 0;
    loop {
        // SAFETY: the string is NUL-terminated and the loop stops at its NUL or at the first
        // unit that differs from `expected` (which ends with its own NUL).
        let unit = unsafe { *ptr.add(i) };
        match expected.next() {
            Some(want) if want == unit => {
                if unit == 0 {
                    return true;
                }
            }
            _ => return false,
        }
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    #[test]
    fn a_missing_or_zero_light_theme_value_is_a_dark_taskbar() {
        assert!(dark_from(None));
        assert!(dark_from(Some(0)));
        assert!(!dark_from(Some(1)));
    }

    #[test]
    fn app_dark_from_evaluates_apps_use_light_theme() {
        assert!(app_dark_from(Some(0)));
        assert!(!app_dark_from(Some(1)));
        // When None, it falls back to taskbar_uses_dark()
        assert_eq!(app_dark_from(None), taskbar_uses_dark());
    }

    #[test]
    fn test_override_controls_app_uses_dark() {
        set_os_apps_use_dark_for_test(Some(true));
        assert!(app_uses_dark());
        set_os_apps_use_dark_for_test(Some(false));
        assert!(!app_uses_dark());
        set_os_apps_use_dark_for_test(None);
    }

    #[test]
    fn only_immersive_color_set_names_the_appearance() {
        let names = |s: &str| {
            let w = wide(s);
            // SAFETY: `w` is NUL-terminated and outlives the call.
            unsafe { names_immersive_color_set(LPARAM(w.as_ptr() as isize)) }
        };
        assert!(names("ImmersiveColorSet"));
        assert!(!names("ImmersiveColorSetX"));
        assert!(!names("Immersive"));
        assert!(!names("Policy"));
        assert!(!names(""));
        // SAFETY: a null lParam is allowed.
        assert!(!unsafe { names_immersive_color_set(LPARAM(0)) });
    }
}
