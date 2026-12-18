//! Which identity this noriba process runs under: the canonical exe path
//! when unpackaged, the MSIX PackageFamilyName when packaged (#399, spec §5.5).

use std::path::Path;

use super::single_instance::{fnv1a_64, instance_key_for_exe};

/// The AUMID an unpackaged noriba registers in HKCU (same id as the macOS bundle).
pub const UNPACKAGED_AUMID: &str = "rocks.tably.noriba";
/// The `<Application Id>` of `noriba.exe` in the MSIX manifest (xtask `bundle::msix::manifest`).
pub const PACKAGE_APP_ID: &str = "noriba";
/// The CLSID of the COM toast activator a packaged noriba registers and the MSIX manifest declares
/// (xtask `bundle::msix::manifest::TOAST_ACTIVATOR_CLSID`, compared by a test there).
pub const TOAST_ACTIVATOR_CLSID: &str = "5BE4FBAB-4319-4E28-81E6-EE20C3FA2429";

/// The AUMID toasts are posted under, and whether noriba registers it in HKCU itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastIdentity {
    pub aumid: String,
    pub register_in_hkcu: bool,
}

/// The single-instance / tray / notification / IPC key. Unpackaged: the
/// canonical exe path key (unchanged). Packaged: FNV-1a of
/// `package:<family name>`, which stays the same across package versions
/// while the exe path (`WindowsApps\<name>_<version>_...`) does not.
pub fn instance_key(package_family: Option<&str>, exe: &Path) -> String {
    match package_family {
        Some(pfn) => format!("{:016x}", fnv1a_64(format!("package:{pfn}").as_bytes())),
        None => instance_key_for_exe(exe),
    }
}

/// Packaged toasts must use the package's own AUMID: a custom AUMID is
/// dropped silently inside a package (spike H5).
pub fn toast_identity(package_family: Option<&str>) -> ToastIdentity {
    match package_family {
        Some(pfn) => ToastIdentity {
            aumid: format!("{pfn}!{PACKAGE_APP_ID}"),
            register_in_hkcu: false,
        },
        None => ToastIdentity {
            aumid: UNPACKAGED_AUMID.to_string(),
            register_in_hkcu: true,
        },
    }
}

/// This process's key (see `instance_key`), computed once. Falls back to
/// `"unknown"` when the exe path cannot be read and the process is not packaged.
pub fn this_instance_key() -> String {
    static KEY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    KEY.get_or_init(|| {
        let pfn = current_package_family();
        match std::env::current_exe() {
            Ok(exe) => instance_key(pfn.as_deref(), &exe),
            Err(_) => pfn.map_or_else(
                || "unknown".to_string(),
                |p| instance_key(Some(&p), Path::new("")),
            ),
        }
    })
    .clone()
}

fn current_package_family() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        crate::platform::windows::package_family_name()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpackaged_key_is_the_exe_path_key() {
        let exe = Path::new(r"C:\noriba-test-identity\noriba.exe");
        assert_eq!(instance_key(None, exe), instance_key_for_exe(exe));
    }

    #[test]
    fn packaged_key_ignores_the_exe_path_and_differs_from_unpackaged() {
        let pfn = "TablyRocks.noriba_abc123";
        let a = Path::new(
            r"C:\Program Files\WindowsApps\TablyRocks.noriba_0.14.0.0_x64__abc123\noriba.exe",
        );
        let b = Path::new(
            r"C:\Program Files\WindowsApps\TablyRocks.noriba_0.14.1.0_x64__abc123\noriba.exe",
        );
        assert_eq!(instance_key(Some(pfn), a), instance_key(Some(pfn), b));
        assert_ne!(instance_key(Some(pfn), a), instance_key(None, a));
        assert_ne!(
            instance_key(Some(pfn), a),
            instance_key(Some("Other_abc123"), a)
        );
    }

    #[test]
    fn this_instance_key_is_the_exe_key_in_an_unpackaged_test_process() {
        let exe = std::env::current_exe().unwrap();
        assert_eq!(this_instance_key(), instance_key_for_exe(&exe));
    }

    #[test]
    fn packaged_key_is_16_hex_digits() {
        let k = instance_key(Some("TablyRocks.noriba_abc123"), Path::new("x"));
        assert_eq!(k.len(), 16, "{k}");
        assert!(
            k.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
            "{k}"
        );
    }

    #[test]
    fn toast_identity_unpackaged_registers_the_fixed_aumid() {
        assert_eq!(
            toast_identity(None),
            ToastIdentity {
                aumid: "rocks.tably.noriba".into(),
                register_in_hkcu: true
            }
        );
    }

    #[test]
    fn toast_identity_packaged_uses_the_package_aumid_without_hkcu() {
        assert_eq!(
            toast_identity(Some("TablyRocks.noriba_abc123")),
            ToastIdentity {
                aumid: "TablyRocks.noriba_abc123!noriba".into(),
                register_in_hkcu: false
            }
        );
    }
}
