//! Whether this process runs from an MSIX package (#399, spec §5.5).

use std::sync::OnceLock;

use windows::Win32::Foundation::{APPMODEL_ERROR_NO_PACKAGE, ERROR_SUCCESS};
use windows::Win32::Storage::Packaging::Appx::{
    GetCurrentPackageFamilyName, PACKAGE_FAMILY_NAME_MAX_LENGTH,
};

/// `PACKAGE_FAMILY_NAME_MAX_LENGTH` (64) plus the terminating NUL.
const BUF_LEN: usize = PACKAGE_FAMILY_NAME_MAX_LENGTH as usize + 1;

/// The PackageFamilyName of this process, or `None` when it is not packaged.
/// Asked once per process.
pub fn package_family_name() -> Option<String> {
    static PFN: OnceLock<Option<String>> = OnceLock::new();
    PFN.get_or_init(query).clone()
}

fn query() -> Option<String> {
    let mut len = BUF_LEN as u32;
    let mut buf = [0u16; BUF_LEN];
    // SAFETY: `buf` holds `len` UTF-16 units and outlives the call.
    let rc = unsafe {
        GetCurrentPackageFamilyName(&mut len, Some(windows::core::PWSTR(buf.as_mut_ptr())))
    };
    if rc == ERROR_SUCCESS {
        let n = (len as usize).saturating_sub(1).min(BUF_LEN);
        Some(String::from_utf16_lossy(&buf[..n]))
    } else {
        if rc != APPMODEL_ERROR_NO_PACKAGE {
            tracing::warn!(
                ?rc,
                "GetCurrentPackageFamilyName failed; running as unpackaged"
            );
        }
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_test_process_is_not_packaged() {
        assert_eq!(super::package_family_name(), None);
    }
}
