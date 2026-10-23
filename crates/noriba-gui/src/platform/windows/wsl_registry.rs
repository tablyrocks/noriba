//! Reads the default WSL distribution name from the registry (issue #3).

use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::PCWSTR;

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
