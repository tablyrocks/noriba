//! Reads the default WSL distribution name from the registry (issue #3). Also counts the registered distributions (#359).

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW,
    RegOpenKeyExW,
};
use windows::core::{PCWSTR, PWSTR};

const LXSS: &str = r"Software\Microsoft\Windows\CurrentVersion\Lxss";

/// The pure half: `DefaultDistribution` (a GUID string) -> that GUID's
/// `DistributionName`. `None` when either value is missing or empty.
pub(super) fn parse_lxss(
    default_guid: Option<String>,
    name_of: impl FnOnce(&str) -> Option<String>,
) -> Option<String> {
    let guid = default_guid.filter(|g| !g.is_empty())?;
    name_of(&guid).filter(|n| !n.is_empty())
}

/// Reads `HKCU\...\Lxss` for real. Never called from a test window.
pub(super) fn read_default_distribution() -> Option<String> {
    parse_lxss(read_string(LXSS, "DefaultDistribution"), |guid| {
        read_string(&format!(r"{LXSS}\{guid}"), "DistributionName")
    })
}

/// The pure half of `count_distributions`: how many of the `Lxss` subkey
/// names have a non-empty `DistributionName`.
pub(super) fn count_named(
    names: impl IntoIterator<Item = String>,
    name_of: impl Fn(&str) -> Option<String>,
) -> usize {
    names
        .into_iter()
        .filter(|n| name_of(n).is_some_and(|d| !d.is_empty()))
        .count()
}

/// Counts the registered WSL distributions in `HKCU\...\Lxss` (a missing key is 0).
pub(super) fn count_distributions() -> usize {
    let subkey: Vec<u16> = LXSS.encode_utf16().chain(std::iter::once(0)).collect();
    let mut key = HKEY::default();
    // SAFETY: `subkey` is NUL-terminated and outlives the call; `key` is a
    // valid out slot.
    let opened = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            None,
            KEY_READ,
            &mut key,
        )
    };
    if opened != ERROR_SUCCESS {
        return 0;
    }
    let mut names = Vec::new();
    for index in 0u32.. {
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        // SAFETY: `key` is open; `buf` holds `len` u16s and `len` is reset
        // before every call; the optional class / time outputs are unused.
        let rc = unsafe {
            RegEnumKeyExW(
                key,
                index,
                Some(PWSTR(buf.as_mut_ptr())),
                &mut len,
                None,
                None,
                None,
                None,
            )
        };
        if rc != ERROR_SUCCESS {
            break;
        }
        names.push(String::from_utf16_lossy(&buf[..len as usize]));
    }
    // SAFETY: `key` was opened above and is closed exactly once.
    unsafe {
        let _ = RegCloseKey(key);
    }
    count_named(names, |guid| {
        read_string(&format!(r"{LXSS}\{guid}"), "DistributionName")
    })
}

fn read_string(subkey: &str, value: &str) -> Option<String> {
    let subkey: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let value: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let mut bytes = 0u32;
    // SAFETY: both names are NUL-terminated and outlive the calls; the first
    // call only asks for the size, the second writes at most `bytes` bytes
    // into a buffer of exactly that many.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut bytes),
        )
        .ok()
        .ok()?;
        let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
        .ok()
        .ok()?;
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}
