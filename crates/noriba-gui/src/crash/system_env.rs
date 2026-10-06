//! Win32 system-info collector for crash reports (v0.4.8, spec §4.8).
//!
//! Every field is best-effort: a failed Win32 call falls back to a safe
//! placeholder ("unknown", 0, empty vec) rather than propagating an error,
//! since this runs from panic/SEH paths where the process may already be
//! in a degraded state.

use noriba_config::crash_report::{MonitorInfo, SystemEnv};

pub fn collect() -> SystemEnv {
    SystemEnv {
        os_version: os_version_string(),
        os_build: os_build_number(),
        gpu_adapter: dxgi_primary_adapter_desc(),
        physical_memory_bytes: total_phys(),
        process_memory_bytes: working_set(),
        monitors: enum_monitors(),
        primary_dpi: primary_dpi(),
    }
}

pub(crate) fn rtl_version() -> windows::Win32::System::SystemInformation::OSVERSIONINFOW {
    use windows::Wdk::System::SystemServices::RtlGetVersion;
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // RtlGetVersion never fails in practice (it does not lie about the
    // build number the way GetVersionEx does on Win 8.1+); ignore the
    // NTSTATUS and use whatever `info` holds.
    let _ = unsafe { RtlGetVersion(&mut info) };
    info
}

fn os_version_string() -> String {
    let info = rtl_version();
    format!(
        "Windows {}.{} (Build {})",
        info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber
    )
}

fn os_build_number() -> u32 {
    rtl_version().dwBuildNumber
}

fn total_phys() -> u64 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut ms = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let _ = unsafe { GlobalMemoryStatusEx(&mut ms) };
    ms.ullTotalPhys
}

fn working_set() -> u64 {
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut pmc = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    let handle = unsafe { GetCurrentProcess() };
    let cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let _ = unsafe { K32GetProcessMemoryInfo(handle, &mut pmc, cb) };
    pmc.WorkingSetSize as u64
}

fn dxgi_primary_adapter_desc() -> String {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1};

    let factory: Result<IDXGIFactory1, _> = unsafe { CreateDXGIFactory1() };
    let Ok(factory) = factory else {
        return "unknown".to_string();
    };
    let adapter: Result<IDXGIAdapter1, _> = unsafe { factory.EnumAdapters1(0) };
    let Ok(adapter) = adapter else {
        return "unknown".to_string();
    };
    let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
        return "unknown".to_string();
    };
    let end = desc
        .Description
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(desc.Description.len());
    String::from_utf16_lossy(&desc.Description[..end])
}

/// Callback for `EnumDisplayMonitors`. `lparam` carries a `*mut Vec<MonitorInfo>`
/// set up by `enum_monitors` — safe because the vec outlives the enum call and
/// nothing else touches it concurrently (single-threaded Win32 callback).
unsafe extern "system" fn monitor_enum_proc(
    hmon: windows::Win32::Graphics::Gdi::HMONITOR,
    _hdc: windows::Win32::Graphics::Gdi::HDC,
    _rect: *mut windows::Win32::Foundation::RECT,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::core::BOOL {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFO};
    use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

    let monitors = unsafe { &mut *(lparam.0 as *mut Vec<MonitorInfo>) };
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(hmon, &mut mi) }.as_bool() {
        monitors.push(MonitorInfo {
            width_px: (mi.rcMonitor.right - mi.rcMonitor.left) as u32,
            height_px: (mi.rcMonitor.bottom - mi.rcMonitor.top) as u32,
            dpi: 96, // per-monitor DPI is separate; leave at 96 baseline
            position_x: mi.rcMonitor.left,
            position_y: mi.rcMonitor.top,
            is_primary: (mi.dwFlags & MONITORINFOF_PRIMARY) != 0,
        });
    }
    windows::core::BOOL(1)
}

fn enum_monitors() -> Vec<MonitorInfo> {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::Graphics::Gdi::EnumDisplayMonitors;

    let mut monitors: Vec<MonitorInfo> = Vec::new();
    let lparam = LPARAM(std::ptr::addr_of_mut!(monitors) as isize);
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(monitor_enum_proc), lparam);
    }
    monitors
}

fn primary_dpi() -> u32 {
    use windows::Win32::UI::HiDpi::GetDpiForSystem;
    unsafe { GetDpiForSystem() }
}

/// v0.4.24: the About dialog's OS line. `RtlGetVersion` still reports
/// 10.0 on Windows 11, so 10.0 with build 22000 or later is named
/// Windows 11. The crash report keeps `os_version_string`'s raw form.
pub(crate) fn windows_label(major: u32, minor: u32, build: u32) -> String {
    let name = match (major, minor) {
        (10, 0) if build >= 22000 => "Windows 11".to_string(),
        (10, 0) => "Windows 10".to_string(),
        (major, minor) => format!("Windows {major}.{minor}"),
    };
    format!("{name} (Build {build})")
}

/// `windows_label` for the running OS.
pub(crate) fn windows_os_label() -> String {
    let info = rtl_version();
    windows_label(info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_22000_and_later_is_windows_11() {
        assert_eq!(windows_label(10, 0, 26300), "Windows 11 (Build 26300)");
        assert_eq!(windows_label(10, 0, 22000), "Windows 11 (Build 22000)");
        assert_eq!(windows_label(10, 0, 19045), "Windows 10 (Build 19045)");
        assert_eq!(windows_label(6, 3, 9600), "Windows 6.3 (Build 9600)");
    }

    #[test]
    fn collect_returns_reasonable_values() {
        let env = collect();
        assert!(!env.os_version.is_empty());
        assert!(env.physical_memory_bytes > 0);
        assert!(env.process_memory_bytes > 0);
        assert!(env.primary_dpi >= 96);
        assert!(!env.monitors.is_empty());
    }

    #[test]
    fn rustc_version_embedded_in_env() {
        let ver = option_env!("RUSTC_VERSION").unwrap_or("unknown");
        assert!(ver.starts_with("rustc"), "RUSTC_VERSION = {ver}");
    }
}
