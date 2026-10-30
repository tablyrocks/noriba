//! #158 (spec §4.5): the taskbar's light / dark mode, which picks the tray icon's colours, and
//! the `WM_SETTINGCHANGE` that says it changed.

use windows::Win32::Foundation::LPARAM;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::w;

/// The `WM_SETTINGCHANGE` area name Windows sends when the light / dark mode changes.
const IMMERSIVE_COLOR_SET: &str = "ImmersiveColorSet";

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
