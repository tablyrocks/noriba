//! `Window::open_path` and `platform_is_package` (issue #3), the macOS side
//! of the Windows `ShellExecuteW("open", path)`: Finder / the default app
//! through `NSWorkspace openURL:`. The call is recorded as
//! `SideEffect::OpenPath` while a test has record mode on.

use std::path::{Path, PathBuf};

use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};

use super::side_effects::{self, SideEffect};
use super::window::{Inner, Window};

impl Window {
    /// Open `path` with its default app (a folder in Finder). Best effort: a
    /// failure is only logged. A headless window only records it (when a
    /// test turned record mode on).
    pub fn open_path(&self, path: &Path) {
        if side_effects::note(SideEffect::OpenPath(path.to_path_buf())) {
            return;
        }
        if let Inner::Headless { .. } = &*self.inner {
            return;
        }
        // `is_dir` is a stat on the UI thread, but the probe already proved
        // the path exists; it only picks the URL flavour.
        let url = if path.is_dir() {
            NSURL::from_directory_path(path)
        } else {
            NSURL::from_file_path(path)
        };
        let Some(url) = url else {
            tracing::warn!(path = %path.display(), "not a valid file URL");
            return;
        };
        if !NSWorkspace::sharedWorkspace().openURL(&url) {
            tracing::warn!(path = %path.display(), "NSWorkspace failed to open the path");
        }
    }

    /// Test-only: the paths `open_path` was asked to open (drains the
    /// recorder like `test_opened_urls`).
    #[doc(hidden)]
    pub fn test_opened_paths(&self) -> Vec<PathBuf> {
        side_effects::take_for_test()
            .into_iter()
            .filter_map(|e| match e {
                SideEffect::OpenPath(p) => Some(p),
                _ => None,
            })
            .collect()
    }

    /// WSL does not exist on macOS.
    pub fn wsl_default_distribution(&self) -> Option<String> {
        None
    }
}

/// Whether `path` is an app bundle or other file package
/// (`NSWorkspace isFilePackageAtPath:`; not main-thread-only, so the probe
/// thread may call it).
pub fn platform_is_package(path: &Path) -> bool {
    let Some(s) = path.to_str() else {
        return false;
    };
    NSWorkspace::sharedWorkspace().isFilePackageAtPath(&NSString::from_str(s))
}
