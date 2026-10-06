//! macOS system-info collector for crash reports (v0.5.0-mac.5a, spec §3-3).
//!
//! Mirrors the Windows `system_env::collect` contract: every field is
//! best-effort and falls back to a placeholder ("unknown", 0, empty vec)
//! instead of failing. Runs at startup and on screen-configuration changes
//! (never inside the signal handler); the result is cached in the
//! `PreparedCrashContext`, so the panic path only re-reads
//! `process_memory_bytes`.
//!
//! Field meanings on macOS: `os_build` is the Darwin major version
//! (`kern.osrelease`, e.g. 25) — the u32 schema is unchanged, only its
//! meaning differs from the Windows build number. Monitor sizes are
//! physical pixels, positions are Cocoa global points (bottom-left
//! origin), and `dpi` is `backingScaleFactor × 96` (Retina = 192), the
//! same meaning as a Windows DPI.

use std::ffi::CStr;

use noriba_config::crash_report::{MonitorInfo, SystemEnv};
use objc2_app_kit::NSScreen;
use objc2_foundation::MainThreadMarker;
use objc2_metal::MTLDevice as _;

/// Windows' 100% DPI; `backingScaleFactor` is scaled by this.
const BASE_DPI: f64 = 96.0;

pub fn collect_system_env() -> SystemEnv {
    // NSScreen is main-thread-only; off the main thread (tests, a panic on
    // a worker thread) the monitor list is left empty.
    let monitors = MainThreadMarker::new()
        .map(screen_monitors)
        .unwrap_or_default();
    SystemEnv {
        os_version: os_version_label(),
        os_build: sysctl_string(c"kern.osrelease")
            .as_deref()
            .map(darwin_major)
            .unwrap_or(0),
        gpu_adapter: metal_device_name(),
        physical_memory_bytes: sysctl_u64(c"hw.memsize").unwrap_or(0),
        process_memory_bytes: process_resident_bytes(),
        primary_dpi: primary_dpi(&monitors),
        monitors,
    }
}

/// `"macOS 26.3 (25D125)"` from `kern.osproductversion` + `kern.osversion`.
pub fn format_os_version(product: Option<&str>, build: Option<&str>) -> String {
    match (product, build) {
        (Some(p), Some(b)) => format!("macOS {p} ({b})"),
        (Some(p), None) => format!("macOS {p}"),
        (None, _) => "macOS unknown".to_string(),
    }
}

/// Darwin major version from `kern.osrelease` (`"25.3.0"` -> 25).
pub fn darwin_major(release: &str) -> u32 {
    release
        .split('.')
        .next()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

/// One `NSScreen` frame `(x, y, width, height)` in points -> [`MonitorInfo`].
pub fn monitor_info(
    (x, y, width, height): (f64, f64, f64, f64),
    scale: f64,
    is_primary: bool,
) -> MonitorInfo {
    MonitorInfo {
        width_px: (width * scale).round() as u32,
        height_px: (height * scale).round() as u32,
        dpi: (scale * BASE_DPI).round() as u32,
        position_x: x.round() as i32,
        position_y: y.round() as i32,
        is_primary,
    }
}

/// The primary monitor's DPI, or 96 when no monitor was collected.
pub fn primary_dpi(monitors: &[MonitorInfo]) -> u32 {
    monitors
        .iter()
        .find(|m| m.is_primary)
        .map(|m| m.dpi)
        .unwrap_or(BASE_DPI as u32)
}

/// The NUL-terminated value of a `sysctlbyname` string OID; `None` for an
/// empty or non-UTF-8 value.
pub fn parse_sysctl_string(bytes: &[u8]) -> Option<String> {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let s = std::str::from_utf8(&bytes[..end]).ok()?.trim();
    (!s.is_empty()).then(|| s.to_string())
}

/// v0.4.24: the OS line of the About dialog, the same text as the crash
/// report's `os_version` (`"macOS 26.3 (25D125)"`).
pub(crate) fn os_version_label() -> String {
    format_os_version(
        sysctl_string(c"kern.osproductversion").as_deref(),
        sysctl_string(c"kern.osversion").as_deref(),
    )
}

fn sysctl_string(name: &CStr) -> Option<String> {
    let mut buf = [0u8; 256];
    let mut len = buf.len();
    // SAFETY: `name` is NUL-terminated; `buf` / `len` describe a writable
    // buffer that sysctlbyname fills, shrinking `len` to the bytes written.
    let rc = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            buf.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 {
        return None;
    }
    parse_sysctl_string(&buf[..len.min(buf.len())])
}

fn sysctl_u64(name: &CStr) -> Option<u64> {
    let mut value: u64 = 0;
    let mut len = std::mem::size_of::<u64>();
    // SAFETY: as in `sysctl_string`, with an 8-byte out value.
    let rc = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            (&mut value as *mut u64).cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    (rc == 0 && len == std::mem::size_of::<u64>()).then_some(value)
}

// `libc::mach_task_self()` / `libc::mach_task_self_` are deprecated in
// favour of the `mach2` crate; declaring the symbol here avoids both a new
// dependency and an `#[allow(deprecated)]`.
unsafe extern "C" {
    static mach_task_self_: libc::mach_port_t;
}

/// Resident set size of this process (`task_info(MACH_TASK_BASIC_INFO)`),
/// 0 on failure. Re-read for every panic report.
pub fn process_resident_bytes() -> u64 {
    let mut info = std::mem::MaybeUninit::<libc::mach_task_basic_info>::zeroed();
    let mut count = libc::MACH_TASK_BASIC_INFO_COUNT;
    // SAFETY: `info` is a zeroed `mach_task_basic_info` and `count` is its
    // size in `natural_t` units, exactly what MACH_TASK_BASIC_INFO expects.
    let kr = unsafe {
        libc::task_info(
            mach_task_self_,
            libc::MACH_TASK_BASIC_INFO,
            info.as_mut_ptr().cast(),
            &mut count,
        )
    };
    if kr != libc::KERN_SUCCESS {
        return 0;
    }
    // SAFETY: task_info succeeded, so the kernel filled `info`.
    let info = unsafe { info.assume_init() };
    info.resident_size
}

fn metal_device_name() -> String {
    objc2_metal::MTLCreateSystemDefaultDevice()
        .map(|device| device.name().to_string())
        .unwrap_or_else(|| "unknown".to_string())
}

/// Every attached screen; index 0 (the menu-bar screen whose bottom-left
/// corner is the global origin) is the primary one, matching
/// `platform::macos::geometry::primary_screen_height`.
fn screen_monitors(mtm: MainThreadMarker) -> Vec<MonitorInfo> {
    NSScreen::screens(mtm)
        .to_vec()
        .iter()
        .enumerate()
        .map(|(i, screen)| {
            let f = screen.frame();
            monitor_info(
                (f.origin.x, f.origin.y, f.size.width, f.size.height),
                screen.backingScaleFactor(),
                i == 0,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_os_version_combines_product_and_build() {
        assert_eq!(
            format_os_version(Some("26.3"), Some("25D125")),
            "macOS 26.3 (25D125)"
        );
        assert_eq!(format_os_version(Some("26.3"), None), "macOS 26.3");
        assert_eq!(format_os_version(None, Some("25D125")), "macOS unknown");
    }

    #[test]
    fn darwin_major_reads_the_leading_number() {
        assert_eq!(darwin_major("25.3.0"), 25);
        assert_eq!(darwin_major("9"), 9);
        assert_eq!(darwin_major("garbage"), 0);
        assert_eq!(darwin_major(""), 0);
    }

    #[test]
    fn monitor_info_scales_size_and_dpi() {
        let m = monitor_info((0.0, 0.0, 1512.0, 982.0), 2.0, true);
        assert_eq!((m.width_px, m.height_px), (3024, 1964));
        assert_eq!(m.dpi, 192);
        assert_eq!((m.position_x, m.position_y), (0, 0));
        assert!(m.is_primary);
        let ext = monitor_info((-1920.0, 120.0, 1920.0, 1080.0), 1.0, false);
        assert_eq!((ext.width_px, ext.dpi, ext.position_x), (1920, 96, -1920));
    }

    #[test]
    fn primary_dpi_prefers_the_primary_monitor() {
        let monitors = [
            monitor_info((0.0, 0.0, 1920.0, 1080.0), 1.0, false),
            monitor_info((0.0, 0.0, 1512.0, 982.0), 2.0, true),
        ];
        assert_eq!(primary_dpi(&monitors), 192);
        assert_eq!(primary_dpi(&[]), 96);
    }

    #[test]
    fn parse_sysctl_string_stops_at_nul() {
        assert_eq!(parse_sysctl_string(b"26.3\0junk").as_deref(), Some("26.3"));
        assert_eq!(parse_sysctl_string(b"\0"), None);
        assert_eq!(parse_sysctl_string(&[0xff, 0xfe, 0]), None);
    }

    /// Spec §3-7: on a real Mac no field is left empty or at its
    /// placeholder. Monitors are main-thread-only (test threads get an
    /// empty list), so they are covered by manual QA instead.
    #[test]
    fn collect_system_env_fills_every_field_on_this_mac() {
        let env = collect_system_env();
        assert!(env.os_version.starts_with("macOS "), "{}", env.os_version);
        assert_ne!(env.os_version, "macOS unknown");
        assert!(env.os_build >= 20, "darwin major = {}", env.os_build);
        assert!(!env.gpu_adapter.is_empty());
        // Follows the NORIBA_REQUIRE_METAL policy: a Mac without a Metal
        // device (some VMs) legitimately reports "unknown".
        if noriba_render::metal::test_support::metal_device(
            "collect_system_env_fills_every_field_on_this_mac",
        )
        .is_some()
        {
            assert_ne!(env.gpu_adapter, "unknown");
        }
        assert!(env.physical_memory_bytes > 1 << 30);
        assert!(env.process_memory_bytes > 0);
        assert!(env.primary_dpi >= 96);
    }

    /// Runs a system tool with a 10 s deadline and returns its trimmed stdout.
    fn tool_stdout(program: &str, args: &[&str]) -> String {
        use std::io::Read as _;
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};
        let mut child = Command::new(program)
            .args(args)
            .env_clear()
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|e| panic!("spawn {program}: {e}"));
        let mut out = child.stdout.take().unwrap();
        let reader = std::thread::spawn(move || {
            let mut s = String::new();
            out.read_to_string(&mut s).ok();
            s
        });
        let deadline = Instant::now() + Duration::from_secs(10);
        while child.try_wait().unwrap().is_none() {
            if Instant::now() > deadline {
                child.kill().ok();
                child.wait().ok();
                panic!("{program} did not exit within 10s");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        reader.join().unwrap().trim().to_string()
    }

    /// CRASH-008: the report's values agree with what the system tools say
    /// (`sw_vers`, `sysctl hw.memsize`, `uname -r`), not merely non-empty.
    /// The monitor list and DPI need the main thread (`NSScreen`), which a
    /// test thread never is, so they are covered by `monitor_info_*` /
    /// `primary_dpi_*` above and by the manual display check (CRASH-011).
    #[test]
    fn collect_system_env_agrees_with_the_system_tools() {
        let env = collect_system_env();
        let version = tool_stdout("/usr/bin/sw_vers", &["-productVersion"]);
        let build = tool_stdout("/usr/bin/sw_vers", &["-buildVersion"]);
        assert_eq!(env.os_version, format!("macOS {version} ({build})"));
        let release = tool_stdout("/usr/bin/uname", &["-r"]);
        assert_eq!(env.os_build, darwin_major(&release));
        assert!(env.os_build >= 20, "{}", env.os_build);
        let memsize: u64 = tool_stdout("/usr/sbin/sysctl", &["-n", "hw.memsize"])
            .parse()
            .expect("hw.memsize is a number");
        assert_eq!(env.physical_memory_bytes, memsize);
        assert!(env.process_memory_bytes > 0);
    }
}
